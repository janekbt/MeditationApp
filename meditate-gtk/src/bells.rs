//! Interval-bell library UI — the NavigationPage pushed when the user
//! taps the "Interval Bells" row in the timer setup. Lists every
//! configured bell (regardless of enabled state) with a per-row Switch
//! to toggle enabled. A synthetic "Create new interval bell…" entry
//! sits at the top of the list to add a new default bell, mirroring
//! the label and sound choosers. The edit page reachable by tapping
//! a bell row is defined further down in this file.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::application::MeditateApplication;
use crate::Rebuilder;
use crate::db::{write_ok, Failed, IntervalBell, IntervalBellKind};
use meditate_core::bells::{bell_number_range, clamp_bell_time, BellTime, BellTimeField, TimeUnit};
use crate::i18n::gettext;

/// Push the bell-library page onto the window's nav view.
///
/// `on_changed` fires whenever the library's contents shift (an add,
/// a per-row enabled toggle, an edit or a delete). The window uses it to re-read the count for the "Manage
/// Bells" subtitle on the timer setup page.
pub(crate) fn push_bells_page<F>(
    nav_view: &adw::NavigationView,
    app: &MeditateApplication,
    start_bar: &gtk::Widget,
    on_changed: F,
) -> Rebuilder
where F: Fn() + Clone + 'static,
{
    let group = adw::PreferencesGroup::new();
    let rows: Rc<RefCell<Vec<adw::ActionRow>>> = Rc::new(RefCell::new(Vec::new()));

    let prefs_page = adw::PreferencesPage::new();
    prefs_page.add(&group);

    let header = adw::HeaderBar::builder()
        .show_back_button(true)
        .build();

    // Its own overlay: a failed save must show on this page.
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&prefs_page));
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&toast_overlay));
    toolbar.add_bottom_bar(start_bar);
    toolbar.set_bottom_bar_style(adw::ToolbarStyle::Flat);

    let page = adw::NavigationPage::builder()
        .tag("interval-bells")
        // Leaves the stack once a session runs, as Session and Bells do.
        .css_classes(["with-start-bar"])
        .title(gettext("Interval Bells"))
        .child(&toolbar)
        .build();

    let nav_view_clone = nav_view.clone();
    let app_clone = app.clone();
    let rebuilder = crate::Rebuilder::new(&page, move |rebuilder| {
        rebuild_list(&group, &rows, &app_clone, &nav_view_clone, rebuilder.clone(), on_changed.clone());
    });

    // Built as the page starts to show: when pushed, and back from the
    // edit page or a chooser (a bell, sound or pattern may have changed).
    let rebuilder_for_showing = rebuilder.clone();
    page.connect_showing(move |_| {
        // Back from the edit page: its waiting number first (#363).
        crate::volume_row::Settle::flush_all();
        rebuilder_for_showing.rebuild();
    });
    nav_view.push(&page);
    rebuilder
}

/// Drop all rows from the group and re-add them from the current DB
/// state. Called as the page starts to show, and after a write on the
/// list page itself; a row's Switch writes without a rebuild.
fn rebuild_list(
    group: &adw::PreferencesGroup,
    rows: &Rc<RefCell<Vec<adw::ActionRow>>>,
    app: &MeditateApplication,
    nav_view: &adw::NavigationView,
    rebuilder: Rebuilder,
    on_changed: impl Fn() + Clone + 'static,
) {
    // A bell that can't ring (past the Timer's end, timed from the end
    // in Stopwatch, or muted) shows off and greyed; the saved switch
    // stays. Unreadable: the rows stay as shown (#308).
    let read = crate::timer::setup_read(app, |db| Ok((db.list_interval_bells()?, meditate_core::bells::RingLimits::from_db(db)?)));
    // A page built before keeps its rows; a new one still gets its
    // Create row below.
    if read.is_none() && !rows.borrow().is_empty() {
        return;
    }
    for row in rows.borrow_mut().drain(..) {
        group.remove(&row);
    }

    // Synthetic "Create new interval bell…" entry, always at the top —
    // matches the label and sound choosers' creation affordance and
    // keeps the action thumb-reachable on a phone instead of tucked
    // into the headerbar.
    let create_row = build_create_row(app, nav_view, rebuilder.clone(), on_changed.clone());
    group.add(&create_row);
    rows.borrow_mut().push(create_row);
    let Some((bells, limits)) = read else { return };

    // Unreadable: the names stay empty, never "Missing" (#365).
    let library = crate::db::read_or_say("bells.names", app.with_db(super::db::Database::list_bell_sounds));

    if bells.is_empty() {
        let row = empty_state_row();
        group.add(&row);
        rows.borrow_mut().push(row);
        return;
    }

    for bell in bells {
        let row = build_bell_row(
            &bell,
            app,
            nav_view,
            rebuilder.clone(),
            on_changed.clone(),
            limits,
            library.as_deref(),
        );
        group.add(&row);
        rows.borrow_mut().push(row);
    }
}

