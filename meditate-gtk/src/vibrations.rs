//! Vibration-pattern chooser — the NavigationPage pushed when the
//! user taps a vibration-pattern row in a per-bell or per-phase
//! configuration screen, OR when they open "Manage vibration patterns"
//! from Preferences. Lists every row in the `vibration_patterns`
//! library (bundled + custom). Tapping a row body picks that pattern
//! and pops the page; the caller's `on_selected` callback receives
//! the chosen UUID.
//!
//! Mirrors `sounds.rs`'s shape: synthetic "Create custom pattern…"
//! top row that drills into the editor, per-row Edit (a copy for a
//! bundled pattern), per-row Delete (non-bundled only).

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::application::MeditateApplication;
use crate::db::{write_ok, Failed, VibrationPattern};
use crate::i18n::gettext;
use crate::preview_button::{add_preview_button, Preview, RevertWhen};

/// The pattern preview playing, if any; clearing it cancels the buzz.
type PlaySlot = Rc<RefCell<Option<crate::vibration::PatternPlayback>>>;

/// Push the vibration-pattern chooser onto `nav_view` in selection
/// mode. `current_uuid` is the row to mark with a checkmark when the
/// page opens — pass `None` for "nothing selected yet". The
/// `on_selected` callback fires when the user taps a row body and
/// receives the chosen UUID; the page pops automatically afterward.
pub fn push_vibrations_chooser(
    nav_view: &adw::NavigationView,
    app: &MeditateApplication,
    current_uuid: Option<String>,
    on_selected: impl Fn(String) + 'static,
) {
    let group = adw::PreferencesGroup::new();
    let prefs_page = adw::PreferencesPage::new();
    prefs_page.add(&group);

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&prefs_page));

    let header = adw::HeaderBar::builder().show_back_button(true).build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&toast_overlay));

    let page = adw::NavigationPage::builder()
        .tag("vibration-patterns-chooser")
        .title(gettext("Choose Vibration Pattern"))
        .child(&toolbar)
        .build();

    let on_selected = Rc::new(on_selected);
    let nav_view_clone = nav_view.clone();

    // Hold row refs so a rebuild can drain them — Adw.PreferencesGroup
    // wraps its children in an internal GtkBox so iterating the group
    // wouldn't return the rows we added.
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::new(RefCell::new(Vec::new()));

    // Shared preview slot: each Play button replaces this, disarming
    // the previous handle so feedbackd's per-app supersede swaps the
    // pattern in-flight without the cancel-races-the-pattern bug.
    // Clearing the slot fires the empty-array cancel.
    let play_slot = PlaySlot::default();
    // Clearing the slot drops the handle, whose Drop cancels the buzz.
    let slot_for_stop = play_slot.clone();
    let preview = Preview::new(move || *slot_for_stop.borrow_mut() = None);
    // Back, a pick or the editor pushed over it: the pattern stops.
    crate::preview_button::stop_when_hidden(&page, &preview);

    let app_for_rb = app.clone();
    crate::Rebuilder::new(&page, move |rebuilder| {
        rebuild_chooser_rows(
            &group,
            &rows,
            &app_for_rb,
            current_uuid.as_deref(),
            &nav_view_clone,
            on_selected.clone(),
            rebuilder.clone(),
            play_slot.clone(),
            preview.clone(),
        );
    })
    .rebuild();

    nav_view.push(&page);
}

/// Drain every previously-added row, then rebuild from the current
/// `vibration_patterns` library state. The synthetic "Create custom
/// pattern…" row goes back at the top.
fn rebuild_chooser_rows(
    group: &adw::PreferencesGroup,
    rows: &Rc<RefCell<Vec<gtk::Widget>>>,
    app: &MeditateApplication,
    current_uuid: Option<&str>,
    nav_view: &adw::NavigationView,
    on_selected: Rc<dyn Fn(String)>,
    rebuilder: crate::Rebuilder,
    play_slot: PlaySlot,
    preview: Preview,
) {
    // A failed read keeps the rows shown (rare: nothing changes).
    let Some(patterns) = crate::db::read_then_clear("patterns.list", app.with_db(meditate_core::db::list_vibration_patterns_from_db), group, rows) else { return };

    // "Create custom pattern…" — synthetic, always at the top.
    // Pushes the editor in create-new mode; on_saved triggers a
    // chooser rebuild so the new row appears immediately.
    let create_row = build_create_row(app, nav_view, rebuilder.clone());
    group.add(&create_row);
    rows.borrow_mut().push(create_row.upcast());

    let selection = SelectionContext {
        current_uuid: current_uuid.map(std::string::ToString::to_string),
        on_selected,
        nav_view: nav_view.clone(),
        play_slot: play_slot.clone(),
        preview: preview.clone(),
    };

    for pattern in patterns {
        let row = build_pattern_row(&pattern, app, rebuilder.clone(), &selection);
        group.add(&row);
        rows.borrow_mut().push(row.upcast());
    }
}

