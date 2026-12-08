//! Label chooser — the NavigationPage pushed when the user taps a
//! label-selection row in the timer setup or on the Done page.
//! Lists every row in the `labels` table with a per-row tap-to-pick
//! body, plus inline rename + delete buttons. A synthetic
//! "Create new label…" entry sits at the top.
//!
//! Modeled after `src/sounds.rs::push_sounds_chooser`. The two are
//! intentionally similar — same row builder shape, same rebuilder
//! pattern, same accent-coloured selection checkmark.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::application::MeditateApplication;
use meditate_core::db::Refresh;
use crate::db::{write_ok, Failed, Label};
use crate::i18n::{gettext, ngettext};
use crate::name_dialog::{name_dialog, taken_in};
use meditate_core::labels::DeleteImpactKey;

/// Pick `label` and close the chooser `row` is on. The view is looked
/// up then: the page holding it would keep a dialog's view (the Log's
/// edit dialog) alive with it.
fn pick(row: &adw::ActionRow, on_selected: &dyn Fn(Label), label: Label) {
    let nav = row.ancestor(adw::NavigationView::static_type()).and_downcast::<adw::NavigationView>();
    on_selected(label);
    if let Some(nav) = nav {
        nav.pop();
    }
}

/// Push the label chooser onto the navigation view. `on_selected`
/// fires when the user taps a row body and receives the chosen
/// `Label`; the page pops automatically right after. Same shape as
/// `push_sounds_chooser`.
pub fn push_labels_chooser(
    nav_view: &adw::NavigationView,
    app: &MeditateApplication,
    current_label_id: Option<i64>,
    on_selected: impl Fn(Label) + 'static,
) {
    let group = adw::PreferencesGroup::new();
    let prefs_page = adw::PreferencesPage::new();
    prefs_page.add(&group);

    let header = adw::HeaderBar::builder().show_back_button(true).build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    // Its own overlay: a failed save must show on this page.
    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&prefs_page));
    toolbar.set_content(Some(&toast_overlay));

    let page = adw::NavigationPage::builder()
        .tag("labels-chooser")
        .title(gettext("Choose Label"))
        .child(&toolbar)
        .build();

    let on_selected = Rc::new(on_selected) as Rc<dyn Fn(Label)>;

    // Track every row we add so a rebuild can drain them by ref —
    // same Adw.PreferencesGroup wrapper-walking caveat as the sound
    // chooser (group.first_child returns the wrapper Box, not the
    // rows, so iterating it spins).
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::new(RefCell::new(Vec::new()));

    let app_for_rb = app.clone();
    crate::Rebuilder::new(&page, move |rebuilder| {
        rebuild_chooser_rows(&group, &rows, &app_for_rb, current_label_id, on_selected.clone(), rebuilder.clone());
    })
    .rebuild();

    nav_view.push(&page);
}

fn rebuild_chooser_rows(
    group: &adw::PreferencesGroup,
    rows: &Rc<RefCell<Vec<gtk::Widget>>>,
    app: &MeditateApplication,
    current_label_id: Option<i64>,
    on_selected: Rc<dyn Fn(Label)>,
    rebuilder: crate::Rebuilder,
) {
    // A failed read keeps the rows shown (rare: nothing changes).
    let Some(labels) = crate::db::read_then_clear("labels.list", app.with_db(meditate_core::db::list_labels_from_db), group, rows) else { return };

    // Synthetic "Create new label…" entry, always at the top.
    let create_row = adw::ActionRow::builder()
        .title(gettext("Create new label…"))
        .activatable(true)
        .build();
    let plus = gtk::Image::from_icon_name("list-add-symbolic");
    plus.add_css_class("dim-label");
    create_row.add_suffix(&plus);
    let app_for_create = app.clone();
    let on_selected_for_create = on_selected.clone();
    create_row.connect_activated(move |row| {
        let (on_selected, row_for_pick) = (on_selected_for_create.clone(), row.clone());
        present_create_label_dialog(
            row,
            &app_for_create,
            // Creation is selection, as an imported sound is picked.
            Box::new(move |label: Label| pick(&row_for_pick, &*on_selected, label)),
        );
    });
    group.add(&create_row);
    rows.borrow_mut().push(create_row.upcast());

    for label in labels {
        let row = build_label_row(&label, app, rebuilder.clone(), current_label_id, &on_selected);
        group.add(&row);
        rows.borrow_mut().push(row.upcast());
    }
}