/// Build the synthetic top row that creates a new interval bell with
/// sensible defaults (every 5 min, no jitter, bundled bowl) and drills
/// straight into the edit page so the user can dial it in immediately.
fn build_create_row(
    app: &MeditateApplication,
    nav_view: &adw::NavigationView,
    rebuilder: Rebuilder,
    on_changed: impl Fn() + Clone + 'static,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(gettext("Create new interval bell…"))
        .activatable(true)
        .build();
    let plus = gtk::Image::from_icon_name("list-add-symbolic");
    plus.add_css_class("dim-label");
    row.add_suffix(&plus);

    let app_for_create = app.clone();
    let nav_view_for_create = nav_view.clone();
    let rebuilder_for_create = rebuilder.clone();
    let on_changed_for_create = on_changed.clone();
    row.connect_activated(move |row| {
        let created = app_for_create.with_db(|db| db.insert_interval_bell(&meditate_core::IntervalBell::new_default()));
        let new_uuid = match created {
            Some(Ok(uuid)) => Some(uuid.into_string()),
            failed => {
                write_ok(row, "bell.add", failed, Failed::Save);
                None
            }
        };

        on_changed_for_create();

        // Drill into the new bell's edit page; the list rebuilds as it
        // shows again. Without one, rebuild it now.
        match new_uuid {
            Some(uuid) => push_edit_page(&nav_view_for_create, &app_for_create, &uuid, on_changed_for_create.clone()),
            None => rebuilder_for_create.rebuild(),
        }
    });

    row
}

fn build_bell_row(
    bell: &IntervalBell,
    app: &MeditateApplication,
    nav_view: &adw::NavigationView,
    rebuilder: Rebuilder,
    on_changed: impl Fn() + Clone + 'static,
    limits: meditate_core::bells::RingLimits,
    library: Option<&[meditate_core::db::BellSound]>,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title(bell_title(bell))
        .subtitle(library.map(|l| render_resolved_name(meditate_core::bells::sound_name(bell.sound_uuid.as_str(), l))).unwrap_or_default())
        .activatable(true)
        .build();

    // A bell that can't ring shows OFF + insensitive without touching
    // the saved flag; it comes back once it can ring. The row stays
    // activatable so the user can still drill into Edit.
    let switch_state = meditate_core::bells::bell_row_switch_state(bell, limits);
    if !switch_state.sensitive {
        row.add_css_class("dim-label");
    }
    let switch = gtk::Switch::builder()
        .active(switch_state.active)
        .sensitive(switch_state.sensitive)
        .valign(gtk::Align::Center)
        .build();

    // Toggle persists immediately. No list rebuild needed for an
    // enabled flip — the row's title/subtitle don't change, only the
    // count subtitle on the timer setup page.
    let bell_uuid_for_toggle = bell.uuid.to_string();
    let app_for_toggle = app.clone();
    let on_changed_for_toggle = on_changed.clone();
    // What is stored, so a failed save shows it again however often
    // the switch moved meanwhile.
    let stored = std::rc::Rc::new(std::cell::Cell::new(bell.enabled));
    switch.connect_active_notify(move |s| {
        // Already stored, the spring-back too: nothing to save.
        if s.is_active() == stored.get() {
            return;
        }
        let written = app_for_toggle.with_db(|db| {
            db.set_interval_bell_enabled(&bell_uuid_for_toggle, s.is_active())
        });
        if !write_ok(s, "bell.enable", written, Failed::Save) {
            // Without a second save; on the next turn, as GTK is still in
            // its own toggle.
            let (s, stored) = (s.clone(), stored.clone());
            gtk::glib::idle_add_local_once(move || s.set_active(stored.get()));
            return;
        }
        stored.set(s.is_active());
        on_changed_for_toggle();
    });
    row.add_suffix(&switch);

    // Inline delete: small icon-only destructive button next to the
    // switch. Same confirmation dialog the edit page uses.
    // .destructive-action on a flat button tints just the symbolic
    // icon red via libadwaita's currentColor — no red background fill,
    // which would be too loud on a list row that's mostly chrome.
    let delete_btn = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(gettext("Delete bell"))
        .css_classes(["flat", "circular", "destructive-action"])
        .valign(gtk::Align::Center)
        .build();
    let bell_uuid_for_del = bell.uuid.to_string();
    let app_for_del = app.clone();
    let rebuilder_for_del = rebuilder.clone();
    let on_changed_for_del = on_changed.clone();
    // Weak: the row owns the button, so a strong row here would keep every rebuilt-away row alive.
    let row_for_del = row.downgrade();
    delete_btn.connect_clicked(move |_| {
        let Some(row) = row_for_del.upgrade() else { return };
        let (rebuilder, on_changed) = (rebuilder_for_del.clone(), on_changed_for_del.clone());
        confirm_and_delete(&row, &app_for_del, &bell_uuid_for_del, move || {
            rebuilder.rebuild();
            on_changed();
        });
    });
    row.add_suffix(&delete_btn);
    // No set_activatable_widget — we want a tap on the row body to
    // emit `activated` and push the edit page; taps on the switch
    // and delete button handle themselves as their own widgets.

    let bell_uuid_for_edit = bell.uuid.to_string();
    let app_for_edit = app.clone();
    let nav_view_for_edit = nav_view.clone();
    let on_changed_for_edit = on_changed.clone();
    row.connect_activated(move |_| {
        push_edit_page(
            &nav_view_for_edit,
            &app_for_edit,
            &bell_uuid_for_edit,
            on_changed_for_edit.clone(),
        );
    });
    row
}