/// Selection-mode parameters: tap-pick fires `on_selected` then pops
/// the nav view; `current_uuid` decorates the matching row with a
/// checkmark. `play_slot` is shared across every row's Play button
/// so a fresh tap supersedes any previous preview cleanly via
/// disarm-on-replace, matching the bell-fire path. `preview` tracks
/// which row is currently showing the Stop icon so a click on a
/// different row (or on the same row again) can revert it.
struct SelectionContext {
    current_uuid: Option<String>,
    on_selected: Rc<dyn Fn(String)>,
    nav_view: adw::NavigationView,
    play_slot: PlaySlot,
    preview: Preview,
}

fn build_create_row(
    app: &MeditateApplication,
    nav_view: &adw::NavigationView,
    rebuilder: crate::Rebuilder,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(gettext("Create custom pattern…"))
        .activatable(true)
        .build();
    let plus = gtk::Image::from_icon_name("list-add-symbolic");
    plus.add_css_class("dim-label");
    row.add_suffix(&plus);

    let app = app.clone();
    let nav_view = nav_view.clone();
    row.connect_activated(move |_| {
        let rebuilder = rebuilder.clone();
        crate::vibration_editor::push_pattern_editor(
            &nav_view,
            &app,
            None,
            move |_uuid, _changed| {
                rebuilder.rebuild();
            },
        );
    });
    row
}

fn build_pattern_row(
    pattern: &VibrationPattern,
    app: &MeditateApplication,
    rebuilder: crate::Rebuilder,
    selection: &SelectionContext,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title(&pattern.name)
        .subtitle(if pattern.is_bundled {
            gettext("Bundled")
        } else {
            gettext("Custom")
        })
        .activatable(true)
        .build();

    if selection.current_uuid.as_deref() == Some(pattern.uuid.as_str()) {
        let check = gtk::Image::from_icon_name("object-select-symbolic");
        check.add_css_class("selected-check");
        row.add_suffix(&check);
    }

    // Play button comes before edit/delete so it's the
    // leftmost suffix — primary "test this on the motor" affordance.
    let (play_slot, app_for_play, playing) = (selection.play_slot.clone(), app.clone(), pattern.clone());
    add_preview_button(
        &row,
        pattern.uuid.as_str(),
        gettext("Preview pattern"),
        &selection.preview,
        move || {
            if let Some(why) = crate::vibration::PatternPlayback::cant_play(&app_for_play, playing.shape()) {
                return Err(why);
            }
            let handle = crate::vibration::PatternPlayback::play(&app_for_play, playing.shape());
            crate::vibration::replace_playback(&mut play_slot.borrow_mut(), Some(handle));
            Ok(RevertWhen::After(std::time::Duration::from_millis(u64::from(playing.duration_ms))))
        },
    );

    // Edit covers rename + curve + duration + chart kind. A bundled
    // row's Edit opens a copy (the editor decides), as on Android:
    // bundled rows stay permanent, since the seed re-creates them on
    // every open anyway and an accidental tombstone could confuse a
    // peer that hasn't seeded yet.
    add_edit_button(
        &row,
        pattern,
        app,
        &selection.nav_view,
        rebuilder.clone(),
    );
    if !pattern.is_bundled {
        add_delete_button(&row, pattern, app, rebuilder, selection);
    }

    let uuid = pattern.uuid.to_string();
    let on_selected = selection.on_selected.clone();
    let nav_view = selection.nav_view.clone();
    row.connect_activated(move |_| {
        on_selected(uuid.clone());
        nav_view.pop();
    });
    row
}

fn add_edit_button(
    row: &adw::ActionRow,
    pattern: &VibrationPattern,
    app: &MeditateApplication,
    nav_view: &adw::NavigationView,
    rebuilder: crate::Rebuilder,
) {
    let edit_btn = gtk::Button::builder()
        .icon_name("document-edit-symbolic")
        .tooltip_text(gettext("Edit pattern"))
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .build();
    let app = app.clone();
    let nav_view = nav_view.clone();
    let pattern = pattern.clone();
    edit_btn.connect_clicked(move |btn| {
        let Some(toast_overlay) = crate::db::page_overlay(btn) else { return };
        // Snapshot the pre-edit state — passed into the editor as
        // `initial`, recovered here for the Undo toast.
        let before = pattern.clone();
        let app_for_saved = app.clone();
        let toast_for_saved = toast_overlay.clone();
        let rebuilder_for_saved = rebuilder.clone();
        crate::vibration_editor::push_pattern_editor(
            &nav_view,
            &app,
            Some(before.clone()),
            move |_saved_uuid, changed| {
                rebuilder_for_saved.rebuild();
                // A bundled pattern's copy is a new pattern: no Undo.
                if changed && !before.is_bundled {
                    show_undo_edit_toast(
                        &toast_for_saved,
                        &app_for_saved,
                        before.clone(),
                        rebuilder_for_saved.clone(),
                    );
                }
            },
        );
    });
    row.add_suffix(&edit_btn);
}