fn build_label_row(
    label: &Label,
    app: &MeditateApplication,
    rebuilder: crate::Rebuilder,
    current_label_id: Option<i64>,
    on_selected: &Rc<dyn Fn(Label)>,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title(&label.name)
        .activatable(true)
        .build();

    if current_label_id == Some(label.id) {
        let check = gtk::Image::from_icon_name("object-select-symbolic");
        check.add_css_class("selected-check");
        row.add_suffix(&check);
    }

    add_rename_button(&row, label, app, rebuilder.clone());
    add_delete_button(&row, label, app, rebuilder);

    let label_clone = label.clone();
    let on_selected = on_selected.clone();
    row.connect_activated(move |row| pick(row, &*on_selected, label_clone.clone()));
    row
}

fn add_rename_button(
    row: &adw::ActionRow,
    label: &Label,
    app: &MeditateApplication,
    rebuilder: crate::Rebuilder,
) {
    let rename_btn = gtk::Button::builder()
        .icon_name("document-edit-symbolic")
        .tooltip_text(gettext("Rename"))
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .build();
    let app = app.clone();
    let label_id = label.id;
    let name = label.name.clone();
    rename_btn.connect_clicked(move |btn| {
        present_rename_label_dialog(btn, &app, label_id, &name, rebuilder.clone());
    });
    row.add_suffix(&rename_btn);
}

fn add_delete_button(
    row: &adw::ActionRow,
    label: &Label,
    app: &MeditateApplication,
    rebuilder: crate::Rebuilder,
) {
    let delete_btn = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(gettext("Delete label"))
        .css_classes(["flat", "circular", "destructive-action"])
        .valign(gtk::Align::Center)
        .build();
    let app = app.clone();
    let label_id = label.id;
    delete_btn.connect_clicked(move |btn| {
        present_delete_label_dialog(btn.upcast_ref(), &app, label_id, rebuilder.clone());
    });
    row.add_suffix(&delete_btn);
}

fn present_create_label_dialog(
    anchor: &adw::ActionRow,
    app: &MeditateApplication,
    on_created: Box<dyn Fn(Label)>,
) {
    let taken = taken_in(app, |db, name| meditate_core::db::is_label_name_taken_from_db(db, name, 0));
    let app = app.clone();
    name_dialog(anchor, &gettext("Create Label"), "", &gettext("Label name"), &gettext("Create"), taken, move |name| {
        let created = app.with_db(|db| db.insert_label(name))?;
        Some(created.map(&*on_created))
    });
}

fn present_rename_label_dialog(
    anchor: &gtk::Button,
    app: &MeditateApplication,
    label_id: i64,
    current_name: &str,
    rebuilder: crate::Rebuilder,
) {
    let taken = taken_in(app, move |db, name| meditate_core::db::is_label_name_taken_from_db(db, name, label_id));
    let app = app.clone();
    name_dialog(anchor, &gettext("Rename Label"), current_name, "", &gettext("Rename"), taken, move |name| {
        let renamed = app.with_db(|db| db.update_label(label_id, name));
        if matches!(renamed, Some(Ok(()))) {
            // The chooser rebuilds here, Setup's row when the chooser
            // closes; the Log edit dialog re-reads on close.
            rebuilder.rebuild();
        }
        renamed
    });
}

/// The "Delete Label?" dialog's body: who loses the label.
fn delete_body(impact: DeleteImpactKey) -> String {
    let n = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
    match impact {
        DeleteImpactKey::Unused => gettext("This label is not used by any sessions."),
        DeleteImpactKey::InUse { sessions, presets: 0 } => {
            ngettext("{n} session will lose the label.", "{n} sessions will lose the label.", n(sessions)).replace("{n}", &sessions.to_string())
        }
        DeleteImpactKey::InUse { sessions: 0, presets } => {
            ngettext("{n} preset will lose the label.", "{n} presets will lose the label.", n(presets)).replace("{n}", &presets.to_string())
        }
        DeleteImpactKey::InUse { sessions, presets } => {
            ngettext("{n} session and {presets} will lose the label.", "{n} sessions and {presets} will lose the label.", n(sessions))
                .replace("{n}", &sessions.to_string())
                .replace("{presets}", &ngettext("{n} preset", "{n} presets", n(presets)).replace("{n}", &presets.to_string()))
        }
    }
}