/// The delete confirmation, from a list row or the edit page; `after` runs
/// once the delete is written.
fn confirm_and_delete(
    anchor: &impl IsA<gtk::Widget>,
    app: &MeditateApplication,
    bell_uuid: &str,
    after: impl Fn() + 'static,
) {
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Delete Bell?"))
        .body(gettext("This bell will no longer ring during sessions."))
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));
    dialog.add_response("delete", &gettext("Delete"));
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);

    let app = app.clone();
    let uuid = bell_uuid.to_string();
    let anchor_for_failure = anchor.as_ref().clone();
    dialog.connect_response(None, move |_, id| {
        if id != "delete" { return; }
        let deleted = app.with_db(|db| db.delete_interval_bell(&uuid));
        if write_ok(&anchor_for_failure, "bell.delete", deleted, Failed::Delete) {
            after();
        }
    });
    dialog.present(Some(anchor));
}

fn empty_state_row() -> adw::ActionRow {
    // Subdued helper text rendered as an unframed row with the same
    // .dim-label styling we use elsewhere for in-context hints.
    let row = adw::ActionRow::builder()
        .title(gettext("No interval bells configured"))
        .subtitle(gettext("Tap the row above to add one"))
        .activatable(false)
        .selectable(false)
        .build();
    row.add_css_class("dim-label");
    row
}

/// Concise human-readable summary of a bell — fits on a single
/// AdwActionRow title line on the Librem 5 portrait. Maps the
/// typed key from core to the user-facing translated string.
fn bell_title(bell: &IntervalBell) -> String {
    use crate::i18n::ngettext;
    use meditate_core::bells::BellTitleKey;
    use TimeUnit::{Min, Sec};
    let key = meditate_core::bells::bell_title_key(bell);
    let (BellTitleKey::Every { time, .. } | BellTitleKey::At { time } | BellTitleKey::BeforeEnd { time }) = key;
    let (n, count) = (time.number().to_string(), time.number());
    let title = match (key, time.unit) {
        (BellTitleKey::Every { .. }, Min) =>
            ngettext("Every 1 min", "Every {n} min", count).replace("{n}", &n),
        (BellTitleKey::Every { .. }, Sec) =>
            ngettext("Every 1 s", "Every {n} s", count).replace("{n}", &n),
        (BellTitleKey::At { .. }, Min) =>
            ngettext("At 1 min", "At {n} min", count).replace("{n}", &n),
        (BellTitleKey::At { .. }, Sec) =>
            ngettext("At 1 s", "At {n} s", count).replace("{n}", &n),
        (BellTitleKey::BeforeEnd { .. }, Min) =>
            ngettext("1 min before end", "{n} min before end", count).replace("{n}", &n),
        (BellTitleKey::BeforeEnd { .. }, Sec) =>
            ngettext("1 s before end", "{n} s before end", count).replace("{n}", &n),
    };
    let BellTitleKey::Every { jitter, step, .. } = key else { return title };
    let template = match (jitter, step) {
        (None, None) => return title,
        (Some(_), None) => gettext("{every} ±{jitter}"),
        (None, Some(_)) => gettext("{every}, +{step}"),
        (Some(_), Some(_)) => gettext("{every} ±{jitter}, +{step}"),
    };
    template
        .replace("{jitter}", &jitter.map(bell_time_text).unwrap_or_default())
        .replace("{step}", &step.map(bell_time_text).unwrap_or_default())
        .replace("{every}", &title)
}

/// "5 min" or "30 s".
fn bell_time_text(t: BellTime) -> String {
    match t.unit {
        TimeUnit::Min => gettext("{n} min"),
        TimeUnit::Sec => gettext("{n} s"),
    }
    .replace("{n}", &t.number().to_string())
}

/// Render a core `ResolvedName` to subtitle text. `Resolved` passes
/// through; `Missing` becomes a localized affordance so a user (or
/// SR) sees that the row needs re-picking rather than just an empty
/// subtitle. Single rendering point so the `gettext` call lives in
/// one place — the Android shell will have its own equivalent using
/// `strings.xml`.
pub(crate) fn render_resolved_name(name: meditate_core::bells::ResolvedName) -> String {
    match name {
        meditate_core::bells::ResolvedName::Resolved(s) => s,
        meditate_core::bells::ResolvedName::Missing => gettext("Missing"),
    }
}

/// Look up a bell-sound's display name from the bell_sounds library.
/// Pulls the library from the DB and delegates the lookup to core,
/// then renders core's `ResolvedName` to subtitle text.
fn sound_name(app: &MeditateApplication, uuid: &str) -> String {
    name_text(app.with_db(|db| meditate_core::bells::resolve_sound_name(db, uuid)))
}

/// Same as sound_name but for vibration_patterns.
fn pattern_name(app: &MeditateApplication, uuid: &str) -> String {
    name_text(app.with_db(|db| meditate_core::bells::resolve_pattern_name(db, uuid)))
}

/// A row's sound or pattern name; empty when it can't be read (see
/// `read_or_say`).
pub(crate) fn name_text<E: std::fmt::Debug>(read: Option<Result<meditate_core::bells::ResolvedName, E>>) -> String {
    crate::db::read_or_say("bells.names", read).map(render_resolved_name).unwrap_or_default()
}

/// A bell time row: a number with an s/min switch beside it.
#[derive(Clone)]
struct TimeRow {
    row: adw::SpinRow,
    unit: adw::ToggleGroup,
    field: BellTimeField,
}