fn add_delete_button(
    row: &adw::ActionRow,
    pattern: &VibrationPattern,
    app: &MeditateApplication,
    rebuilder: crate::Rebuilder,
    selection: &SelectionContext,
) {
    let delete_btn = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(gettext("Delete pattern"))
        .css_classes(["flat", "circular", "destructive-action"])
        .valign(gtk::Align::Center)
        .build();
    let app = app.clone();
    let uuid = pattern.uuid.to_string();
    let preview = selection.preview.clone();
    delete_btn.connect_clicked(move |btn| {
        let Some(toast_overlay) = crate::db::page_overlay(btn) else { return };
        present_delete_dialog(btn, &app, &uuid, rebuilder.clone(), &toast_overlay, preview.clone());
    });
    row.add_suffix(&delete_btn);
}

/// Show an Undo toast for an edit/rename. Clicking Undo restores
/// the pre-edit name + duration + curve + chart kind by routing
/// through the same update_vibration_pattern call.
fn show_undo_edit_toast(
    overlay: &adw::ToastOverlay,
    app: &MeditateApplication,
    before: VibrationPattern,
    rebuilder: crate::Rebuilder,
) {
    // The name it has now: a rename says the new one.
    let name = app
        .with_db(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, before.uuid.as_str()))
        .and_then(std::result::Result::ok)
        .flatten()
        .map_or_else(|| before.name.clone(), |p| p.name);
    let app = app.clone();
    let overlay_for_failure = overlay.clone();
    let toast = crate::db::undo_toast(gettext("'{name}' updated").replace("{name}", &name), move || {
        let restored = app.with_db(|db| {
            db.update_vibration_pattern(
                before.uuid.as_str(),
                &before.name,
                before.duration_ms,
                &before.intensities,
                before.chart_kind,
            )
        });
        write_ok(&overlay_for_failure, "pattern.edit.undo", restored, Failed::Save);
        rebuilder.rebuild();
    }, || {});
    // No slot: pattern offers queue, so each stays undoable.
    crate::db::post_toast(overlay, None, toast);
}

/// Show an Undo toast for a delete. Clicking Undo re-inserts the
/// pattern with its original UUID — bells / phases that referenced
/// it (and started rendering as the bundled Pulse fallback the
/// moment we deleted) resolve back to it on the next refresh.
fn show_undo_delete_toast(
    overlay: &adw::ToastOverlay,
    app: &MeditateApplication,
    snapshot: VibrationPattern,
    rebuilder: crate::Rebuilder,
) {
    let title = gettext("'{name}' deleted").replace("{name}", &snapshot.name);
    let app = app.clone();
    let overlay_for_failure = overlay.clone();
    let toast = crate::db::undo_toast(title, move || {
        let restored = app.with_db(|db| db.restore_vibration_pattern(&snapshot));
        write_ok(&overlay_for_failure, "pattern.restore", restored, Failed::Save);
        rebuilder.rebuild();
    }, || {});
    // No slot: pattern offers queue, so each stays undoable.
    crate::db::post_toast(overlay, None, toast);
}

