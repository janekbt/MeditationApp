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
    for row in rows.borrow_mut().drain(..) {
        group.remove(&row);
    }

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

    let labels = app
        .with_db(meditate_core::db::list_labels_from_db)
        .and_then(std::result::Result::ok)
        .unwrap_or_default();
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
            crate::db::show_toast(anchor, gettext("Database unavailable"));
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

    fn read(path: &str) -> String {
        std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
    }

    fn body<'a>(src: &'a str, head: &str) -> &'a str {
        let start = src.find(head).unwrap();
        &src[start..start + src[start..].find("\n}\n").unwrap()]
    }

    /// A label deleted in the chooser kept its name on Setup and in
    /// the Log edit; the rows re-read it when they show again.
    #[test]
    fn label_rows_reread_their_label_when_shown_again() {
        let timer = read("src/timer/imp.rs");
        assert!(timer.contains("self.setup_label_chooser_row.connect_map("));
        assert!(read("src/log/imp.rs").contains("label_chooser_row.connect_map("));
    }

    /// Two devices that named a label alike before syncing kept two
    /// labels the laptop couldn't merge; the phone asks.
    #[test]
    fn a_sync_asks_about_a_duplicate_label_like_the_phone() {
        assert!(read("src/application.rs").contains("crate::labels::ask_about_label_conflict(app, &win);"));
        let src = read("src/labels.rs");
        let ask = body(&src, "pub(crate) fn ask_about_label_conflict(");
        assert!(ask.contains("visible_dialog().is_some()"));
        assert!(ask.contains("db.merge_labels(conflict.duplicate_id, conflict.base_id)"));
        assert!(ask.contains("db.dismiss_label_conflict(&conflict.duplicate_uuid)"));
        assert!(ask.contains("gettext(\"Two labels are named '{label}'. One was created independently on another device.\")"), "both labels carry one name");
        assert!(ask.contains("app.data_changed(Refresh::ALL)"), "the merged label leaves Setup, the Log and Stats");
        assert!(ask.contains(".close_response(\"later\")"));
    }

    /// #426 on the laptop: a "Keep Both" that failed only logged, and
    /// the same dialog came straight back.
    #[test]
    fn a_failed_keep_both_says_so() {
        let src = read("src/labels.rs");
        let ask = body(&src, "pub(crate) fn ask_about_label_conflict(");
        let keep = ask.find("db.dismiss_label_conflict(&conflict.duplicate_uuid)").unwrap();
        let after = &ask[keep..];
        let said = after.find("if !crate::db::write_ok(&win_for_response, \"label.conflict\", saved, crate::db::Failed::Save) {").expect("says so");
        let decided = after.find("decided_for_response.set(true);").unwrap();
        assert!(said < decided && after[said..decided].contains("return;"), "a failure is no decision: the dialog doesn't come back at once");
        assert!(!ask.contains("dismiss failed"), "not only logged");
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
            assert!(crate::db::shows_toast(&crate::db::page_overlay(&row).unwrap(), "Database unavailable"), "said");
        });
    }

    /// Undo after a delete put the item at the end of its list.
    #[test]
    fn undo_puts_a_deleted_item_back_in_its_place() {
        assert!(read("src/presets.rs").contains("db.restore_preset(&preset_undo)"));
        assert!(read("src/guided.rs").contains("meditate_core::guided::undo_delete(db, &file)"));
        assert!(read("src/vibrations.rs").contains("db.restore_vibration_pattern(&snapshot)"));
    }
}
