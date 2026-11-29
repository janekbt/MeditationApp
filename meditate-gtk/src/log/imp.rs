use meditate_core::db::Refresh;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use adw::prelude::*;
use adw::subclass::prelude::*;
use gtk::{glib, CompositeTemplate};

use crate::db::{write_ok, Failed, Label, Session, SessionData, SessionFilter, SessionMode};
use crate::i18n::{gettext, ngettext};
use glib::clone;

// ── GObject impl ──────────────────────────────────────────────────────────────

#[derive(Debug, Default, CompositeTemplate)]
#[template(resource = "/io/github/janekbt/Meditate/ui/log_view.ui")]
pub struct LogView {
    #[template_child] pub view_stack:     TemplateChild<gtk::Stack>,
    #[template_child] pub feed_box:       TemplateChild<gtk::Box>,
    #[template_child] pub load_more_btn:  TemplateChild<gtk::Button>,
    #[template_child] pub add_first_btn:  TemplateChild<gtk::Button>,

    // Cached DB data
    sessions:        RefCell<Vec<Session>>,
    pub labels:      RefCell<Vec<Label>>,
    /// Guided-file uuid → name for the cards' file line; core keeps a
    /// deleted library file's last name.
    guided_names:    RefCell<std::collections::HashMap<String, String>>,
    /// Label id → its place in the colour palette (creation order).
    label_places:    RefCell<std::collections::HashMap<i64, usize>>,

    // Filter state
    pub filter_notes_only: Cell<bool>,
    pub filter_label_id:   Cell<Option<i64>>,
    /// Label ids in the order the filter dropdown shows them, after
    /// "All labels".
    pub filter_label_ids:  RefCell<Vec<i64>>,
    /// True while `refresh_filter_labels` swaps the dropdown's model,
    /// whose selection notifications are not the user's pick.
    pub building_filter:   Cell<bool>,

    /// session_id → card widget, built once per loaded session; `layout`
    /// puts the shown ones under their day.
    cards_by_id: RefCell<std::collections::HashMap<i64, gtk::Box>>,

    /// Sessions whose card is hidden but whose DB row still exists, waiting
    /// on a coalesced undo-toast to either restore them (Undo) or commit
    /// the deletes (timer expiry). Drains in `commit_all_pending`.
    pending_deletes: RefCell<Vec<i64>>,

    /// The current "N sessions deleted · Undo" toast, if any. We hold a ref
    /// so a follow-up delete can dismiss-and-replace it (libadwaita has no
    /// reset-timeout API). Identity comparison in `connect_dismissed`
    /// distinguishes "we replaced it" from "timer expired" — see
    /// `on_delete_clicked` for the swap order that makes that work.
    active_delete_toast: RefCell<Option<adw::Toast>>,
}

#[glib::object_subclass]
impl ObjectSubclass for LogView {
    const NAME: &'static str = "LogView";
    type Type = super::LogView;
    type ParentType = gtk::Widget;

    fn class_init(klass: &mut Self::Class) {
        klass.bind_template();
        klass.set_layout_manager_type::<gtk::BinLayout>();
    }

    fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
        obj.init_template();
    }
}

impl ObjectImpl for LogView {
    fn constructed(&self) {
        self.parent_constructed();

        let obj = self.obj();

        // "Add Session" button in the empty state
        self.add_first_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| this.imp().show_add_dialog()
        ));

        // "Load more" appends the next page of rows.
        self.load_more_btn.connect_clicked(clone!(
            #[weak(rename_to = this)] obj,
            move |_| this.imp().load_more()
        ));
    }

    fn dispose(&self) {
        if let Some(w) = self.obj().first_child() { w.unparent() }
    }
}

impl WidgetImpl for LogView {}

// ── Public API ────────────────────────────────────────────────────────────────

impl LogView {
    /// Reload sessions from the database and rebuild the feed from scratch.
    /// Loads just the first page; additional pages come via `load_more`.
    pub fn refresh(&self) {
        let Some(app) = self.get_app() else { return; };

        // Fetch labels first (needed for card rendering)
        let read = app
            .with_db(meditate_core::db::list_labels_from_db)
            .and_then(std::result::Result::ok);
        // The filtered label was deleted (a sync, a merge): show everything.
        if let (Some(labels), Some(id)) = (&read, self.filter_label_id.get()) {
            if !labels.iter().any(|l| l.id == id) {
                self.filter_label_id.set(None);
            }
        }
        *self.labels.borrow_mut() = read.unwrap_or_default();
        self.reload_label_places(&app);
        self.reload_guided_names(&app);

        // Every card again: a label's name or place may have changed.
        self.cards_by_id.borrow_mut().clear();
        self.read_sessions(&app, 0, meditate_core::db::LOG_PAGE_SIZE);
    }

    /// Append the next page to the feed.
    pub fn load_more(&self) {
        let Some(app) = self.get_app() else { return; };
        let loaded = self.sessions.borrow().len();
        self.read_sessions(&app, loaded, meditate_core::db::LOG_PAGE_SIZE);
    }