fn present_delete_dialog(
    anchor: &gtk::Button,
    app: &MeditateApplication,
    uuid: &str,
    rebuilder: crate::Rebuilder,
    toast_overlay: &adw::ToastOverlay,
    preview: Preview,
) {
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Delete Pattern?"))
        .body(gettext(
            "Bells and Box Breath phases that reference this pattern will lose their vibration.",
        ))
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));
    dialog.add_response("delete", &gettext("Delete"));
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);

    let app = app.clone();
    let uuid = uuid.to_string();
    let toast_overlay = toast_overlay.clone();
    dialog.connect_response(None, move |_, id| {
        if id != "delete" {
            return;
        }
        preview.stop_if(&uuid);
        // Snapshot before deleting so the Undo toast can re-insert
        // with the same UUID.
        let snapshot = app
            .with_db(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, &uuid))
            .and_then(std::result::Result::ok)
            .flatten();
        let deleted = app.with_db(|db| db.delete_vibration_pattern(&uuid));
        if !write_ok(&toast_overlay, "pattern.delete", deleted, Failed::Delete) {
            return;
        }
        rebuilder.rebuild();
        if let Some(snapshot) = snapshot {
            show_undo_delete_toast(&toast_overlay, &app, snapshot, rebuilder.clone());
        }
    });

    dialog.present(Some(anchor));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deleting the pattern that previews in the chooser cancels it and
    /// turns its button back (#530).
    #[test]
    fn deleting_a_previewing_pattern_stops_it() {
        use crate::gtk_test::PLAY;
        crate::gtk_test::run(|| {
            let (app, window, nav) = crate::gtk_test::chooser_host();
            // A phone's motor: the preview plays.
            gtk::subclass::prelude::ObjectSubclassIsExt::imp(&app).has_haptic.set(true).unwrap();
            push_vibrations_chooser(&nav, &app, None, |_| {});
            let playing = crate::gtk_test::delete_while_previewing(&window, &nav, "Mine A");
            assert_eq!(playing.icon_name().as_deref(), Some(PLAY), "stopped with its pattern");
        });
    }

    /// Another pattern's delete leaves the preview going; its own
    /// cancels it while the pattern is still stored.
    #[test]
    fn a_pattern_preview_stops_before_its_delete() {
        use crate::gtk_test::{page_anchor, respond, start_preview, PLAY};
        crate::gtk_test::run(|| {
            let (app, window, nav) = crate::gtk_test::chooser_host();
            let mine = |name| app.with_db(|db| db.insert_vibration_pattern(name, 1000, &[0.5], meditate_core::db::ChartKind::Line, false)).unwrap().unwrap();
            let (uuid, other) = (mine("Mine C"), mine("Mine D"));
            let (app_for_stop, uuid_for_stop) = (app.clone(), uuid.clone());
            let (preview, stops) = crate::gtk_test::recording_preview(move || {
                app_for_stop.with_db(|db| meditate_core::db::find_vibration_pattern_by_uuid_from_db(db, &uuid_for_stop)).unwrap().unwrap().is_some()
            });
            let playing = start_preview(&preview, &uuid);
            for doomed in [&other, &uuid] {
                present_delete_dialog(&page_anchor(&nav), &app, doomed, crate::Rebuilder::default(), &adw::ToastOverlay::new(), preview.clone());
                respond(&window, "delete");
                assert_eq!(*stops.borrow(), if *doomed == uuid { vec![true] } else { vec![] });
            }
            assert_eq!(playing.icon_name().as_deref(), Some(PLAY));
        });
    }

    /// #556: a preview that played nothing showed Stop for the
    /// pattern's length and said nothing.
    #[test]
    fn a_preview_that_plays_nothing_says_so() {
        use crate::gtk_test::PLAY;
        crate::gtk_test::run(|| {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            push_vibrations_chooser(&nav, &app, None, |_| {});
            // No motor on the host.
            let button = crate::gtk_test::row_button(&nav, "Mine A", PLAY);
            button.emit_clicked();
            assert_eq!(button.icon_name().as_deref(), Some(PLAY), "stays on Play");
            assert!(crate::db::shows_toast(&crate::db::page_overlay(&button).expect("the page's overlay"), "This device can't vibrate, so nothing plays"));
            // The editor's Preview, the same way.
            crate::vibration_editor::push_pattern_editor(&nav, &app, None, |_, _| {});
            let page = nav.visible_page().expect("the editor");
            let preview = crate::gtk_test::widgets_in(&page).into_iter()
                .filter_map(|w| w.downcast::<gtk::Button>().ok())
                .find(|b| b.tooltip_text().as_deref() == Some("Preview")).expect("its Preview");
            preview.emit_clicked();
            assert_eq!(preview.icon_name().as_deref(), Some(PLAY), "stays on Play");
            assert!(crate::db::shows_toast(&crate::db::page_overlay(&preview).expect("the editor's overlay"), "This device can't vibrate, so nothing plays"));
        });
    }

    /// Leaving the page frees it and every widget in it (#352).
    #[test]
    fn a_closed_pattern_chooser_is_freed() {
        crate::gtk_test::run(|| {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            crate::gtk_test::assert_freed_when_popped(&nav, || push_vibrations_chooser(&nav, &app, None, |_| {}));
            // Closed while a preview plays (no motor on the host).
            crate::gtk_test::assert_freed_when_popped(&nav, || {
                push_vibrations_chooser(&nav, &app, None, |_| {});
                crate::gtk_test::row_button(&nav, "Mine A", crate::gtk_test::PLAY).emit_clicked();
            });
        });
    }
}