fn present_delete_label_dialog(
    anchor: &gtk::Widget,
    app: &MeditateApplication,
    label_id: i64,
    rebuilder: crate::Rebuilder,
) {
    let impact = match app.with_db(|db| meditate_core::labels::delete_impact(db, label_id)) {
        Some(Ok(impact)) => impact,
        // Never a dialog saying 0 for counts it couldn't read.
        failed => {
            meditate_core::log("label.delete", &format!("counts unreadable: {:?}", failed.map(|r| r.err())));
            crate::db::show_failure(anchor, crate::db::read_failed_text());
            return;
        }
    };
    let body = delete_body(impact);

    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Delete Label?"))
        .body(body)
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));
    dialog.add_response("delete", &gettext("Delete"));
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);

    let app = app.clone();
    let anchor_for_failure = anchor.clone();
    dialog.connect_response(None, move |_, id| {
        if id != "delete" { return; }
        let deleted = app.with_db(|db| db.delete_label(label_id));
        if !write_ok(&anchor_for_failure, "label.delete", deleted, Failed::Delete) {
            return;
        }
        rebuilder.rebuild();
    });

    dialog.present(Some(anchor));
}

/// After a sync: two devices named a label alike before they synced.
/// Ask, like the phone does, whether to merge the duplicate into the
/// other (its sessions move over) or keep both. Closing the dialog decides nothing: it asks again
/// after the next sync.
pub(crate) fn ask_about_label_conflict(app: &MeditateApplication, win: &crate::window::MeditateWindow) {
    if win.visible_dialog().is_some() {
        return;
    }
    let Some(Ok(conflicts)) = app.with_db(|db| db.list_label_conflicts()) else { return; };
    let Some(conflict) = conflicts.into_iter().next() else { return; };
    let n = u32::try_from(conflict.duplicate_session_count).unwrap_or(u32::MAX);
    let body = format!(
        "{}\n\n{}",
        gettext("Two labels are named '{label}'. One was created independently on another device.")
            .replace("{label}", &conflict.base_name),
        ngettext(
            "Merging moves {n} session and deletes the duplicate.",
            "Merging moves {n} sessions and deletes the duplicate.",
            n,
        )
        .replace("{n}", &n.to_string()),
    );
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Duplicate Label"))
        .body(body)
        .close_response("later")
        .default_response("merge")
        .build();
    dialog.add_response("keep", &gettext("Keep Both"));
    dialog.add_response("merge", &gettext("Merge"));
    dialog.set_response_appearance("merge", adw::ResponseAppearance::Suggested);
    let decided = Rc::new(std::cell::Cell::new(false));
    let app_for_response = app.clone();
    let win_for_response = win.clone();
    let decided_for_response = decided.clone();
    dialog.connect_response(None, move |_, response| {
        let app = &app_for_response;
        let saved = match response {
            "merge" => app.with_db(|db| db.merge_labels(conflict.duplicate_id, conflict.base_id).map(drop)),
            "keep" => app.with_db(|db| db.dismiss_label_conflict(&conflict.duplicate_uuid)),
            _ => return,
        };
        // A failure is no decision: asked again at the next check, not at once (#426).
        if !crate::db::write_ok(&win_for_response, "label.conflict", saved, crate::db::Failed::Save) {
            return;
        }
        if response == "merge" {
            // Also the Setup label row, shown now or when it shows.
            app.data_changed(Refresh::ALL);
        }
        decided_for_response.set(true);
    });
    // Several can queue up: the next one once this dialog is gone.
    let app = app.clone();
    let win_for_next = win.clone();
    dialog.connect_closed(move |_| {
        if decided.get() {
            ask_about_label_conflict(&app, &win_for_next);
        }
    });
    dialog.present(Some(win));
}