    fn reload_label_places(&self, app: &crate::application::MeditateApplication) {
        let places = app
            .with_db(meditate_core::db::label_color_places_from_db)
            .and_then(|r| r.map_err(|e| meditate_core::log("log.label_places", &format!("{e:?}"))).ok())
            .unwrap_or_default();
        *self.label_places.borrow_mut() = places;
    }

    fn reload_guided_names(&self, app: &crate::application::MeditateApplication) {
        let names = app
            .with_db(meditate_core::db::guided_file_names_from_db)
            .and_then(std::result::Result::ok)
            .unwrap_or_default();
        *self.guided_names.borrow_mut() = names;
    }

    /// Read `limit` sessions from `offset`: from the top they replace the
    /// loaded ones, keeping the card of each session that did not change;
    /// otherwise they are the next page. False when the read failed
    /// (an empty page, #545).
    fn read_sessions(&self, app: &crate::application::MeditateApplication, offset: usize, limit: u32) -> bool {
        let filter = SessionFilter {
            label_id:        self.filter_label_id.get(),
            only_with_notes: self.filter_notes_only.get(),
            limit:           None,
            offset:          Some(offset as u32),
        };
        let (page, more, read) = match app.with_db(|db| crate::db::list_sessions(db, &filter, limit)) {
            Some(Ok((page, more))) => (page, more, true),
            Some(Err(err)) => { meditate_core::log("log.read", &format!("failed: {err:?}")); (Vec::new(), false, false) }
            None => { meditate_core::log("log.read", "failed: no database"); (Vec::new(), false, false) }
        };

        let labels = self.labels.borrow();
        let label_map: std::collections::HashMap<i64, &str> =
            labels.iter().map(|l| (l.id, l.name.as_str())).collect();
        let mut cards = self.cards_by_id.borrow_mut();
        let mut sessions = self.sessions.borrow_mut();
        if offset == 0 {
            // A card stays only for a session that came back unchanged.
            let new: std::collections::HashMap<i64, &Session> = page.iter().map(|s| (s.id, s)).collect();
            for old in sessions.drain(..) {
                if new.get(&old.id) != Some(&&old) {
                    cards.remove(&old.id);
                }
            }
        }
        for session in &page {
            cards.entry(session.id).or_insert_with(|| {
                build_card(session, &label_map, &self.label_places.borrow(), &self.guided_names.borrow())
            });
        }
        drop((cards, labels));
        self.load_more_btn.set_visible(more);
        sessions.extend(page);
        drop(sessions);
        self.layout();
        read
    }

    /// Lay the loaded cards out under core's days: a card waiting for
    /// Undo stays off the feed, and a day with none left has no header.
    fn layout(&self) {
        let days = {
            let pending = self.pending_deletes.borrow();
            meditate_core::format::log_days(self.sessions.borrow().iter().map(|s| {
                (s.start_time, s.duration_secs, pending.contains(&s.id))
            }))
        };
        while let Some(child) = self.feed_box.first_child() {
            self.feed_box.remove(&child);
        }
        let (sessions, cards) = (self.sessions.borrow(), self.cards_by_id.borrow());
        for day in &days {
            let cards_box = build_section(day.start_unix, &section_caption_text(day.rows.len() as u32, day.total_secs), &self.feed_box);
            for card in day.rows.iter().filter_map(|&i| cards.get(&sessions[i].id)) {
                card.unparent();
                cards_box.append(card);
            }
        }
        let page = if !days.is_empty() || self.load_more_btn.is_visible() {
            "list"
        } else if self.filter_notes_only.get() || self.filter_label_id.get().is_some() {
            "filtered-empty"
        } else {
            "empty"
        };
        self.view_stack.set_visible_child_name(page);
    }

    /// Populate the label combo in the filter popover.
    pub fn refresh_filter_labels(&self, combo: &adw::ComboRow) {
        if let Some(fresh) = self.get_app()
            .and_then(|app| app.with_db(meditate_core::db::list_labels_from_db))
            .and_then(std::result::Result::ok)
        {
            *self.labels.borrow_mut() = fresh;
        }
        if let Some(app) = self.get_app() {
            self.reload_label_places(&app);
        }
        let labels = self.labels.borrow().clone();
        // The filtered label was deleted: show everything, as Android does.
        if let Some(id) = self.filter_label_id.get() {
            if !labels.iter().any(|l| l.id == id) {
                self.obj().set_filter_label_id(None);
            }
        }
        let all_label = gettext("All labels");
        let names: Vec<&str> = std::iter::once(all_label.as_str())
            .chain(labels.iter().map(|l| l.name.as_str()))
            .collect();
        let ids: Vec<i64> = labels.iter().map(|l| l.id).collect();
        self.building_filter.set(true);
        combo.set_model(Some(&gtk::StringList::new(&names)));
        combo.set_selected(filter_position(&ids, self.filter_label_id.get()));
        *self.filter_label_ids.borrow_mut() = ids;
        self.building_filter.set(false);
    }