impl TimeRow {
    fn new(title: &str, subtitle: Option<&str>, field: BellTimeField, initial: BellTime) -> TimeRow {
        let (lo, hi) = bell_number_range(field, initial.unit);
        let row = adw::SpinRow::builder()
            .title(title)
            .adjustment(&gtk::Adjustment::new(
                f64::from(initial.number()), f64::from(lo), f64::from(hi), 1.0, 5.0, 0.0,
            ))
            .build();
        if let Some(subtitle) = subtitle {
            row.set_subtitle(subtitle);
        }
        let unit = adw::ToggleGroup::builder()
            .css_classes(["round"])
            .homogeneous(true)
            .valign(gtk::Align::Center)
            .build();
        unit.add(adw::Toggle::builder().name("s").label(gettext("s")).tooltip(gettext("Seconds")).build());
        unit.add(adw::Toggle::builder().name("min").label(gettext("min")).tooltip(gettext("Minutes")).build());
        unit.set_active_name(Some(initial.unit.as_db_str()));
        row.add_suffix(&unit);
        TimeRow { row, unit, field }
    }

    /// Show `time` without reporting it as a change; callers hold
    /// their populating guard around this.
    fn set(&self, time: BellTime) {
        let (lo, hi) = bell_number_range(self.field, time.unit);
        self.unit.set_active_name(Some(time.unit.as_db_str()));
        let adj = self.row.adjustment();
        adj.set_lower(f64::from(lo));
        adj.set_upper(f64::from(hi));
        self.row.set_value(f64::from(time.number()));
    }

    /// `f` gets the row and its time whenever the number or the unit
    /// changes. Flipping the unit keeps the number, clamped to the new
    /// unit's range.
    fn connect_changed(&self, f: impl Fn(&adw::SpinRow, BellTime) + 'static) {
        let unit_of = |group: &adw::ToggleGroup| {
            group.active_name().as_deref().and_then(TimeUnit::from_db_str)
        };
        let f = Rc::new(f);
        let flipping = Rc::new(std::cell::Cell::new(false));
        let field = self.field;
        let (f2, flipping2, group) = (f.clone(), flipping.clone(), self.unit.clone());
        self.row.connect_notify_local(Some("value"), move |row, _| {
            if flipping2.get() { return; }
            let Some(unit) = unit_of(&group) else { return };
            f2(row, clamp_bell_time(field, row.value().round() as u32, unit));
        });
        // Weak: the row holds its unit toggle.
        let row = self.row.downgrade();
        self.unit.connect_active_name_notify(move |group| {
            let (Some(unit), Some(row)) = (unit_of(group), row.upgrade()) else { return };
            let (lo, hi) = bell_number_range(field, unit);
            flipping.set(true);
            let adj = row.adjustment();
            adj.set_lower(f64::from(lo));
            adj.set_upper(f64::from(hi));
            row.set_value(row.value().clamp(f64::from(lo), f64::from(hi)));
            flipping.set(false);
            f(&row, clamp_bell_time(field, row.value().round() as u32, unit));
        });
    }
}