#[cfg(test)]
mod tests {
    /// Leaving the page frees it and every widget in it (#352).
    /// The chooser holds nothing of the view it is open in, so a view
    /// that goes away with it (a dialog closed over the chooser) is
    /// freed with it. The Log dialog's own Label row is #554.
    #[test]
    fn a_label_chooser_goes_with_its_view() {
        use gtk::prelude::*;
        crate::gtk_test::run(|| {
            let (app, _window, _nav) = crate::gtk_test::chooser_host();
            let nav = crate::gtk_test::nav_view("Edit");
            super::push_labels_chooser(&nav, &app, None, |_| {});
            let (page, nav_weak) = (nav.visible_page().unwrap().downgrade(), nav.downgrade());
            drop(nav);
            crate::gtk_test::settle();
            assert!(page.upgrade().is_none() && nav_weak.upgrade().is_none());
        });
    }

    /// A tapped label is picked and the chooser closes, in the view
    /// it was opened in (the Log's dialog has its own).
    #[test]
    fn picking_a_label_closes_its_chooser() {
        use adw::prelude::*;
        crate::gtk_test::run(|| {
            let (app, _window, outer) = crate::gtk_test::chooser_host();
            app.with_db(|db| db.insert_label("Dawn")).unwrap().unwrap();
            let nav = crate::gtk_test::nav_view("Edit");
            outer.visible_page().unwrap().set_child(Some(&nav));
            let picked = std::rc::Rc::new(std::cell::RefCell::new(None));
            let seen = picked.clone();
            super::push_labels_chooser(&nav, &app, None, move |label| *seen.borrow_mut() = Some(label.name));
            crate::gtk_test::row(&nav, "Dawn").emit_activate();
            assert_eq!(picked.borrow().as_deref(), Some("Dawn"));
            assert_eq!(nav.visible_page().unwrap().title(), "Edit");
            assert_eq!(outer.navigation_stack().n_items(), 1, "the outer view keeps its page");
        });
    }

    #[test]
    fn a_closed_label_chooser_is_freed() {
        crate::gtk_test::run(|| {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            crate::gtk_test::assert_freed_when_popped(&nav, || super::push_labels_chooser(&nav, &app, None, |_| {}));
        });
    }