    pub fn show_add_dialog(&self) {
        self.show_session_dialog(None);
    }
}

// ── Pure builders (no `self`) ─────────────────────────────────────────────────

/// A day section in `feed`: the header (date + caption) over an
/// empty box the day's cards go into, which it returns.
fn build_section(unix_secs: i64, caption: &str, feed: &gtk::Box) -> gtk::Box {
    let outer = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();

    let header = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .margin_start(2)
        .build();
    let date_label = gtk::Label::builder()
        .label(date_group_display(unix_secs))
        .css_classes(["heading"])
        .halign(gtk::Align::Start)
        .build();
    let caption = gtk::Label::builder()
        .label(caption)
        .css_classes(["caption", "dimmed"])
        .halign(gtk::Align::Start)
        .build();
    header.append(&date_label);
    header.append(&caption);

    let cards_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(8)
        .build();

    outer.append(&header);
    outer.append(&cards_box);
    feed.append(&outer);
    cards_box
}

/// One session card. Uses bare Gtk widgets (not AdwActionRow) so we can
/// render a colored left stripe + hero duration + label chip + quoted
/// note in a single, cheap widget tree — critical for 2000+ session logs.
fn build_card(
    session: &Session,
    label_map: &std::collections::HashMap<i64, &str>,
    label_places: &std::collections::HashMap<i64, usize>,
    guided_names: &std::collections::HashMap<String, String>,
) -> gtk::Box {
    let label_name = session.label_id
        .and_then(|id| label_map.get(&id).copied())
        .unwrap_or("");
    let color_cls = session.label_id
        .filter(|_| !label_name.is_empty())
        .and_then(|id| label_places.get(&id))
        .map_or("log-c-none", |p| label_color_class(*p));

    // Colored left stripe — 3 px wide, inset from the top + bottom so
    // the card's rounded corners stay free, matching the mockup.
    let stripe = gtk::Box::builder()
        .width_request(3)
        .margin_top(10)
        .margin_bottom(10)
        .margin_start(6)
        .css_classes(["log-stripe", color_cls])
        .build();

    // Left column: big duration, "MIN" unit, time-of-day.
    let mins = meditate_core::format::log_card_minutes(session.duration_secs);
    let dur_label = gtk::Label::builder()
        .label(mins.to_string())
        .css_classes(["log-duration", "numeric"])
        .halign(gtk::Align::Start)
        .build();
    let unit_label = gtk::Label::builder()
        // Lowercase in source; the .log-unit CSS class renders it uppercase
        // (HIG forbids all-caps in source text).
        .label(gettext("min"))
        .css_classes(["log-unit"])
        .halign(gtk::Align::Start)
        .build();
    let time_label = gtk::Label::builder()
        .label(format_time_of_day(session.start_time))
        .css_classes(["log-time", "numeric"])
        .halign(gtk::Align::Start)
        .build();
    let left_col = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .width_request(64)
        .build();
    left_col.append(&dur_label);
    left_col.append(&unit_label);
    left_col.append(&time_label);

    // Right column: label chip + guided file + note/placeholder.
    let right_col = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(7)
        .hexpand(true)
        .build();

    if !label_name.is_empty() {
        right_col.append(&build_label_chip(label_name, color_cls));
    }

    // The guided file the session played, as a dimmed caption.
    if let Some(name) = meditate_core::db::guided_file_name_for(
        session.guided_file_uuid.as_deref(),
        session.guided_file_name.as_deref(),
        guided_names,
    ) {
        let file_label = gtk::Label::builder()
            .label(name)
            .css_classes(["caption", "dimmed"])
            .halign(gtk::Align::Start)
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .build();
        right_col.append(&file_label);
    }

    let note_text = session.note.as_deref().unwrap_or("").trim();
    if note_text.is_empty() {
        let placeholder = gtk::Label::builder()
            .label(gettext("No note added"))
            .css_classes(["log-note-placeholder"])
            .halign(gtk::Align::Start)
            .xalign(0.0)
            .build();
        right_col.append(&placeholder);
    } else {
        let note_label = gtk::Label::builder()
            .label(note_text)
            .css_classes(["log-note"])
            .halign(gtk::Align::Fill)
            .xalign(0.0)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .lines(2)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        right_col.append(&note_label);
    }

    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(12)
        // Less leading margin here because the stripe already carries
        // its own margin-start (the gap between the card edge and the
        // accent strip) + 3 px of actual stripe width.
        .margin_start(6)
        .margin_end(4)
        .build();
    content.append(&left_col);
    content.append(&right_col);

    // Delete button — sits as a direct child of the card so we can
    // vertically centre it against the whole card height, not just the
    // right column's content.
    let delete_btn = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .css_classes(["flat", "circular", "destructive-action"])
        .valign(gtk::Align::Center)
        .margin_end(16)
        .tooltip_text(gettext("Delete Session"))
        // Not Tab-focusable: AdwDialog's auto-focus-restore on close
        // would otherwise land on whichever trash button was last
        // hovered and the ScrolledWindow would scroll to it.
        .focusable(false)
        .build();
    let session_id = session.id;
    delete_btn.connect_clicked(move |btn| {
        if let Some(win) = btn.root()
            .and_then(|r| r.downcast::<crate::window::MeditateWindow>().ok())
        {
            win.imp().log_view.imp().on_delete_clicked(session_id);
        }
    });

    // Card is focusable so it's reachable via Tab — Enter opens the edit
    // dialog, Delete triggers the same undo-toast flow as the trash button.
    let card = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .css_classes(["log-card"])
        .focusable(true)
        .build();
    card.append(&stripe);
    card.append(&content);
    card.append(&delete_btn);

    // Tap / click anywhere on the card → edit.
    let click = gtk::GestureClick::new();
    let session_id = session.id;
    click.connect_released(clone!(
        #[weak] card,
        move |_, _, _, _| {
            if let Some(win) = card.root().and_then(|r| r.downcast::<crate::window::MeditateWindow>().ok()) {
                win.imp().log_view.imp().show_edit_dialog(session_id);
            }
        }
    ));
    card.add_controller(click);

    // Keyboard: Enter / Space opens edit, Delete starts the undo-toast flow.
    let key = gtk::EventControllerKey::new();
    key.connect_key_pressed(clone!(
        #[weak] card,
        #[upgrade_or] glib::Propagation::Proceed,
        move |_, keyval, _, _| {
            let Some(win) = card.root()
                .and_then(|r| r.downcast::<crate::window::MeditateWindow>().ok())
            else { return glib::Propagation::Proceed; };
            let imp = win.imp().log_view.imp();
            match keyval {
                gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter | gtk::gdk::Key::space => {
                    imp.show_edit_dialog(session_id);
                    glib::Propagation::Stop
                }
                gtk::gdk::Key::Delete | gtk::gdk::Key::KP_Delete => {
                    imp.on_delete_clicked(session_id);
                    glib::Propagation::Stop
                }
                _ => glib::Propagation::Proceed,
            }
        }
    ));
    card.add_controller(key);

    card
}