/// Persist the current snapshot via the shell's `edit_interval_bell`
/// pass-through and update Setup's count; the hidden list rebuilds when
/// it shows again. Hoisted out of `push_edit_page` so each
/// field-handler can call it from its own captured clones.
fn write_back_bell(
    anchor: &impl IsA<gtk::Widget>,
    app: &MeditateApplication,
    snap: &Rc<RefCell<IntervalBell>>,
    on_changed: &(impl Fn() + Clone + 'static),
) {
    let s = snap.borrow().clone();
    let written = app.with_db(|db| meditate_core::preset_config::edit_interval_bell(db, &s));
    // A preset rings the old bell: the page edits the new one from now on.
    if let Some(Ok(meditate_core::preset_config::BellEdit::Copied(uuid))) = &written {
        snap.borrow_mut().uuid = uuid.clone();
        crate::db::show_toast(anchor, gettext("Saved as a new bell, your presets keep the old one"));
    }
    write_ok(anchor, "bell.update", written, Failed::Save);
    on_changed();
}

/// Edit page for one bell, pushed when the user taps a row in the
/// list. Save-as-you-go: every field change persists immediately
/// (with a populating-style guard during the initial load) and updates
/// the timer setup's subtitle. Delete asks for confirmation via
/// Adw.AlertDialog and pops the page on confirm.
fn push_edit_page(
    nav_view: &adw::NavigationView,
    app: &MeditateApplication,
    bell_uuid: &str,
    on_changed: impl Fn() + Clone + 'static,
) {
    // Resolve the bell. If it's gone (raced with a delete from a peer
    // sync, say), bail silently — pushing an edit page for a row that
    // no longer exists would just confuse the user.
    let Some(bell) = lookup_bell(app, bell_uuid) else {
        return;
    };

    let prefs_page = adw::PreferencesPage::new();

    // ── Form group ─────────────────────────────────────────────────
    // A boxed list, not a preferences group: the group puts the Type
    // block's revealers below its card instead of in it.
    let form = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();

    // Kind combo — three entries matching IntervalBellKind. The user-
    // facing strings are gettext'd.
    let kind_choices = [
        gettext("Repeating"),
        gettext("At time from start"),
        gettext("Before end"),
    ];
    let kind_refs: Vec<&str> = kind_choices.iter().map(std::string::String::as_str).collect();
    let kind_row = adw::ComboRow::builder()
        .title(gettext("Kind"))
        .model(&gtk::StringList::new(&kind_refs))
        .selected(bell.kind.index())
        .build();
    form.append(&kind_row);

    // Time — common to all kinds; its meaning shifts with kind.
    let time_row = TimeRow::new(&gettext("Time"), None, BellTimeField::Time, bell.time);
    form.append(&time_row.row);

    // Jitter and step only mean something for the Repeating kind.
    // Visibility gates on kind below.
    let jitter_row = TimeRow::new(
        &gettext("Jitter"),
        Some(&gettext("Random shift of each ring")),
        BellTimeField::Jitter,
        bell.jitter,
    );
    jitter_row.row.set_visible(bell.kind == IntervalBellKind::Interval);
    form.append(&jitter_row.row);
    let step_row = TimeRow::new(
        &gettext("Step"),
        Some(&gettext("Added to the gap after each ring")),
        BellTimeField::Step,
        bell.step,
    );
    step_row.row.set_visible(bell.kind == IntervalBellKind::Interval);
    form.append(&step_row.row);

    // Type, Sound, Volume and Pattern: the Setup bells' rows. The
    // Volume row is wired below once the snapshot exists.
    let rows = crate::timer::BellRows::new(&gettext("Sound"));
    rows.add_to(|row| form.append(row));
    rows.show(bell.signal_mode);
    rows.sound_row.set_subtitle(&sound_name(app, bell.sound_uuid.as_str()));
    rows.pattern_row.set_subtitle(&pattern_name(app, bell.vibration_pattern_uuid.as_str()));
    let (sound_row, volume_row, pattern_row) = (rows.sound_row.clone(), rows.volume_row.clone(), rows.pattern_row.clone());

    let form_group = adw::PreferencesGroup::new();
    form_group.add(&form);
    prefs_page.add(&form_group);

    // ── Delete group ───────────────────────────────────────────────
    let delete_group = adw::PreferencesGroup::new();
    let delete_btn = gtk::Button::builder()
        .label(gettext("Delete Bell"))
        .css_classes(["destructive-action", "pill"])
        .halign(gtk::Align::Center)
        .margin_top(12)
        .build();
    delete_group.add(&delete_btn);
    prefs_page.add(&delete_group);

    // ── Page chrome ────────────────────────────────────────────────
    let header = adw::HeaderBar::builder().show_back_button(true).build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    // Its own overlay: a failed save must show on this page.
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&prefs_page));
    toolbar.set_content(Some(&toast_overlay));
    let page = adw::NavigationPage::builder()
        .tag("interval-bell-edit")
        .title(gettext("Edit Bell"))
        .child(&toolbar)
        .build();

    // ── Save-as-you-go wiring ──────────────────────────────────────
    // Snapshot of the current bell's state lives behind a RefCell so
    // each per-field handler reads the OTHER fields without re-querying
    // the DB. Updated whenever a handler writes back.
    let initial_volume = bell.volume;
    let snapshot = Rc::new(RefCell::new(bell));
    let populating = Rc::new(std::cell::Cell::new(false));

    // Back from a chooser: the sound or pattern may have been renamed
    // or deleted there.
    {
        let snap = snapshot.clone();
        let app = app.clone();
        let sound_row = sound_row.clone();
        let pattern_row = pattern_row.clone();
        page.connect_shown(move |_| {
            let s = snap.borrow();
            sound_row.set_subtitle(&sound_name(&app, s.sound_uuid.as_str()));
            pattern_row.set_subtitle(&pattern_name(&app, s.vibration_pattern_uuid.as_str()));
        });
    }

    // Volume: save-as-you-go like the other fields, then play the
    // bell at the new level. Leaving the page stops that preview.
    let volume = crate::volume_row::VolumeRow::install(&volume_row, || Some(()), {
        let snap = snapshot.clone();
        let app = app.clone();
        let on_changed = on_changed.clone();
        // Weak: the row holds this. A row already gone still saves; its
        // failure goes to the page in view.
        let volume_row = volume_row.downgrade();
        move |(), volume| {
            let anchor = volume_row.upgrade().map_or_else(|| gtk::Label::new(None).upcast(), Cast::upcast::<gtk::Widget>);
            snap.borrow_mut().volume = volume;
            write_back_bell(&anchor, &app, &snap, &on_changed);
            Some(snap.borrow().sound_uuid.to_string())
        }
    });
    volume.set_volume(initial_volume);
    // Held + writes the bell once the number rests (#363), and as the
    // page goes. Other fields write the whole bell at once; the waiting
    // write then changes nothing.
    let settle = crate::volume_row::Settle::default();
    // A chooser opening on top saves it too.
    let flush = settle.clone();
    page.connect_hiding(move |_| flush.flush());
    page.connect_hidden(|_| crate::sound::stop_preview());

    // Kind changes also flip jitter row visibility.
    let snap_for_kind = snapshot.clone();
    let app_for_kind = app.clone();
    let on_changed_for_kind = on_changed.clone();
    let jitter_row_clone = jitter_row.clone();
    let step_row_clone = step_row.clone();
    let populating_for_kind = populating.clone();
    kind_row.connect_selected_notify(move |row| {
        let new_kind = IntervalBellKind::from_index(row.selected().into());
        {
            let mut s = snap_for_kind.borrow_mut();
            s.kind = new_kind;
            (s.jitter, s.step) = meditate_core::bells::bell_kind_offsets(new_kind, s.jitter, s.step);
            populating_for_kind.set(true);
            jitter_row_clone.set(s.jitter);
            step_row_clone.set(s.step);
            populating_for_kind.set(false);
        }
        jitter_row_clone.row.set_visible(new_kind == IntervalBellKind::Interval);
        step_row_clone.row.set_visible(new_kind == IntervalBellKind::Interval);
        write_back_bell(row, &app_for_kind, &snap_for_kind, &on_changed_for_kind);
    });

    for row in [&time_row, &jitter_row, &step_row] {
        let field = row.field;
        let snap = snapshot.clone();
        let app = app.clone();
        let on_changed = on_changed.clone();
        let populating = populating.clone();
        let settle = settle.clone();
        row.connect_changed(move |row, time| {
            if populating.get() { return; }
            {
                let mut s = snap.borrow_mut();
                match field {
                    BellTimeField::Time => s.time = time,
                    BellTimeField::Jitter => s.jitter = time,
                    BellTimeField::Step => s.step = time,
                }
            }
            let (row, app, snap, on_changed) = (row.clone(), app.clone(), snap.clone(), on_changed.clone());
            settle.later(move || write_back_bell(&row, &app, &snap, &on_changed));
        });
    }

    // Sound activation: walk to window, push chooser, on pick update
    // the bell + the row subtitle. The chooser handles its own preview
    // playback so we don't need to gate on a populating flag here.
    let snap_for_sound = snapshot.clone();
    let app_for_sound = app.clone();
    let on_changed_for_sound = on_changed.clone();
    sound_row.connect_activated(move |row| {
        let Some(window) = row.root()
            .and_then(|r| r.downcast::<crate::window::MeditateWindow>().ok())
        else { return; };
        let current = Some(snap_for_sound.borrow().sound_uuid.to_string());
        let snap = snap_for_sound.clone();
        let app = app_for_sound.clone();
        let on_changed = on_changed_for_sound.clone();
        let sound_row = row.clone();
        let volume = snap.borrow().volume;
        window.push_sound_chooser(
            &app_for_sound,
            crate::db::BellSoundCategory::General,
            current,
            volume,
            move |uuid| {
                snap.borrow_mut().sound_uuid = uuid.clone().into();
                sound_row.set_subtitle(&sound_name(&app, &uuid));
                write_back_bell(&sound_row, &app, &snap, &on_changed);
            },
        );
    });

    // Pattern row — taps push the vibration-pattern chooser.
    let snap_for_pat = snapshot.clone();
    let app_for_pat = app.clone();
    let on_changed_for_pat = on_changed.clone();
    pattern_row.connect_activated(move |row| {
        let Some(window) = row.root()
            .and_then(|r| r.downcast::<crate::window::MeditateWindow>().ok())
        else { return; };
        let current = Some(snap_for_pat.borrow().vibration_pattern_uuid.to_string());
        let snap = snap_for_pat.clone();
        let app = app_for_pat.clone();
        let on_changed = on_changed_for_pat.clone();
        let pattern_row = row.clone();
        window.push_vibrations_chooser(&app_for_pat, current, move |uuid| {
            snap.borrow_mut().vibration_pattern_uuid = uuid.clone().into();
            pattern_row.set_subtitle(&pattern_name(&app, &uuid));
            write_back_bell(&pattern_row, &app, &snap, &on_changed);
        });
    });

    // Type: the rows show what plays; the choice goes into the snap.
    let snap_for_sig = snapshot.clone();
    let app_for_sig = app.clone();
    let on_changed_for_sig = on_changed.clone();
    // Weak: the toggle holds this closure.
    let toggle = rows.toggle.downgrade();
    rows.connect_signal(move |mode| {
        let Some(toggle) = toggle.upgrade() else { return; };
        snap_for_sig.borrow_mut().signal_mode = mode;
        write_back_bell(&toggle, &app_for_sig, &snap_for_sig, &on_changed_for_sig);
    });

    // ── Delete ────────────────────────────────────────────────────
    let app_for_delete = app.clone();
    let snap_for_delete = snapshot.clone();
    let nav_view_for_delete = nav_view.clone();
    let on_changed_for_delete = on_changed.clone();
    delete_btn.connect_clicked(move |btn| {
        let uuid = snap_for_delete.borrow().uuid.clone();
        let (nav_view, on_changed) = (nav_view_for_delete.clone(), on_changed_for_delete.clone());
        confirm_and_delete(btn, &app_for_delete, uuid.as_str(), move || {
            on_changed();
            // The list rebuilds as it shows again.
            nav_view.pop();
        });
    });

    nav_view.push(&page);
}