    /// A label deleted (or renamed) in the chooser kept its name on
    /// Setup and in the Log edit; the rows re-read it when they show again.
    #[test]
    fn label_rows_reread_their_label_when_shown_again() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            use meditate_core::db::SessionMode;
            let (app, window) = crate::gtk_test::log_host();
            let log = window.log_view();
            let dawn = app.with_db(|db| {
                let dawn = db.insert_label("Dawn").unwrap();
                meditate_core::labels::set_active_for_mode(db, SessionMode::Timer, true).unwrap();
                meditate_core::labels::persist_uuid_for_mode(db, SessionMode::Timer, dawn.uuid.as_str()).unwrap();
                dawn
            }).unwrap();
            let id = crate::gtk_test::add_session(&app, "2025-06-01T08:00:00", 600, None, Some(dawn.id));
            log.refresh();
            log.imp().show_edit_dialog(id);
            let dialog = window.visible_dialog().expect("the editor");
            let edit_row = crate::gtk_test::row_in(&dialog, "Selected").downcast::<adw::ActionRow>().unwrap();
            let setup_row = window.timer_view().imp().setup_label_chooser_row.get();
            app.with_db(|db| db.update_label(dawn.id, "Daybreak")).unwrap().unwrap();
            // Shown again: GTK maps only a realized widget.
            WidgetExt::realize(&window);
            let shown_again = |name: &str| for row in [&edit_row, &setup_row] {
                row.realize();
                row.emit_by_name::<()>("map", &[]);
                assert_eq!(row.subtitle().as_deref(), Some(name));
            };
            shown_again("Daybreak");
            app.with_db(|db| db.delete_label(dawn.id)).unwrap().unwrap();
            shown_again("(none, pick one)");
            dialog.close();
            window.destroy();
        });
    }

    /// "Dawn" twice, as two devices that each made it leave it after a
    /// sync; the base's id and the duplicate's.
    fn label_conflict(app: &crate::application::MeditateApplication) -> (i64, i64) {
        app.with_db(|db| {
            let base = db.insert_label_with_uuid("00000000-1111-4222-8333-444455556666", "Dawn").unwrap();
            let peer = "aabbccdd-1111-4222-8333-444455556666";
            db.replay_events(&[meditate_core::db::Event {
                event_uuid: "e0000000-1111-4222-8333-444455556666".into(),
                lamport_ts: 900,
                device_id: "peer".into(),
                kind: "label_insert".into(),
                target_id: peer.into(),
                payload: format!(r#"{{"uuid":"{peer}","name":"Dawn"}}"#),
            }]).unwrap();
            let duplicate = meditate_core::db::list_labels_from_db(db).unwrap().into_iter().find(|l| l.uuid.as_str() == peer).unwrap();
            (base, duplicate.id)
        }).unwrap()
    }

    /// The question about a duplicate label in view.
    fn label_question(window: &crate::window::MeditateWindow) -> adw::AlertDialog {
        use adw::prelude::*;
        window.visible_dialog().and_downcast::<adw::AlertDialog>().expect("the question")
    }

    /// Two devices that named a label alike before syncing kept two
    /// labels the laptop couldn't merge; the phone asks.
    #[test]
    fn a_sync_asks_about_a_duplicate_label_like_the_phone() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (app, window) = crate::gtk_test::log_host();
            let (base, duplicate) = label_conflict(&app);
            let id = crate::gtk_test::add_session(&app, "2025-06-01T08:00:00", 600, None, Some(duplicate));

            // Another dialog open: nothing on top of it.
            let other = adw::AlertDialog::new(Some("Other"), None);
            other.present(Some(&window));
            super::ask_about_label_conflict(&app, &window);
            assert_eq!(label_question(&window), other);
            other.close();
            crate::gtk_test::settle();

            super::ask_about_label_conflict(&app, &window);
            let question = label_question(&window);
            assert_eq!(question.heading().as_deref(), Some("Duplicate Label"));
            assert_eq!(["merge", "keep"].map(|r| question.response_label(r).to_string()), ["Merge", "Keep Both"]);
            let body = question.body();
            assert!(body.contains("Two labels are named 'Dawn'. One was created independently on another device.") && body.contains("Merging moves 1 session"), "{body}");
            // Later decides nothing.
            question.close();
            crate::gtk_test::settle();
            assert!(window.visible_dialog().is_none());
            assert_eq!(app.with_db(|db| db.list_label_conflicts().unwrap().len()).unwrap(), 1);

            let log = window.log_view();
            log.refresh();
            let cards = || crate::gtk_test::widgets_in(&*log.imp().feed_box).into_iter().filter(|w| w.has_css_class("log-card")).collect::<Vec<_>>();
            let painted = cards();
            assert_eq!(painted.len(), 1);
            super::ask_about_label_conflict(&app, &window);
            crate::gtk_test::answer(&label_question(&window), "merge");
            let labels = app.with_db(|db| meditate_core::db::list_labels_from_db(db).unwrap()).unwrap();
            assert_eq!(labels.iter().filter(|l| l.name == "Dawn").count(), 1, "merged");
            assert_eq!(crate::gtk_test::stored(&app, id).label_id, Some(base), "its sessions moved");
            // The page in view re-reads (`data_changed`).
            assert!(painted.iter().all(|c| !cards().contains(c)), "the Log in view read again");
            // The call after a sync needs a real sync.
            assert!(crate::test_src::production("src/application.rs").contains("crate::labels::ask_about_label_conflict(app, &win);"));
            window.destroy();
        });
    }

    /// #426 on the laptop: a "Keep Both" that failed only logged, and
    /// the same dialog came straight back.
    #[test]
    fn a_failed_keep_both_says_so() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            let (app, window) = crate::gtk_test::log_host();
            label_conflict(&app);
            super::ask_about_label_conflict(&app, &window);
            let question = label_question(&window);
            crate::gtk_test::without_db(&app, || crate::gtk_test::answer(&question, "keep"));
            assert!(window.visible_dialog().is_none(), "a failure is no decision: not asked again at once");
            assert!(crate::db::shows_toast(&window.overlay_in_view(), "Couldn't save. Try again in a moment; if it keeps failing, free up storage."), "said");
            assert_eq!(app.with_db(|db| db.list_label_conflicts().unwrap().len()).unwrap(), 1);
            window.destroy();
        });
    }

    #[test]
    fn the_delete_body_names_presets_only_when_there_are_some() {
        use meditate_core::labels::DeleteImpactKey::*;
        assert_eq!(super::delete_body(InUse { sessions: 12, presets: 3 }), "12 sessions and 3 presets will lose the label.");
        assert_eq!(super::delete_body(InUse { sessions: 1, presets: 1 }), "1 session and 1 preset will lose the label.");
        assert_eq!(super::delete_body(InUse { sessions: 12, presets: 0 }), "12 sessions will lose the label.");
        assert_eq!(super::delete_body(InUse { sessions: 0, presets: 3 }), "3 presets will lose the label.");
        assert_eq!(super::delete_body(Unused), "This label is not used by any sessions.");
    }

    /// The counts used to read as 0 when they couldn't be read.
    #[test]
    fn an_unreadable_delete_count_opens_no_dialog() {
        use adw::prelude::*;
        use gtk::subclass::prelude::ObjectSubclassIsExt;
        crate::gtk_test::run(|| {
            let (app, window, nav) = crate::gtk_test::chooser_host();
            let dawn = app.with_db(|db| db.insert_label("Dawn")).unwrap().unwrap();
            super::push_labels_chooser(&nav, &app, None, |_| {});
            let row = crate::gtk_test::row(&nav, "Dawn");
            *app.imp().db.lock().unwrap() = None;
            super::present_delete_label_dialog(row.upcast_ref(), &app, dawn.id, crate::Rebuilder::default());
            crate::gtk_test::settle();
            assert!(window.visible_dialog().is_none(), "no dialog with made-up counts");
            assert!(crate::db::shows_toast(&crate::db::page_overlay(&row).unwrap(), "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."), "said");
        });
    }

    /// Undo after a delete put the item at the end of its list.
    #[test]
    fn undo_puts_a_deleted_item_back_in_its_place() {
        crate::gtk_test::run(|| {
            use adw::prelude::*;
            use crate::gtk_test::{button_in, respond, row_button, settle, widgets_in, DELETE};
            use meditate_core::db::{ChartKind, SessionMode};
            let (app, window, nav) = crate::gtk_test::chooser_host();
            app.with_db(|db| {
                db.insert_vibration_pattern("Mine C", 1000, &[0.5], ChartKind::Line, false).unwrap();
                db.insert_guided_file_with_uuid("guided-c", "Calm", "/nonexistent/c.ogg", 600, true).unwrap();
                for name in ["Preset A", "Preset B", "Preset C"] {
                    db.insert_preset(name, SessionMode::Timer, &meditate_core::preset_config::PresetConfig::default().to_json()).unwrap();
                }
            }).unwrap();
            let titles = || -> Vec<String> {
                widgets_in(&nav.visible_page().unwrap()).into_iter()
                    .filter_map(|w| w.downcast::<adw::ActionRow>().ok()).map(|r| r.title().to_string()).collect()
            };
            let lists: [(&str, &dyn Fn()); 3] = [
                ("Preset B", &|| crate::presets::push_presets_chooser(&nav, &app, SessionMode::Timer, crate::presets::ChooserMode::Manage)),
                ("Breath", &|| crate::guided::push_guided_files_chooser(&nav, &app, || {})),
                ("Mine B", &|| crate::vibrations::push_vibrations_chooser(&nav, &app, None, |_| {})),
            ];
            for (name, push) in lists {
                push();
                let before = titles();
                let at = before.iter().position(|t| t == name).unwrap_or_else(|| panic!("{name} not in {before:?}"));
                assert!(at > 0 && at + 1 < before.len(), "{name} has rows on both sides: {before:?}");
                row_button(&nav, name, DELETE).emit_clicked();
                respond(&window, "delete");
                assert!(!titles().contains(&name.to_string()), "{name} deleted");
                button_in(&nav.visible_page().unwrap(), "Undo").emit_clicked();
                settle();
                assert_eq!(titles(), before, "{name} back in its place");
                nav.pop();
                settle();
            }
        });
    }
}