fn build_label_chip(name: &str, color_cls: &str) -> gtk::Box {
    let dot = gtk::Box::builder()
        .width_request(6)
        .height_request(6)
        .valign(gtk::Align::Center)
        .css_classes(["log-label-dot", color_cls])
        .build();
    let text = gtk::Label::builder()
        .label(name)
        .css_classes(["log-label-text"])
        .build();
    let chip = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(5)
        .halign(gtk::Align::Start)
        .css_classes(["log-label-chip", color_cls])
        .build();
    chip.append(&dot);
    chip.append(&text);
    chip
}

/// CSS class for a label's palette place (`.log-c0`..`.log-c15`, colours
/// from the accent in style.css). The place comes from core.
fn label_color_class(place: usize) -> &'static str {
    const CLASSES: [&str; meditate_core::db::LABEL_COLOR_COUNT] = [
        "log-c0", "log-c1", "log-c2", "log-c3", "log-c4", "log-c5", "log-c6", "log-c7",
        "log-c8", "log-c9", "log-c10", "log-c11", "log-c12", "log-c13", "log-c14", "log-c15",
    ];
    CLASSES[place % CLASSES.len()]
}

/// Human-readable section header: "Today", "Yesterday", or "Apr 17"
/// (year elided for dates in the current calendar year, shown
/// otherwise). Classification lives in core; the locale-aware
/// month/day rendering uses glib::DateTime so non-English locales
/// get the right month abbreviations.
fn date_group_display(unix_secs: i64) -> String {
    use meditate_core::format::DateGroupKey;
    let kind = meditate_core::format::date_group_kind(
        unix_secs,
        meditate_core::time::unix_now(),
    );
    match kind {
        DateGroupKey::Today => gettext("Today"),
        DateGroupKey::Yesterday => gettext("Yesterday"),
        DateGroupKey::SameYearOther | DateGroupKey::EarlierYearOther => {
            let Some(dt) = glib::DateTime::from_unix_local(unix_secs).ok() else {
                return String::new();
            };
            crate::format::short_date(&dt, kind == DateGroupKey::EarlierYearOther)
        }
    }
}

fn format_time_of_day(unix_secs: i64) -> String {
    meditate_core::format::format_time_of_day(unix_secs)
}

fn section_caption_text(count: u32, total_secs: i64) -> String {
    let base = ngettext("1 session", "{n} sessions", count).replace("{n}", &count.to_string());
    format!("{base} · {}", crate::format::format_hm_compact(total_secs))
}

// ── Delete with undo toast ────────────────────────────────────────────────────