fn lookup_bell(app: &MeditateApplication, uuid: &str) -> Option<IntervalBell> {
    app.with_db(|db| db.find_interval_bell(uuid)).and_then(std::result::Result::ok).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Leaving the page frees it and every widget in it (#352).
    /// The bell's edit page too, pushed over the list.
    #[test]
    fn a_closed_bells_page_is_freed() {
        crate::gtk_test::run(|| {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            let bell = app.with_db(|db| db.list_interval_bells().unwrap()).unwrap().remove(0);
            // The Timer's own start bar: its time follows the Timer's.
            let timer: crate::timer::TimerView = gtk::glib::Object::new();
            crate::gtk_test::assert_freed_when_popped(&nav, || {
                push_bells_page(&nav, &app, &timer.build_start_bar(), || {});
                // Its rows are there.
                crate::gtk_test::row_button(&nav, &bell_title(&bell), crate::gtk_test::DELETE);
            });
            crate::gtk_test::assert_freed_when_popped(&nav, || push_edit_page(&nav, &app, bell.uuid.as_str(), || {}));
        });
    }

    /// Holding + on a bell's Time writes the bell once, when the number
    /// rests (#363); leaving the page with a number waiting saves it.
    #[test]
    fn a_held_bell_time_is_saved_once_it_rests() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            let timer: crate::timer::TimerView = gtk::glib::Object::new();
            push_bells_page(&nav, &app, &timer.build_start_bar(), || {});
            let uuid = app.with_db(|db| db.list_interval_bells().unwrap()).unwrap().remove(0).uuid;
            let stored = || lookup_bell(&app, uuid.as_str()).unwrap().time.number();
            let saves = Rc::new(std::cell::Cell::new(0));
            let counted = saves.clone();
            push_edit_page(&nav, &app, uuid.as_str(), move || counted.set(counted.get() + 1));
            let page = nav.visible_page().unwrap();
            let time = crate::gtk_test::widgets_in(&page).into_iter()
                .find_map(|w| w.downcast::<adw::SpinRow>().ok().filter(|r| r.title() == "Time"))
                .expect("the Time row");
            let start = time.value() as u32;
            for v in start + 1..=start + 10 {
                time.set_value(f64::from(v));
                crate::gtk_test::settle();
            }
            assert_eq!(saves.get(), 0, "nothing while it moves");
            assert_eq!(stored(), start);
            crate::gtk_test::pump_until(|| saves.get() > 0);
            assert_eq!((saves.get(), stored()), (1, start + 10), "once, with the last number");

            time.set_value(f64::from(start + 11));
            nav.pop();
            crate::gtk_test::settle();
            assert_eq!(stored(), start + 11, "saved as the page goes");
            // The list shows it.
            let title = bell_title(&lookup_bell(&app, uuid.as_str()).unwrap());
            crate::gtk_test::row(&nav, &title);
            let later = std::time::Instant::now() + std::time::Duration::from_millis(600);
            crate::gtk_test::pump_until(|| std::time::Instant::now() > later);
            assert_eq!(saves.get(), 2, "and not again");
        });
    }

    fn b(kind: IntervalBellKind, time: BellTime, jitter: BellTime, step: BellTime) -> IntervalBell {
        IntervalBell {
            id: 0,
            uuid: "u".into(),
            kind,
            time,
            jitter,
            step,
            sound_uuid: "bowl".into(),
            vibration_pattern_uuid: crate::db::BUNDLED_PATTERN_PULSE_UUID.into(),
            signal_mode: crate::db::SignalMode::Sound,
            enabled: true,
            created_iso: "2026-05-03T00:00:00Z".into(),
            volume: Default::default(),
        }
    }

    fn s(n: u32) -> BellTime { BellTime::new(n, TimeUnit::Sec) }
    fn m(n: u32) -> BellTime { BellTime::new(n, TimeUnit::Min) }
    const NONE: BellTime = BellTime::ZERO;

    #[test]
    fn bell_title_formats_interval_without_jitter_as_every_n_min() {
        assert_eq!(bell_title(&b(IntervalBellKind::Interval, m(5), NONE, NONE)), "Every 5 min");
    }

    #[test]
    fn bell_title_names_time_jitter_and_step_with_their_units() {
        assert_eq!(
            bell_title(&b(IntervalBellKind::Interval, s(120), m(1), s(5))),
            "Every 120 s ±1 min, +5 s"
        );
        assert_eq!(bell_title(&b(IntervalBellKind::Interval, s(45), NONE, NONE)), "Every 45 s");
        assert_eq!(bell_title(&b(IntervalBellKind::Interval, m(9), NONE, s(30))), "Every 9 min, +30 s");
        assert_eq!(bell_title(&b(IntervalBellKind::Interval, m(9), s(30), NONE)), "Every 9 min ±30 s");
    }

    #[test]
    fn bell_title_formats_fixed_from_start_as_at_n_min() {
        assert_eq!(bell_title(&b(IntervalBellKind::FixedFromStart, m(10), NONE, NONE)), "At 10 min");
        assert_eq!(bell_title(&b(IntervalBellKind::FixedFromStart, s(90), NONE, NONE)), "At 90 s");
    }

    #[test]
    fn bell_title_formats_fixed_from_end_as_n_min_before_end() {
        assert_eq!(bell_title(&b(IntervalBellKind::FixedFromEnd, m(5), NONE, NONE)), "5 min before end");
        assert_eq!(bell_title(&b(IntervalBellKind::FixedFromEnd, s(30), NONE, NONE)), "30 s before end");
    }

    #[test]
    fn bell_pages_reread_names_when_shown() {
        // #84: a sound or pattern renamed or deleted in a chooser
        // shows its new name (or "Missing") on coming back. A failure
        // on either page shows on that page.
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            let mine = crate::gtk_test::bell_sound(&app, Some("My Chime"));
            let mut bell = app.with_db(|db| db.list_interval_bells().unwrap()).unwrap().remove(0);
            bell.sound_uuid = mine.uuid.clone();
            app.with_db(|db| db.update_interval_bell(&bell)).unwrap().unwrap();
            let timer: crate::timer::TimerView = gtk::glib::Object::new();
            push_bells_page(&nav, &app, &timer.build_start_bar(), || {});
            let list = nav.visible_page().unwrap();
            let title = bell_title(&bell);
            let row = crate::gtk_test::row(&nav, &title);
            assert_eq!(row.subtitle().as_deref(), Some("My Chime"));
            push_edit_page(&nav, &app, bell.uuid.as_str(), || {});
            let edit = nav.visible_page().unwrap();
            let sound = crate::gtk_test::row(&nav, "Sound");
            assert_eq!(sound.subtitle().as_deref(), Some("My Chime"));
            app.with_db(|db| db.rename_bell_sound(mine.uuid.as_str(), "Our Chime")).unwrap().unwrap();
            edit.emit_by_name::<()>("shown", &[]);
            assert_eq!(sound.subtitle().as_deref(), Some("Our Chime"), "the edit page re-reads");
            nav.pop();
            crate::gtk_test::settle();
            assert_eq!(crate::gtk_test::row(&nav, &title).subtitle().as_deref(), Some("Our Chime"), "the list re-reads");
            for page in [&list, &edit] {
                assert!(crate::gtk_test::widgets_in(page).iter().any(|w| w.is::<adw::ToastOverlay>()), "its own overlay");
            }
        });
    }

    /// #366: a switch whose save failed stayed flipped, so a bell the
    /// database has off looked on.
    #[test]
    fn a_bells_switch_springs_back_when_its_save_fails() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            let bell = app.with_db(|db| db.list_interval_bells().unwrap()).unwrap().remove(0);
            let timer: crate::timer::TimerView = gtk::glib::Object::new();
            push_bells_page(&nav, &app, &timer.build_start_bar(), || {});
            let row = crate::gtk_test::row(&nav, &bell_title(&bell));
            let switch = crate::gtk_test::widgets_in(&row).into_iter().find_map(|w| w.downcast::<gtk::Switch>().ok()).expect("its switch");
            let was = switch.is_active();
            let writes = std::rc::Rc::new(std::cell::Cell::new(0));
            switch.connect_active_notify({
                let writes = writes.clone();
                move |_| writes.set(writes.get() + 1)
            });
            crate::gtk_test::without_db(&app, || switch.set_active(!was));
            crate::gtk_test::settle();
            assert_eq!(switch.is_active(), was, "springs back");
            assert_eq!(writes.get(), 2, "flipped and back, no second save tried");
            assert!(crate::db::shows_toast(&crate::db::page_overlay(&row).expect("the page's overlay"), "Couldn't save. Try again in a moment; if it keeps failing, free up storage."));
            let stored = app.with_db(|db| db.list_interval_bells().unwrap()).unwrap().remove(0);
            assert_eq!(stored.enabled, bell.enabled, "unchanged");
        });
    }

    #[test]
    fn an_unreadable_bell_list_keeps_its_rows() {
        // A failed read emptied Manage Bells as if every bell was gone.
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            let bell = app.with_db(|db| db.list_interval_bells().unwrap()).unwrap().remove(0);
            let timer: crate::timer::TimerView = gtk::glib::Object::new();
            let rebuild = push_bells_page(&nav, &app, &timer.build_start_bar(), || {});
            let row = crate::gtk_test::row(&nav, &bell_title(&bell));
            crate::gtk_test::without_db(&app, || rebuild.rebuild());
            assert_eq!(crate::gtk_test::row(&nav, &bell_title(&bell)), row, "the rows stay as shown");
            // A first build that can't read still offers Create.
            nav.pop();
            crate::gtk_test::without_db(&app, || push_bells_page(&nav, &app, &timer.build_start_bar(), || {}));
            let shown = crate::gtk_test::shown_text(&nav.visible_page().unwrap());
            assert!(!shown.contains(&bell_title(&bell)) && crate::gtk_test::widgets_in(&nav.visible_page().unwrap()).iter().filter(|w| w.is::<adw::ActionRow>()).count() == 1, "{shown}");
        });
    }

    #[test]
    fn an_unreadable_sound_library_says_so_once() {
        // #365: a failed read leaves the names empty and says so on the
        // page in view; the same toast replaces itself (AdwToast), so a
        // refresh that fails at every row shows it once.
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, window, _view) = crate::gtk_test::timer_host();
            let failed: Option<Result<meditate_core::bells::ResolvedName, &str>> = Some(Err("locked"));
            assert_eq!(name_text(failed), "", "no name, never \"Missing\"");
            assert!(crate::gtk_test::says(&window, "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."));
            // No library: the row shows no name.
            let bell = app.with_db(|db| db.list_interval_bells().unwrap()).unwrap().remove(0);
            let limits = app.with_db(meditate_core::bells::RingLimits::from_db).unwrap().unwrap();
            let nav = crate::gtk_test::nav_view("Bells");
            let row = build_bell_row(&bell, &app, &nav, Rebuilder::default(), || {}, limits, None);
            assert_eq!(row.subtitle().unwrap_or_default(), "");
            // The list and both pages read names through these (the list
            // and the library can't fail apart in a test).
            let code = crate::test_src::production("src/bells.rs");
            assert!(crate::test_src::fn_body(&code, "fn rebuild_list(").contains("crate::db::read_or_say(\"bells.names\", app.with_db("));
            for f in ["fn sound_name(", "fn pattern_name("] {
                assert!(crate::test_src::fn_body(&code, f).contains("name_text("), "{f}");
            }
        });
    }
}