impl LogView {
    /// Hide the card for `session_id` and show (or update) a coalescing
    /// "N sessions deleted · Undo" toast. The DB rows only actually go
    /// away when the toast times out without Undo being pressed. Rapid
    /// successive deletes update the count and reset the timer instead of
    /// stacking individual toasts.
    pub fn on_delete_clicked(&self, session_id: i64) {
        if !self.cards_by_id.borrow().contains_key(&session_id) { return; }
        self.pending_deletes.borrow_mut().push(session_id);
        self.layout();

        let count = self.pending_deletes.borrow().len();
        let title = ngettext("Session deleted", "{n} sessions deleted", count as u32)
            .replace("{n}", &count.to_string());

        // Undo: clear the pending state, which brings the cards back, so
        // the dismissed handler below skips the commit.
        let obj_undo = self.obj().clone();
        let new_toast = crate::db::undo_toast(title, move || {
            let imp = obj_undo.imp();
            imp.pending_deletes.borrow_mut().clear();
            imp.layout();
            *imp.active_delete_toast.borrow_mut() = None;
        }, || {});

        // Dismissed: commit pending deletes only if we're still the active
        // toast. If `active_delete_toast` points elsewhere we got replaced
        // by a follow-up delete; if it's None the user pressed Undo. Both
        // cases skip silently.
        let obj_dismiss = self.obj().clone();
        new_toast.connect_dismissed(move |t| {
            let imp = obj_dismiss.imp();
            let still_active = imp.active_delete_toast.borrow().as_ref()
                .is_some_and(|a| a.as_ptr() == t.as_ptr());
            if !still_active { return; }
            imp.commit_all_pending();
        });

        // Swap in the new toast BEFORE `post_toast` dismisses the old one,
        // so the old one's handler sees it replaced and skips the commit.
        self.active_delete_toast.replace(Some(new_toast.clone()));
        crate::db::post_toast(&*self.obj(), Some("log.delete"), new_toast);
    }

    /// Drain `pending_deletes`, delete their rows in one write, and tear down
    /// the corresponding cards. One `data_changed` at the end rather
    /// than per-row. Called from the toast's dismissed handler when the
    /// timer naturally expires.
    pub(super) fn commit_all_pending(&self) {
        let Some(app) = self.get_app() else { return; };
        let pending = std::mem::take(&mut *self.pending_deletes.borrow_mut());
        *self.active_delete_toast.borrow_mut() = None;
        if pending.is_empty() { return; }

        // A toast's end runs this, whatever the user looks at now:
        // the window means the page in view.
        let anchor: gtk::Widget = self.obj().root().map_or_else(|| self.obj().clone().upcast(), |r| r.upcast());
        // All in one write: a failure keeps every card, laid out again.
        let deleted = write_ok(&anchor, "log.delete", app.with_db_in_log(|db| db.delete_sessions(&pending)), Failed::Delete);
        if deleted {
            let mut cards = self.cards_by_id.borrow_mut();
            for id in &pending {
                cards.remove(id);
            }
            self.sessions.borrow_mut().retain(|s| !pending.contains(&s.id));
        }
        self.layout();
        // The cards came off in place: keep the Log's pages (#342),
        // unless a sync marked it before. A failed delete reloads.
        app.data_changed(Refresh { stats: true, log: !deleted, ..Refresh::NONE });
    }
}

// ── Add / Edit dialog ─────────────────────────────────────────────────────────

impl LogView {
    fn show_edit_dialog(&self, session_id: i64) {
        let session = self.sessions.borrow()
            .iter()
            .find(|s| s.id == session_id)
            .cloned();
        self.show_session_dialog(session.as_ref());
    }

    fn show_session_dialog(&self, session: Option<&Session>) {
        let is_edit = session.is_some();
        let labels = self.labels.borrow().clone();
        let session_id = session.map(|s| s.id);
        // Capture mode + guided_file_uuid up front so the Save handler
        // can preserve them on edit. Manual log entries via this
        // dialog default to Timer for new entries (the dialog has no
        // mode selector — Box Breath / Guided sessions are produced
        // by the live timer view, not the log dialog).
        let original_mode = session.map_or(SessionMode::Timer, |s| s.mode);
        let original_guided_file_uuid = session
            .and_then(|s| s.guided_file_uuid.clone());
        let original_guided_file_name = session.and_then(|s| s.guided_file_name.clone());
        // The dialog picks minutes; an edit keeps the seconds (as Android).
        let original_second = session
            .and_then(|s| glib::DateTime::from_unix_local(s.start_time).ok())
            .map_or(0, |d| d.second());

        // ── Duration (hours + minutes as AdwSpinRows) ─────────────────
        let hours_spin = adw::SpinRow::builder()
            .title(gettext("Hours"))
            // An edited session keeps hours past 23 (#5).
            .adjustment(&gtk::Adjustment::new(
                0.0,
                0.0,
                session.map_or(23.0, |s| (s.duration_secs / 3600).max(23) as f64),
                1.0,
                5.0,
                0.0,
            ))
            .digits(0)
            .build();
        let minutes_spin = adw::SpinRow::builder()
            .title(gettext("Minutes"))
            .adjustment(&gtk::Adjustment::new(0.0, 0.0, 59.0, 1.0, 5.0, 0.0))
            .digits(0)
            .build();

        if let Some(s) = session {
            hours_spin.set_value((s.duration_secs / 3600) as f64);
            minutes_spin.set_value(((s.duration_secs % 3600) / 60) as f64);
        }
        // Core keeps the exact seconds while the spins still show the
        // session's own length, and a new session needs a duration.
        let original_secs = session.and_then(|s| u32::try_from(s.duration_secs).ok());

        // ── Date row with calendar picker ──────────────────────────────
        let init_time = session.map_or_else(meditate_core::time::unix_now, |s| s.start_time);
        let init_dt = glib::DateTime::from_unix_local(init_time).ok();
        let init_hour   = init_dt.as_ref().map_or(0, glib::DateTime::hour);
        let init_minute = init_dt.as_ref().map_or(0, glib::DateTime::minute);

        let date_row = adw::ActionRow::builder()
            .title(gettext("Date"))
            .subtitle(format_date(init_time))
            .build();

        let calendar = gtk::Calendar::new();
        if let Ok(dt) = glib::DateTime::from_unix_local(init_time) {
            calendar.select_day(&dt);
        }

        let cal_popover = gtk::Popover::builder()
            .child(&calendar)
            .build();

        // MenuButton manages the popover lifecycle correctly (no manual set_parent/unparent).
        let cal_btn = gtk::MenuButton::builder()
            .icon_name("x-office-calendar-symbolic")
            .valign(gtk::Align::Center)
            .tooltip_text(gettext("Pick a Date"))
            .css_classes(["flat"])
            .popover(&cal_popover)
            .always_show_arrow(false)
            .build();
        date_row.add_suffix(&cal_btn);

        calendar.connect_day_selected(clone!(
            #[weak] date_row,
            #[weak] cal_popover,
            move |cal| {
                let dt = cal.date();
                if let Ok(local) = glib::DateTime::new(
                    &glib::TimeZone::local(),
                    dt.year(), dt.month(), dt.day_of_month(),
                    0, 0, 0.0,
                ) {
                    date_row.set_subtitle(&format_date(local.to_unix()));
                }
                cal_popover.popdown();
            }
        ));

        // ── Start time (hour + minute as AdwSpinRows) ─────────────────
        let time_hours_spin = adw::SpinRow::builder()
            .title(gettext("Hour"))
            .adjustment(&gtk::Adjustment::new(f64::from(init_hour), 0.0, 23.0, 1.0, 5.0, 0.0))
            .digits(0)
            .build();
        let time_minutes_spin = adw::SpinRow::builder()
            .title(gettext("Minute"))
            .adjustment(&gtk::Adjustment::new(f64::from(init_minute), 0.0, 59.0, 1.0, 5.0, 0.0))
            .digits(0)
            .build();

        // ── Label row (ExpanderRow + chooser sub-row) ────────────────
        // Mirrors the timer Setup / Done pages: master switch toggles
        // whether the session has a label, the inner chooser-row pushes
        // the canonical label chooser. State is held locally in a Cell
        // since the dialog is transient (nothing persists until Save).
        let initial_label_id: Option<i64> = session.and_then(|s| s.label_id);
        let selected_label_id: Rc<Cell<Option<i64>>> = Rc::new(Cell::new(initial_label_id));

        let label_chooser_row = adw::ActionRow::builder()
            .title(gettext("Selected"))
            .activatable(true)
            .build();
        {
            let chevron = gtk::Image::from_icon_name("go-next-symbolic");
            chevron.add_css_class("dim-label");
            label_chooser_row.add_suffix(&chevron);
        }
        let initial_subtitle = initial_label_id
            .and_then(|id| labels.iter().find(|l| l.id == id))
            .map(|l| l.name.clone())
            .unwrap_or_default();
        label_chooser_row.set_subtitle(&initial_subtitle);

        let label_expander = adw::ExpanderRow::builder()
            .title(gettext("Label"))
            .subtitle(gettext("Tag this session"))
            .show_enable_switch(true)
            .enable_expansion(initial_label_id.is_some())
            .expanded(initial_label_id.is_some())
            .build();
        label_expander.add_row(&label_chooser_row);

        // Toggle: when flipped on with no selection yet, adopt the
        // first available label so subsequent reads resolve cleanly.
        // Mirrors `mode_default_label_uuid` on the timer Setup expander.
        {
            let selected_label_id = selected_label_id.clone();
            let labels_for_toggle = labels.clone();
            let label_chooser_row = label_chooser_row.clone();
            label_expander.connect_enable_expansion_notify(move |row| {
                let on = row.enables_expansion();
                // Mirror `expanded` to `enable_expansion` so flipping
                // the switch reveals (or hides) the chooser sub-row.
                // libadwaita doesn't link the two automatically.
                row.set_expanded(on);
                if on && selected_label_id.get().is_none() {
                    if let Some(first) = labels_for_toggle.first() {
                        selected_label_id.set(Some(first.id));
                        label_chooser_row.set_subtitle(&first.name);
                    }
                }
            });
        }

        // Inner row tap pushes the chooser onto the dialog's own
        // nav_view (built below) so it lands *inside* the dialog
        // rather than behind it. Wired further down once the
        // nav_view exists.

        // ── Note (multiline) ───────────────────────────────────────────
        let note_buffer = gtk::TextBuffer::new(None);
        if let Some(s) = session {
            note_buffer.set_text(s.note.as_deref().unwrap_or(""));
        }
        let note_view = gtk::TextView::builder()
            .buffer(&note_buffer)
            .wrap_mode(gtk::WrapMode::WordChar)
            .top_margin(8)
            .bottom_margin(8)
            .left_margin(12)
            .right_margin(12)
            .build();
        let note_scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            // Fixed taller starting size — GtkTextView reports a small
            // natural height (one line-ish) when empty, so
            // propagate_natural_height wasn't actually letting it grow.
            // Just force the height via height_request.
            .height_request(240)
            .child(&note_view)
            .css_classes(["log-note-editor"])
            .build();
        let note_caption = gtk::Label::builder()
            .label(gettext("Note (optional)"))
            .halign(gtk::Align::Start)
            .margin_start(12)
            .css_classes(["caption", "dimmed"])
            .build();
        // Programmatically associate the caption with the text view so
        // screen readers announce "Note (optional) text entry" when the
        // user tabs into the editor.
        note_view.update_relation(&[gtk::accessible::Relation::LabelledBy(
            &[note_caption.upcast_ref::<gtk::Accessible>()],
        )]);
        let note_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(6)
            .build();
        note_box.append(&note_caption);
        note_box.append(&note_scroll);

        // ── Assemble dialog ────────────────────────────────────────────
        let duration_group = adw::PreferencesGroup::builder()
            .title(gettext("Duration"))
            .build();
        duration_group.add(&hours_spin);
        duration_group.add(&minutes_spin);

        let time_group = adw::PreferencesGroup::builder()
            .title(gettext("Start time"))
            .build();
        time_group.add(&date_row);
        time_group.add(&time_hours_spin);
        time_group.add(&time_minutes_spin);

        let label_group = adw::PreferencesGroup::new();
        label_group.add(&label_expander);

        let content_box = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(18)
            .margin_start(12)
            .margin_end(12)
            .margin_top(12)
            .margin_bottom(12)
            .build();
        content_box.append(&duration_group);
        content_box.append(&time_group);
        content_box.append(&label_group);
        content_box.append(&note_box);

        let scrolled = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_height(true)
            .child(&content_box)
            .build();

        let cancel_btn = gtk::Button::builder()
            .label(gettext("_Cancel"))
            .use_underline(true)
            .build();
        let save_btn = gtk::Button::builder()
            .label(if is_edit { gettext("_Save") } else { gettext("_Add") })
            .use_underline(true)
            .css_classes(["suggested-action"])
            .build();

        let header = adw::HeaderBar::new();
        header.pack_start(&cancel_btn);
        header.pack_end(&save_btn);

        let update_save = clone!(
            #[weak] save_btn,
            #[weak] hours_spin,
            #[weak] minutes_spin,
            move || {
                save_btn.set_sensitive(
                    meditate_core::format::log_edit_duration_secs(
                        original_secs,
                        hours_spin.value() as i64,
                        minutes_spin.value() as i64,
                    )
                    .is_some(),
                );
            }
        );
        update_save();
        hours_spin.connect_value_notify(clone!(
            #[strong] update_save,
            move |_| update_save()
        ));
        minutes_spin.connect_value_notify(move |_| update_save());

        let toolbar_view = adw::ToolbarView::new();
        toolbar_view.add_top_bar(&header);
        toolbar_view.set_content(Some(&scrolled));
        // A failed save is shown in the dialog, which stays open.
        let toast_overlay = adw::ToastOverlay::new();
        toast_overlay.set_child(Some(&toolbar_view));

        // Wrap the dialog content in its own NavigationView so the
        // label chooser can push *inside* the dialog. Pushing onto the
        // main window's nav_view sends the chooser behind the dialog,
        // which is layered on top of the window.
        let dialog_root_page = adw::NavigationPage::builder()
            .tag("session-dialog-root")
            .title(if is_edit { gettext("Edit Session") } else { gettext("Add Session") })
            .child(&toast_overlay)
            .build();
        let dialog_nav_view = adw::NavigationView::new();
        dialog_nav_view.add(&dialog_root_page);

        let dialog = adw::Dialog::builder()
            .title(if is_edit { gettext("Edit Session") } else { gettext("Add Session") })
            .content_width(360)
            .child(&dialog_nav_view)
            .build();
        // A label renamed or deleted in the chooser: the Log behind the
        // dialog shows again with no tab switch to refresh it.
        {
            let obj = self.obj().clone();
            dialog.connect_closed(move |_| obj.refresh());
        }
        // The row shows the label as it is now when its page is back.
        {
            let obj = self.obj().clone();
            let selected_label_id = selected_label_id.clone();
            label_chooser_row.connect_map(move |row| {
                let Some(id) = selected_label_id.get() else { return; };
                let labels = obj.imp().get_app()
                    .and_then(|app| app.with_db(meditate_core::db::list_labels_from_db))
                    .and_then(std::result::Result::ok)
                    .unwrap_or_default();
                row.set_subtitle(&labels.iter().find(|l| l.id == id)
                    .map_or_else(|| gettext("(none, pick one)"), |l| l.name.clone()));
            });
        }

        // Now that the dialog's nav_view exists, wire the label
        // chooser-row tap to push the chooser onto it.
        {
            let obj = self.obj().clone();
            let selected_label_id = selected_label_id.clone();
            let label_chooser_row_outer = label_chooser_row.clone();
            let dialog_nav_view = dialog_nav_view.clone();
            label_chooser_row.connect_activated(move |_| {
                let imp = obj.imp();
                let Some(app) = imp.get_app() else { return; };
                let current_id = selected_label_id.get();
                let selected_label_id = selected_label_id.clone();
                let label_chooser_row = label_chooser_row_outer.clone();
                crate::labels::push_labels_chooser(
                    &dialog_nav_view,
                    &app,
                    current_id,
                    move |label| {
                        selected_label_id.set(Some(label.id));
                        label_chooser_row.set_subtitle(&label.name);
                    },
                );
            });
        }

        // Cancel
        cancel_btn.connect_clicked(clone!(
            #[weak] dialog,
            move |_| { dialog.close(); }
        ));

        // Save
        let obj = self.obj().clone();
        let selected_label_id_for_save = selected_label_id.clone();
        save_btn.connect_clicked(clone!(
            #[weak] dialog,
            #[weak] hours_spin,
            #[weak] minutes_spin,
            #[weak] time_hours_spin,
            #[weak] time_minutes_spin,
            #[weak] calendar,
            #[weak] label_expander,
            #[weak] note_buffer,
            #[weak] toolbar_view,
            move |_| {
                let imp = obj.imp();
                let Some(duration) = meditate_core::format::log_edit_duration_secs(
                    original_secs,
                    hours_spin.value() as i64,
                    minutes_spin.value() as i64,
                ) else {
                    return;
                };
                let cal_date = calendar.date();
                let start_time = chrono::NaiveDate::from_ymd_opt(
                    cal_date.year(), cal_date.month() as u32, cal_date.day_of_month() as u32,
                )
                .and_then(|date| date.and_hms_opt(
                    time_hours_spin.value() as u32,
                    time_minutes_spin.value() as u32,
                    original_second as u32),
                )
                .map_or_else(meditate_core::time::unix_now, meditate_core::time::local_naive_to_unix);
                let label_id = if label_expander.enables_expansion() {
                    selected_label_id_for_save.get()
                } else {
                    None
                };
                let note_text = note_buffer.text(
                    &note_buffer.start_iter(),
                    &note_buffer.end_iter(),
                    false,
                );
                let note = if note_text.is_empty() { None } else { Some(note_text.to_string()) };

                let data = SessionData {
                    start_time,
                    duration_secs: duration,
                    mode: original_mode,
                    label_id,
                    note,
                    guided_file_uuid: original_guided_file_uuid.clone(),
                    guided_file_name: original_guided_file_name.clone(),
                };

                if let Some(app) = imp.get_app() {
                    let saved = if let Some(id) = session_id {
                        app.with_db_in_log(|db| crate::db::update_session(db, id, &data))
                    } else {
                        app.with_db_in_log(|db| crate::db::create_session(db, &data).map(|_| ()))
                    };
                    if !write_ok(&toolbar_view, "log.edit.save", saved, Failed::Save) {
                        return;
                    }
                    // The loaded rows again, so Load more's pages stay
                    // (#334). A rename in the chooser marked the Log, and
                    // a failed read marks it: the close reads again.
                    let loaded = imp.sessions.borrow().len();
                    if !imp.read_sessions(&app, 0, (loaded as u32).max(meditate_core::db::LOG_PAGE_SIZE)) {
                        app.mark_stale(Refresh::LOG);
                    }
                }

                dialog.close();
            }
        ));

        dialog.present(Some(&*self.obj()));
    }
}

// ── Helpers ───────────────────────────────────────────────────────────────────

impl LogView {
    pub(crate) fn get_app(&self) -> Option<crate::application::MeditateApplication> {
        self.obj()
            .root()
            .and_then(|r| r.downcast::<gtk::Window>().ok())
            .and_then(|w| w.application())
            .and_then(|a| a.downcast::<crate::application::MeditateApplication>().ok())
    }
}

// ── Formatting ────────────────────────────────────────────────────────────────

fn format_date(unix_secs: i64) -> String {
    glib::DateTime::from_unix_local(unix_secs)
        .ok()
        .map(|dt| crate::format::short_date(&dt, true))
        .unwrap_or_default()
}



/// The filter dropdown's row for the active label: 0 is "All labels".
pub(super) fn filter_position(ids: &[i64], active: Option<i64>) -> u32 {
    active
        .and_then(|id| ids.iter().position(|&i| i == id))
        .map_or(0, |i| i as u32 + 1)
}
