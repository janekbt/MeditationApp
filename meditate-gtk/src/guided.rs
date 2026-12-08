//! Guided-meditation file library + playback.
//!
//! Owns the three flows the Setup view's Guided mode needs:
//!
//! 1. **Open File** — `pick_file_for_open()` shows a `gtk::FileDialog`
//!    and hands a transient `OpenFile` (path + duration +
//!    display name). The Setup view's Selected row reflects this until
//!    the user starts the session, picks a starred file from the list,
//!    or imports it via Import File.
//!
//! 2. **Import File** — `import_picked_file()` takes a transient pick,
//!    asks the user for a display name (with live-validated collision
//!    check against existing rows), transcodes the source file to OGG
//!    under `$XDG_DATA_HOME/meditate/guided/<uuid>.ogg`, and inserts
//!    a `guided_files` row. Auto-stars the new row (matches the
//!    Save Preset auto-star pattern).
//!
//! 3. **Manage Files** — `push_guided_files_chooser()` pushes a
//!    NavigationPage parallel to the label / bell-sound choosers. Per
//!    row: rename, delete, star toggle, tap-to-pick (returns through
//!    the on_picked callback for "play this starred file" UX). A
//!    synthetic "Create new guided file…" entry sits at the top to
//!    re-trigger the file picker → import pipeline.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use adw::prelude::*;

use crate::application::MeditateApplication;
use crate::db::{write_ok, Failed, GuidedFile};
use crate::i18n::gettext;
use crate::name_dialog::{name_dialog, taken_in, NameRow};
use crate::preview_button::{add_preview_button, Preview, RevertWhen};
use meditate_core::sound::AudioFileError;

pub use meditate_core::guided::GuidedPick;

/// The file to play: a Local Folder file under its folder, any other
/// pick at its path.
pub fn source_path(pick: &GuidedPick) -> PathBuf {
    pick.local.as_ref().map_or_else(|| PathBuf::from(&pick.path), |local| Path::new(&local.root).join(&pick.path))
}

/// A Local Folder pick whose file isn't where the last scan saw it.
/// Nothing else is looked for: Refresh brings the lists in line.
pub fn local_file_gone(pick: &GuidedPick) -> bool {
    pick.local.is_some() && !source_path(pick).exists()
}

// ── 1. Open File picker ──────────────────────────────────────────────

/// An Open File pick as it goes: shown at once, then with its length,
/// or refused (its error already toasted).
pub enum OpenFile {
    Reading { name: String, path: String },
    Read(GuidedPick),
    Failed { path: String },
}

/// Show a `gtk::FileDialog` for an audio file and hand the pick to
/// `on_picked`: at once while its length is read off the main thread,
/// then read, or refused with a toast on the anchor's page. A cancelled
/// dialog hands nothing.
pub fn pick_file_for_open(
    anchor: &gtk::Widget,
    on_picked: impl Fn(OpenFile) + 'static,
) {
    let parent_window = anchor.root().and_downcast::<gtk::Window>();
    let dialog = gtk::FileDialog::builder()
        .title(gettext("Choose Guided Meditation"))
        .modal(true)
        .build();

    // Filter to common audio formats. gstreamer can decode all of
    // these via decodebin; the import pipeline transcodes anything
    // not already OGG into OGG/Vorbis on the way in.
    let filter = crate::sounds::audio_file_filter();
    let filters = gtk::gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    dialog.set_filters(Some(&filters));
    dialog.set_default_filter(Some(&filter));

    let anchor_for_toast = anchor.clone();
    let on_picked = Rc::new(on_picked);
    dialog.open(parent_window.as_ref(), gtk::gio::Cancellable::NONE, move |result| {
        let file = match result {
            Ok(f) => f,
            Err(e) => {
                // User-cancellation arrives as a Cancelled error
                // variant — we swallow it silently. Other errors
                // (permission denied, etc.) get a toast.
                if !e.matches(gtk::DialogError::Dismissed) {
                    meditate_core::log("file_picker", &format!("failed: {e}"));
                    crate::db::show_failure(&anchor_for_toast, gettext("Couldn't open the file picker. Restart Meditate and try again."));
                }
                return;
            }
        };
        let Some(path) = file.path() else {
            crate::db::show_failure(&anchor_for_toast, gettext("This file can't be opened from there. Copy it to this computer first."));
            return;
        };
        let display_name = meditate_core::sound::display_name_from_path(&path);
        let shown = path.to_string_lossy().into_owned();
        on_picked(OpenFile::Reading { name: display_name.clone(), path: shown.clone() });
        let (on_picked, anchor) = (on_picked.clone(), anchor_for_toast.clone());
        probe_off_thread(path, move |probed| match probed {
            Ok(secs) => on_picked(OpenFile::Read(GuidedPick::from_open_file(display_name, shown, secs))),
            Err(e) => {
                crate::db::show_failure(&anchor, crate::sound::audio_error_text(&e));
                on_picked(OpenFile::Failed { path: shown });
            }
        });
    });
}

/// Read `path`'s length on a worker thread (a slow file can take
/// seconds) and hand it to `done` on the main loop.
fn probe_off_thread(path: PathBuf, done: impl FnOnce(Result<u32, AudioFileError>) + 'static) {
    glib::MainContext::default().spawn_local(async move {
        let probed = gtk::gio::spawn_blocking(move || probe_duration_secs(&path)).await;
        done(probed.unwrap_or_else(|_| Err(AudioFileError::Other("probe worker died".into()))));
    });
}

// ── 2. Import File flow ──────────────────────────────────────────────

/// Show a name-dialog for `pick`, lock-and-spinner the Import button
/// while a worker thread transcodes (or copies, for OGG inputs) the
/// source file, then insert a `guided_files` row and call `on_done`.
/// `progress_btn` is the host-page button whose label gets swapped
/// for a "Converting…" spinner during the worker — typically the
/// Setup view's Import File button. Errors surface as a toast on the anchor's page
/// and leave the library unchanged.
pub fn import_picked_file(
    anchor: &gtk::Widget,
    app: &MeditateApplication,
    pick: GuidedPick,
    on_done: impl Fn(GuidedFile) + 'static,
) {
    let import_btn = gtk::Button::builder()
        .label(gettext("Import"))
        .css_classes(["suggested-action"])
        .hexpand(true)
        .build();
    // The shared name row: its hint says why Import is off.
    let btn_for_row = import_btn.downgrade();
    let row = NameRow::new(
        &pick.name,
        taken_in(app, |db, name| meditate_core::db::is_guided_file_name_taken_from_db(db, name, "")),
        move |savable| {
            if let Some(btn) = btn_for_row.upgrade() {
                btn.set_sensitive(savable);
            }
        },
    );
    row.entry.set_placeholder_text(Some(&gettext("Track name")));

    let extra_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .build();
    extra_box.append(&row.widget);
    extra_box.append(&import_btn);

    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Import Guided File"))
        .body(gettext("Importing: {name}").replace(
            "{name}",
            &format!("{} ({})", pick.name, format_duration_brief(pick.duration_secs)),
        ))
        .extra_child(&extra_box)
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));

    row.enter_taps(&import_btn);

    let converted: crate::name_dialog::PendingImport<String> = crate::name_dialog::pending_import(&dialog);

    // The Import click drives the spawn_blocking worker. Cancel
    // remains enabled during the transcode — the user can abort a
    // long import (a 60-min stereo guide can take ~10 s on the
    // Librem) by tapping it. The Cancel response flips a shared
    // AtomicBool the worker checks every ~250 ms in its bus loop.
    let cancel_flag: Arc<AtomicBool> = Arc::new(AtomicBool::new(false));
    let cancel_flag_for_dialog = cancel_flag.clone();
    dialog.connect_response(Some("cancel"), move |_, _| cancel_flag_for_dialog.store(true, Ordering::Relaxed));

    // Store the converted file under the typed name: the dialog closes
    // with it, or stays with the name and says why (#428).
    // The Import button comes in: it holds this.
    let store = {
        let app = app.clone();
        let dialog = dialog.downgrade();
        let row = row.clone();
        let converted = converted.clone();
        let on_done = Rc::new(on_done);
        let secs = pick.duration_secs;
        Rc::new(move |import_btn: &gtk::Button, uuid: String, path: PathBuf| {
            let stored = app.with_db(|db| db.import_guided_file(&uuid, &row.name(), &path.to_string_lossy(), secs));
            match stored {
                Some(Ok(_)) => {}
                failed => {
                    row.import_failed(import_btn, "guided.import", failed.map(|r| r.map(drop)));
                    *converted.borrow_mut() = Some((uuid, path));
                    return;
                }
            }
            if let Some(dialog) = dialog.upgrade() {
                dialog.force_close();
            }
            // The row is stored; only selecting it needs the read.
            if let Some(Ok(Some(file))) = app.with_db(|db| meditate_core::db::find_guided_file_by_uuid_from_db(db, &uuid)) {
                on_done(file);
            }
        })
    };

    let pick_for_click = pick.clone();
    let row_for_click = row.clone();
    let dialog_for_click = dialog.downgrade();
    let anchor_for_click = anchor.clone();
    let cancel_flag_for_click = cancel_flag.clone();
    import_btn.connect_clicked(move |btn| {
        let Some(dialog) = dialog_for_click.upgrade() else { return };
        // Converted already, its store failed: store it again.
        let pending = converted.borrow_mut().take();
        if let Some((uuid, path)) = pending {
            store(btn, uuid, path);
            return;
        }
        // Freeze the form fields but leave Cancel responsive so the
        // user can abort. The dialog stays open until the worker
        // either completes (success / error) or honours cancel.
        row_for_click.entry.set_sensitive(false);
        btn.set_sensitive(false);

        crate::sounds::show_converting(btn);

        let parent = anchor_for_click.clone();
        let pick = pick_for_click.clone();
        let cancel_flag = cancel_flag_for_click.clone();
        let (store, btn) = (store.clone(), btn.clone());
        glib::MainContext::default().spawn_local(async move {
            let source = source_path(&pick);
            let cancel_for_worker = cancel_flag.clone();
            let import_result = gtk::gio::spawn_blocking(move || {
                do_import_io(&source, &crate::sync_runner::local_guided_dir(), &cancel_for_worker)
            })
            .await;

            // Cancellation path: the worker has already cleaned up
            // its partial file; we just dismiss the dialog without
            // inserting a row or firing on_done.
            if cancel_flag.load(Ordering::Relaxed) {
                dialog.force_close();
                return;
            }

            match import_result.unwrap_or_else(|_| Err(AudioFileError::Other("import worker died".into()))) {
                Ok((new_uuid, dest_path)) => return store(&btn, new_uuid, dest_path),
                Err(e) => crate::db::show_failure(&parent, crate::sound::audio_error_text(&e)),
            }
            // A failed conversion used up its pick: a retry starts anew.
            dialog.force_close();
        });
    });

    dialog.present(Some(anchor));
    row.entry.grab_focus();
    row.entry.select_region(0, -1);
}

/// Worker-thread half of the import: copies an OGG, or converts
/// anything else with `sounds::transcode_to_ogg`, into
/// `<dest_dir>/<uuid>.ogg` and returns the generated UUID +
/// destination path. A result too large to sync is removed and
/// refused. `cancel` is checked around the file copy and inside
/// the transcode pipeline's bus loop; a triggered cancel cleans up
/// the partial dest file before returning so the caller can ignore
/// the result without leaking on-disk state.
fn do_import_io(
    source: &Path,
    dest_dir: &Path,
    cancel: &AtomicBool,
) -> std::result::Result<(String, PathBuf), AudioFileError> {
    let source_ext = source
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();

    let new_uuid = crate::db::mint_uuid();
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let dest_path = meditate_core::audio_files::guided_file_path(dest_dir, &new_uuid);

    if meditate_core::sound::is_guided_passthrough_ext(&source_ext) {
        // OGG passthrough: a plain copy. Don't use std::fs::copy —
        // it follows symlinks at the destination, which would let a
        // pre-planted link at dest_path silently overwrite an
        // arbitrary file. The core helper uses O_CREAT|O_EXCL plus
        // O_NOFOLLOW to refuse a pre-existing or symlinked
        // destination. Cancel-flag is still checked before and
        // after; the copy itself is a single fast syscall sequence.
        if cancel.load(Ordering::Relaxed) {
            return Err(AudioFileError::Cancelled);
        }
        meditate_core::sound::safe_copy_no_follow(source, &dest_path)
            .map_err(|e| e.to_string())?;
    } else if let Err(e) = crate::sounds::transcode_to_ogg(source, &dest_path, Some(cancel)) {
        let _ = std::fs::remove_file(&dest_path);
        return Err(e);
    }
    if cancel.load(Ordering::Relaxed) {
        let _ = std::fs::remove_file(&dest_path);
        return Err(AudioFileError::Cancelled);
    }
    meditate_core::sound::keep_if_syncable(&dest_path)?;
    Ok((new_uuid, dest_path))
}

/// Why an imported file was refused: even compressed it's bigger than
/// sync carries.
pub(crate) fn too_large_to_sync() -> String {
    gettext("Over 100 MB, too large to sync. Pick a smaller file.")
}

// ── 3. Manage Files chooser ──────────────────────────────────────────

/// What a write on Manage Imports runs: the page's rebuild (nothing
/// once it closed) and the host's refresh (Setup's starred list).
type Changed = Rc<dyn Fn()>;

/// Push the Manage Files page onto `nav_view`. `on_changed` fires
/// after every DB write (rename / delete / star toggle / import) so
/// the host (timer Setup view) can refresh its starred-list in place.
pub fn push_guided_files_chooser(
    nav_view: &adw::NavigationView,
    app: &MeditateApplication,
    on_changed: impl Fn() + 'static,
) {
    let group = adw::PreferencesGroup::new();
    let rows: Rc<RefCell<Vec<adw::ActionRow>>> = Rc::new(RefCell::new(Vec::new()));

    let prefs_page = adw::PreferencesPage::new();
    prefs_page.add(&group);

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&prefs_page));

    let header = adw::HeaderBar::builder().show_back_button(true).build();
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&toast_overlay));

    let page = adw::NavigationPage::builder()
        .tag("guided-files")
        .title(gettext("Manage Imports"))
        .child(&toolbar)
        .build();

    // Back stops it, so a guided meditation doesn't play on into Setup.
    let preview = Preview::new(crate::sound::stop_preview);
    crate::preview_button::stop_when_hidden(&page, &preview);

    let app_for_rb = app.clone();
    let nav_view_for_rb = nav_view.clone();
    let on_changed = Rc::new(on_changed);
    crate::Rebuilder::new(&page, move |rebuilder| {
        let (rebuilder, on_changed) = (rebuilder.clone(), on_changed.clone());
        let changed: Changed = Rc::new(move || {
            rebuilder.rebuild();
            on_changed();
        });
        rebuild_chooser_rows(&group, &rows, &app_for_rb, &nav_view_for_rb, changed, preview.clone());
    })
    .rebuild();

    nav_view.push(&page);
}

fn rebuild_chooser_rows(
    group: &adw::PreferencesGroup,
    rows: &Rc<RefCell<Vec<adw::ActionRow>>>,
    app: &MeditateApplication,
    nav_view: &adw::NavigationView,
    changed: Changed,
    preview: Preview,
) {
    // A failed read keeps the rows shown (rare: nothing changes).
    let Some(files) = crate::db::read_then_clear("guided.list", app.with_db(meditate_core::db::list_guided_files_from_db), group, rows) else { return };

    // Synthetic create row — re-enters the file picker → import
    // pipeline. Mirrors how labels / interval bells handle creation.
    let create_row = build_create_row(app, nav_view, changed.clone());
    group.add(&create_row);
    rows.borrow_mut().push(create_row);


    if files.is_empty() {
        let row = empty_state_row();
        group.add(&row);
        rows.borrow_mut().push(row);
        return;
    }

    let move_to: crate::presets::MoveTo = {
        // Weak: the rows hold this.
        let (app, rows, changed) = (app.clone(), Rc::downgrade(rows), changed.clone());
        Rc::new(move |anchor, uuid, to| {
            let written = app.with_db(|db| db.move_guided_file(uuid, to));
            write_ok(anchor, "guided.move", written, Failed::Save);
            changed();
            let Some(rows) = rows.upgrade() else { return };
            // The create row comes first.
            let rows = rows.borrow();
            if let Some(row) = rows.get(to + 1).or(rows.last()) { row.grab_focus(); }
        })
    };
    for (index, file) in files.into_iter().enumerate() {
        let row = build_guided_file_row(
            &file, app, changed.clone(),
            preview.clone(),
        );
        crate::presets::add_reordering(&row, file.uuid.to_string(), index, move_to.clone());
        group.add(&row);
        rows.borrow_mut().push(row);
    }
}

fn build_create_row(
    app: &MeditateApplication,
    nav_view: &adw::NavigationView,
    changed: Changed,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(gettext("Create new guided file…"))
        .activatable(true)
        .build();
    let plus = gtk::Image::from_icon_name("list-add-symbolic");
    plus.add_css_class("dim-label");
    row.add_suffix(&plus);

    let app_for_create = app.clone();
    // The import's dialog and messages hang on the navigation view:
    // a rebuild can remove this row meanwhile.
    let nav_view_for_create = nav_view.clone();
    let changed_for_create = changed.clone();
    row.connect_activated(move |_| {
        let anchor = nav_view_for_create.clone().upcast::<gtk::Widget>();
        let app_for_pick = app_for_create.clone();
        let changed_for_pick = changed_for_create.clone();
        let nav_view = nav_view_for_create.clone();
        let reading = Rc::new(std::cell::Cell::new(false));
        pick_file_for_open(&anchor.clone(), move |picked| {
            let pick = match picked {
                OpenFile::Reading { .. } => {
                    // Only a slow file: say why the dialog takes a moment.
                    reading.set(true);
                    let (reading, nav_view) = (reading.clone(), nav_view.clone());
                    glib::timeout_add_local_once(std::time::Duration::from_millis(500), move || {
                        if reading.get() {
                            crate::db::show_toast(&nav_view, gettext("Reading length"));
                        }
                    });
                    return;
                }
                OpenFile::Read(pick) => pick,
                OpenFile::Failed { .. } => return reading.set(false),
            };
            // The user picked it: the dialog comes even if they left the page meanwhile.
            reading.set(false);
            let app = app_for_pick.clone();
            let changed = changed_for_pick.clone();
            import_picked_file(
                &anchor,
                &app,
                pick,
                move |_row| {
                    changed();
                },
            );
        });
    });

    row
}

fn build_guided_file_row(
    file: &GuidedFile,
    app: &MeditateApplication,
    changed: Changed,
    preview: Preview,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title(&file.name)
        .subtitle(format_duration_brief(file.duration_secs))
        .activatable(false)
        .build();

    // Star toggle (prefix). Accent-coloured when on, dim outline
    // when off — same visual language the preset chooser uses.
    let star_btn = gtk::Button::builder()
        .icon_name(if file.is_starred {
            "starred-symbolic"
        } else {
            "non-starred-symbolic"
        })
        .css_classes(if file.is_starred {
            vec!["flat", "circular", "preset-star-on"]
        } else {
            vec!["flat", "circular"]
        })
        .tooltip_text(if file.is_starred {
            gettext("Unstar: remove from home list")
        } else {
            gettext("Star: show in home list")
        })
        .valign(gtk::Align::Center)
        .build();
    let app_for_star = app.clone();
    let uuid_for_star = file.uuid.to_string();
    let new_starred = meditate_core::db::StarredState::from_flag(!file.is_starred);
    let changed_for_star = changed.clone();
    star_btn.connect_clicked(move |btn| {
        let written = app_for_star.with_db(|db| {
            db.set_guided_file_starred(&uuid_for_star, new_starred)
        });
        write_ok(btn, "guided.star", written, Failed::Save);
        changed_for_star();
    });
    row.add_prefix(&star_btn);

    let playing = file.clone();
    add_preview_button(&row, file.uuid.as_str(), gettext("Preview"), &preview, move || {
        Ok(RevertWhen::NotPlaying(crate::sound::play_guided_preview(&playing)))
    });

    // Rename suffix.
    let rename_btn = gtk::Button::builder()
        .icon_name("document-edit-symbolic")
        .tooltip_text(gettext("Rename"))
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .build();
    {
        let app = app.clone();
        let uuid = file.uuid.to_string();
        let current_name = file.name.clone();
        let changed = changed.clone();
        rename_btn.connect_clicked(move |btn| {
            let Some(toast_overlay) = crate::db::page_overlay(btn) else { return };
            present_rename_dialog(
                btn,
                &app,
                &uuid,
                &current_name,
                changed.clone(),
                &toast_overlay,
            );
        });
    }
    row.add_suffix(&rename_btn);

    // Delete suffix.
    let delete_btn = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(gettext("Delete file"))
        .css_classes(["flat", "circular", "destructive-action"])
        .valign(gtk::Align::Center)
        .build();
    {
        let app = app.clone();
        let uuid = file.uuid.to_string();
        let display_name = file.name.clone();
        let changed = changed.clone();
        let preview = preview.clone();
        delete_btn.connect_clicked(move |btn| {
            let Some(toast_overlay) = crate::db::page_overlay(btn) else { return };
            present_delete_dialog(
                btn,
                &app,
                &uuid,
                &display_name,
                changed.clone(),
                &toast_overlay,
                preview.clone(),
            );
        });
    }
    row.add_suffix(&delete_btn);

    row
}

fn empty_state_row() -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(gettext("No guided files imported"))
        .subtitle(gettext("Tap the row above to add one"))
        .activatable(false)
        .selectable(false)
        .build();
    row.add_css_class("dim-label");
    row
}

fn present_rename_dialog(
    anchor: &gtk::Button,
    app: &MeditateApplication,
    uuid: &str,
    current_name: &str,
    changed: Changed,
    toast_overlay: &adw::ToastOverlay,
) {
    let except = uuid.to_string();
    let taken = taken_in(app, move |db, name| meditate_core::db::is_guided_file_name_taken_from_db(db, name, &except));
    let app = app.clone();
    let uuid = uuid.to_string();
    let old_name = current_name.to_string();
    let toast_overlay = toast_overlay.clone();
    name_dialog(anchor, &gettext("Rename Guided File"), current_name, "", &gettext("Rename"), taken, move |new_name| {
        if new_name == old_name {
            return Some(Ok(()));
        }
        let renamed = app.with_db(|db| db.rename_guided_file(&uuid, new_name));
        if !matches!(renamed, Some(Ok(()))) {
            return renamed;
        }
        changed();

        // Undo: rename back to old_name. Same DB call, fires another
        // guided_file_update event with the old name as the new value
        // — peers replay it correctly because the event log resolves
        // by lamport_ts (undo's event is later, so it wins).
        let app_for_undo = app.clone();
        let uuid_for_undo = uuid.clone();
        let old_name_for_undo = old_name.clone();
        let changed_for_undo = changed.clone();
        let overlay_for_failure = toast_overlay.clone();
        let toast = crate::db::undo_toast(gettext("File renamed"), move || {
            let renamed = app_for_undo.with_db(|db| {
                db.rename_guided_file(&uuid_for_undo, &old_name_for_undo)
            });
            write_ok(&overlay_for_failure, "guided.rename.undo", renamed, Failed::Save);
            changed_for_undo();
        }, || {});
        crate::db::post_toast(&toast_overlay, Some("guided"), toast);
        renamed
    });
}

fn present_delete_dialog(
    anchor: &gtk::Button,
    app: &MeditateApplication,
    uuid: &str,
    display_name: &str,
    changed: Changed,
    toast_overlay: &adw::ToastOverlay,
    preview: Preview,
) {
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Delete Guided File?"))
        .body(format!(
            "{} \"{}\". {}",
            gettext("This will permanently remove"),
            display_name,
            gettext("Past sessions logged with this file stay in the log."),
        ))
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));
    dialog.add_response("delete", &gettext("Delete"));
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);

    let app = app.clone();
    let uuid = uuid.to_string();
    let display_name_for_response = display_name.to_string();
    let toast_overlay_for_response = toast_overlay.clone();
    dialog.connect_response(None, move |_, id| {
        if id != "delete" {
            return;
        }
        preview.stop_if(&uuid);
        // The audio stays for the Undo offer (core). A row already gone
        // (deleted on another device) offers nothing.
        let dir = crate::sync_runner::local_guided_dir();
        let file = match app.with_db(|db| meditate_core::guided::delete_for_undo(db, &uuid, &dir)) {
            Some(Ok(Some(file))) => file,
            Some(Ok(None)) => return,
            failed => {
                write_ok(&toast_overlay_for_response, "guided.delete", failed, Failed::Delete);
                return;
            }
        };
        changed();

        offer_guided_undo(
            &toast_overlay_for_response,
            &gettext("'{name}' deleted").replace("{name}", &display_name_for_response),
            &app,
            file,
            changed.clone(),
        );
    });

    dialog.present(Some(anchor));
}

// ── Helpers ──────────────────────────────────────────────────────────

/// Offer Undo of a guided file's delete (core's `undo_delete`). A
/// restore that fails (a sync holding the database) is offered again;
/// a name taken meanwhile ends it, and core drops the kept audio, as
/// it does when an offer ends untaken.
fn offer_guided_undo(
    overlay: &adw::ToastOverlay,
    title: &str,
    app: &MeditateApplication,
    file: GuidedFile,
    changed: Changed,
) {
    let ended = file.clone();
    let (overlay_again, app) = (overlay.clone(), app.clone());
    let toast = crate::db::undo_toast(
        title,
        move || match app.with_db(|db| meditate_core::guided::undo_delete(db, &file)) {
            Some(Ok(())) => {
                changed();
            }
            Some(Err(clash @ meditate_core::db::DbError::DuplicateGuidedFile(_))) => {
                write_ok(&overlay_again, "guided.restore", Some(Err::<(), _>(clash)), Failed::Save);
            }
            failed => {
                meditate_core::log("guided.restore", &format!("failed: {failed:?}"));
                offer_guided_undo(&overlay_again, &crate::db::failed_text(crate::db::Failed::Save), &app, file.clone(), changed.clone());
            }
        },
        move || meditate_core::guided::drop_deleted(&ended),
    );
    crate::db::post_toast(overlay, Some("guided"), toast);
}

pub use meditate_core::format::format_duration_brief;

// ── Playback (phase 6) ───────────────────────────────────────────────

/// A live gst playbin instance + its bus watch guard. The timer view
/// holds one of these in a RefCell across the running session and
/// tears it down on stop / save / discard / reset. Drop runs the
/// pipeline's set_state(Null) AND the watch guard's drop (which
/// removes the bus watch).
#[derive(Debug)]
pub struct GuidedPlayback {
    pipeline: gstreamer::Pipeline,
    /// Holds the bus watch alive; dropping it removes the watch.
    _watch: gstreamer::bus::BusWatchGuard,
}

impl GuidedPlayback {
    /// Build a fresh playbin pointed at `path` and set its state to
    /// Playing. Returns Err with a human-readable string for any gst
    /// failure (init, element creation, file URI bad, state change).
    /// `on_eos` fires on the GTK main thread when the playback hits
    /// end-of-stream — used by the timer view to slide into Overtime
    /// in case the audio happens to end slightly earlier than the
    /// duration we probed at import time.
    pub fn start(
        path: &Path,
        on_eos: impl Fn() + 'static,
        on_error: impl Fn() + 'static,
    ) -> Result<Self, String> {
        use gst::prelude::*;
        use gstreamer as gst;

        gst::init().map_err(|e| format!("gst init failed: {e}"))?;

        let abs = path
            .canonicalize()
            .map_err(|e| format!("canonicalize {}: {e}", path.display()))?;
        let uri = gtk::glib::filename_to_uri(&abs, None).map_err(|e| e.to_string())?;

        // playbin is itself a pipeline: full audio decode + render
        // through the platform's autoaudiosink. Same element used in
        // the duration probe — same compatibility envelope.
        let pipeline = gst::ElementFactory::make("playbin")
            .property("uri", &uri)
            .build()
            .map_err(|e| format!("create playbin: {e}"))?
            .downcast::<gst::Pipeline>()
            .map_err(|_| "playbin is not a pipeline".to_string())?;

        // `add_watch_local` (vs `add_watch` / `connect_message`) takes
        // a !Send closure and dispatches on the thread-local main
        // context — the right shape when the closure body touches
        // GTK objects (which are themselves !Send). The returned
        // BusWatchGuard removes the watch on Drop.
        let bus = pipeline
            .bus()
            .ok_or_else(|| "pipeline missing bus".to_string())?;
        let on_eos = Rc::new(on_eos);
        let on_error = Rc::new(on_error);
        let watch = bus
            .add_watch_local(move |_, msg| {
                use gst::MessageView;
                match msg.view() {
                    MessageView::Eos(_) => on_eos(),
                    MessageView::Error(err) => {
                        meditate_core::log(
                            "guided.playback",
                            &format!(
                                "error: {} ({})",
                                err.error(),
                                err.debug().unwrap_or_default(),
                            ),
                        );
                        on_error();
                    }
                    _ => {}
                }
                glib::ControlFlow::Continue
            })
            .map_err(|e| format!("add_watch_local: {e}"))?;

        pipeline
            .set_state(gst::State::Playing)
            .map_err(|e| format!("set state Playing: {e}"))?;

        Ok(Self {
            pipeline,
            _watch: watch,
        })
    }

    /// Pause playback in place. Position freezes; resume() picks up
    /// at the same offset. No-op if the pipeline already isn't in a
    /// playing state.
    pub fn pause(&self) {
        use gst::prelude::*;
        use gstreamer as gst;
        let _ = self.pipeline.set_state(gst::State::Paused);
    }

    /// Resume playback from the position where pause() left off.
    pub fn resume(&self) {
        use gst::prelude::*;
        use gstreamer as gst;
        let _ = self.pipeline.set_state(gst::State::Playing);
    }
}

impl Drop for GuidedPlayback {
    fn drop(&mut self) {
        use gst::prelude::*;
        use gstreamer as gst;
        let _ = self.pipeline.set_state(gst::State::Null);
        // The BusWatchGuard's own Drop removes the bus watch.
    }
}

// ── Duration probe ─────────────────────────────────────────

/// Probe the duration of an audio file in seconds, using a paused
/// gstreamer `playbin` pipeline. Synchronous — for typical guided-
/// meditation files this returns within a few hundred milliseconds.
/// A file that opens but carries no audio stream (a video-only
/// mp4) is `AudioFileError::NoAudioTrack` — playbin would otherwise
/// report the video's length and the session would play silence.
/// Where the runtime can't decode that video at all (flatpak without
/// codecs-extra) playbin fails first and it surfaces as `Other`.
///
/// Why playbin instead of pbutils' Discoverer: pbutils requires the
/// `gstreamer-plugins-base-dev` system package to build against,
/// which isn't part of Debian's `libgstreamer-plugins-base1.0-0`
/// runtime metadata package. Using only the core `gstreamer` crate
/// avoids the extra dev-package dependency.
pub fn probe_duration_secs(path: &Path) -> Result<u32, AudioFileError> {
    probe_within(path, gstreamer::ClockTime::from_seconds(5))
}

fn probe_within(path: &Path, timeout: gstreamer::ClockTime) -> Result<u32, AudioFileError> {
    use gst::prelude::*;
    use gstreamer as gst;

    /// Shuts the pipeline on every way out, so no decoder stays Paused.
    struct Shut(gst::Element);
    impl Drop for Shut {
        fn drop(&mut self) {
            let _ = self.0.set_state(gst::State::Null);
        }
    }

    let other = AudioFileError::Other;
    gst::init().map_err(|e| other(format!("gst init failed: {e}")))?;

    let abs = path
        .canonicalize()
        .map_err(|e| other(format!("canonicalize {}: {e}", path.display())))?;
    let uri = gtk::glib::filename_to_uri(&abs, None).map_err(|e| other(e.to_string()))?;

    let pipeline = gst::ElementFactory::make("playbin")
        .property("uri", &uri)
        .build()
        .map_err(|e| other(format!("create playbin: {e}")))?;
    let audio_sink = gst::ElementFactory::make("fakesink")
        .property("sync", false)
        .build()
        .map_err(|e| other(format!("create audio fakesink: {e}")))?;
    let video_sink = gst::ElementFactory::make("fakesink")
        .property("sync", false)
        .build()
        .map_err(|e| other(format!("create video fakesink: {e}")))?;
    pipeline.set_property("audio-sink", &audio_sink);
    pipeline.set_property("video-sink", &video_sink);
    let shut = Shut(pipeline.clone());

    pipeline
        .set_state(gst::State::Paused)
        .map_err(|e| other(format!("set state Paused: {e}")))?;

    let (state_change, _, _) = pipeline.state(timeout);
    // Still opening when the wait ran out: not "no audio track".
    if state_change == Ok(gst::StateChangeSuccess::Async) {
        return Err(AudioFileError::TooSlow);
    }
    state_change.map_err(|e| other(format!("waiting for Paused: {e}")))?;

    if let Some(bus) = pipeline.bus() {
        while let Some(msg) = bus.pop_filtered(&[gst::MessageType::Error]) {
            if let gst::MessageView::Error(err) = msg.view() {
                return Err(other(format!("{} ({})", err.error(), err.debug().unwrap_or_default())));
            }
        }
    }

    let n_audio = pipeline.property::<i32>("n-audio");
    let duration: Option<gst::ClockTime> = pipeline.query_duration();
    drop(shut);
    if n_audio == 0 {
        return Err(AudioFileError::NoAudioTrack);
    }

    let nanos = duration
        .or_else(|| duration_by_parsing(&abs))
        .ok_or_else(|| other(format!("duration unknown for {}", path.display())))?
        .nseconds();
    Ok((nanos.div_ceil(1_000_000_000)) as u32)
}

/// The length of a file whose header gives none (an MP3 without a
/// Xing header, raw AAC): parse it through to the end, without
/// decoding, and read where it got (0.13 s for 30 minutes).
fn duration_by_parsing(abs: &Path) -> Option<gstreamer::ClockTime> {
    use gst::prelude::*;
    use gstreamer as gst;

    let pipeline = gst::Pipeline::new();
    let src = gst::ElementFactory::make("filesrc")
        .property("location", abs.to_string_lossy().as_ref())
        .build()
        .ok()?;
    let parse = gst::ElementFactory::make("parsebin").build().ok()?;
    let sink = gst::ElementFactory::make("fakesink").property("sync", false).build().ok()?;
    pipeline.add_many([&src, &parse, &sink]).ok()?;
    src.link(&parse).ok()?;
    let sink_pad = sink.static_pad("sink")?;
    parse.connect_pad_added(move |_, pad| {
        if !sink_pad.is_linked() {
            let _ = pad.link(&sink_pad);
        }
    });
    pipeline.set_state(gst::State::Playing).ok()?;
    let ended = pipeline
        .bus()?
        .timed_pop_filtered(gst::ClockTime::from_seconds(30), &[gst::MessageType::Eos, gst::MessageType::Error])
        .is_some_and(|msg| matches!(msg.view(), gst::MessageView::Eos(_)));
    let position = ended.then(|| pipeline.query_position::<gst::ClockTime>()).flatten();
    let _ = pipeline.set_state(gst::State::Null);
    position
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Deleting the file that previews in Manage Imports stops it and
    /// turns its button back (#530), with nothing run in between: the
    /// preview of a file that isn't there (no sound) would end by itself.
    #[test]
    fn deleting_a_previewing_guided_file_stops_it() {
        use crate::gtk_test::PLAY;
        crate::gtk_test::run(|| {
            let (app, window, nav) = crate::gtk_test::chooser_host();
            push_guided_files_chooser(&nav, &app, || {});
            let playing = crate::gtk_test::delete_while_previewing(&window, &nav, "Body Scan");
            assert_eq!(playing.icon_name().as_deref(), Some(PLAY));
            assert!(!crate::sound::previewing(), "stopped with its file");
            crate::gtk_test::settle();
        });
    }

    /// Another file's delete leaves the preview playing; its own stops
    /// it while the file is still stored.
    #[test]
    fn a_guided_preview_stops_before_its_delete() {
        use crate::gtk_test::{page_anchor, respond, start_preview, PLAY};
        crate::gtk_test::run(|| {
            let (app, window, nav) = crate::gtk_test::chooser_host();
            let app_for_stop = app.clone();
            let (preview, stops) = crate::gtk_test::recording_preview(move || {
                app_for_stop.with_db(|db| meditate_core::db::find_guided_file_by_uuid_from_db(db, "guided-a")).unwrap().unwrap().is_some()
            });
            let playing = start_preview(&preview, "guided-a");
            for uuid in ["guided-b", "guided-a"] {
                present_delete_dialog(&page_anchor(&nav), &app, uuid, "x", Rc::new(|| {}), &adw::ToastOverlay::new(), preview.clone());
                respond(&window, "delete");
                assert_eq!(*stops.borrow(), if uuid == "guided-a" { vec![true] } else { vec![] }, "{uuid}");
            }
            assert_eq!(playing.icon_name().as_deref(), Some(PLAY));
        });
    }

    #[test]
    fn a_closed_guided_import_dialog_is_freed() {
        crate::gtk_test::run(|| {
            let (app, _window, _nav) = crate::gtk_test::chooser_host();
            let pick = GuidedPick { name: "Body Scan".into(), path: "/nonexistent/a.ogg".into(), duration_secs: 600, uuid: None, local: None };
            crate::gtk_test::assert_dialog_freed(|anchor| import_picked_file(anchor.upcast_ref(), &app, pick, |_| {}));
        });
    }

    /// Leaving the page frees it and every widget in it (#352).
    #[test]
    fn a_closed_guided_chooser_is_freed() {
        crate::gtk_test::run(|| {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            crate::gtk_test::assert_freed_when_popped(&nav, || push_guided_files_chooser(&nav, &app, || {}));
            // Closed while its preview plays (a file that isn't there: no sound).
            crate::gtk_test::assert_freed_when_popped(&nav, || {
                push_guided_files_chooser(&nav, &app, || {});
                crate::gtk_test::row_button(&nav, "Body Scan", crate::gtk_test::PLAY).emit_clicked();
            });
        });
    }

    #[test]
    fn a_local_file_gone_since_the_scan_is_missing() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.ogg"), b"x").unwrap();
        let root = dir.path().to_str().unwrap().to_string();
        let local = move |rel: &str| GuidedPick {
            name: rel.into(),
            path: rel.into(),
            duration_secs: 60,
            uuid: None,
            local: Some(meditate_core::guided::LocalRef { id: 1, folder: String::new(), root: root.clone() }),
        };
        assert!(!local_file_gone(&local("a.ogg")));
        std::fs::remove_file(dir.path().join("a.ogg")).unwrap();
        assert!(local_file_gone(&local("a.ogg")), "deleted since the scan");
        let open_file = GuidedPick::from_open_file("b".into(), "/nowhere/b.ogg".into(), 60);
        assert!(!local_file_gone(&open_file), "only Local Folder files");
        // Start checks it before the player: no session, the message.
        crate::gtk_test::run(move || {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            let (_app, window, view) = crate::gtk_test::timer_host();
            let imp = view.imp();
            imp.mode_toggle_group.set_active_name(Some("guided"));
            imp.select_local_pick(local("a.ogg"));
            imp.on_start();
            assert_eq!(imp.ui_state(), meditate_core::session::UiState::Idle);
            assert!(!imp.guided_track(), "no player");
            assert!(crate::db::shows_slot(&window.overlay_in_view(), "file-missing"), "File not found in the local folder");
        });
    }

    #[test]
    fn probe_duration_secs_returns_close_to_known_bell_length() {
        let p = Path::new("data/sounds/bell.ogg");
        if !p.exists() {
            eprintln!("skipping: data/sounds/bell.ogg not present");
            return;
        }
        let secs = probe_duration_secs(p).expect("probe should succeed");
        assert!(
            (9..=11).contains(&secs),
            "bell.ogg ≈ 9.83 s — probe returned {secs}",
        );
    }

    // ── mp4 import (issue #2) ────────────────────────────────────────
    // Fixtures: 1 s mono AAC, the audio-only ones in .m4a and .mp4
    // containers, an mp4 with an H.264 video track next to the audio,
    // and a video-only mp4 (no audio stream at all).

    #[test]
    fn a_guided_playback_error_reaches_the_session() {
        crate::gtk_test::run(|| {
            let dir = tempfile::tempdir().unwrap();
            let broken = dir.path().join("broken.ogg");
            std::fs::write(&broken, vec![0x5a; 4096]).unwrap();
            let errors = Rc::new(std::cell::Cell::new(0));
            let seen = errors.clone();
            let playback = GuidedPlayback::start(&broken, || {}, move || seen.set(seen.get() + 1));
            crate::gtk_test::pump_until(|| errors.get() > 0);
            assert_eq!(errors.get(), 1, "the error reaches the caller: {:?}", playback.err());
        });
    }

    #[test]
    fn the_open_file_probe_runs_off_the_main_thread() {
        crate::gtk_test::run(|| {
            let got = Rc::new(RefCell::new(None));
            let sink = got.clone();
            probe_off_thread(fixture("audio_only.m4a"), move |r| *sink.borrow_mut() = Some(r));
            assert_eq!(*got.borrow(), None, "the call doesn't wait for the probe");
            crate::gtk_test::pump_until(|| got.borrow().is_some());
            assert_eq!(*got.borrow(), Some(Ok(1)), "the length reaches the main loop");
        });
    }

    #[test]
    fn a_probe_that_times_out_says_so() {
        // No wait at all: the file is still opening.
        assert_eq!(probe_within(&fixture("audio_only.m4a"), gstreamer::ClockTime::ZERO), Err(AudioFileError::TooSlow));
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name)
    }

    #[test]
    fn probe_reads_aac_in_m4a() {
        assert_eq!(probe_duration_secs(&fixture("audio_only.m4a")), Ok(1));
    }

    #[test]
    fn probe_reads_audio_only_mp4() {
        assert_eq!(probe_duration_secs(&fixture("audio_only.mp4")), Ok(1));
    }

    #[test]
    fn probe_reads_mp4_with_video_track() {
        assert_eq!(probe_duration_secs(&fixture("video_and_audio.mp4")), Ok(1));
    }

    #[test]
    fn probe_rejects_video_only_mp4_as_no_audio_track() {
        assert_eq!(
            probe_duration_secs(&fixture("video_only.mp4")),
            Err(AudioFileError::NoAudioTrack),
        );
    }

    #[test]
    fn probe_reads_an_mp3_without_a_duration_header() {
        // A paused playbin has no duration for these (CBR or VBR MP3
        // without a Xing header, raw AAC), so Open File refused them.
        let secs = probe_duration_secs(&fixture("no_duration_header.mp3"));
        assert!(matches!(secs, Ok(1..=2)), "{secs:?}");
    }

    #[test]
    fn probe_reads_raw_aac() {
        let secs = probe_duration_secs(&fixture("raw_adts.aac"));
        assert!(matches!(secs, Ok(1..=2)), "{secs:?}");
    }

    #[test]
    fn a_name_with_hash_or_percent_opens() {
        // "file://" + the path made `#` start a fragment and `%25` an
        // escape, so "Talk #3.ogg" couldn't be opened.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("Talk #3, 100%25 calm.m4a");
        std::fs::copy(fixture("audio_only.m4a"), &p).unwrap();
        assert_eq!(probe_duration_secs(&p), Ok(1));
        let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/guided.rs")).unwrap();
        let code = src.split("#[cfg(test)]\nmod tests").next().unwrap();
        assert!(!code.contains("format!(\"file://"), "every file URI is escaped");
    }

    #[test]
    fn probe_of_non_media_is_other_error_not_no_audio() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("notes.mp3");
        std::fs::write(&p, b"not audio at all").unwrap();
        assert!(matches!(probe_duration_secs(&p), Err(AudioFileError::Other(_))));
    }

    fn guided_transcode(name: &str) -> Result<u32, AudioFileError> {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("out.ogg");
        crate::sounds::transcode_to_ogg(&fixture(name), &dest, Some(&AtomicBool::new(false)))?;
        probe_duration_secs(&dest)
    }

    #[test]
    fn a_guided_wav_is_stored_converted() {
        // Kept as-is, a 15-minute WAV was over the 100 MB sync cap.
        let dir = tempfile::tempdir().unwrap();
        let (_, dest) = do_import_io(&fixture("tone.wav"), dir.path(), &AtomicBool::new(false)).unwrap();
        assert_eq!(&std::fs::read(&dest).unwrap()[..4], b"OggS");
        assert_eq!(probe_duration_secs(&dest), Ok(1));
        // A file still over the cap is refused, with its own message.
        let src = crate::test_src::production("src/guided.rs");
        assert!(src.contains("meditate_core::sound::keep_if_syncable(&dest_path)?;"));
        assert!(src.contains("Err(e) => crate::db::show_failure(&parent, crate::sound::audio_error_text(&e)),"));
        assert!(crate::test_src::production("src/sound.rs").contains("AudioFileError::TooLargeToSync => crate::guided::too_large_to_sync(),"));
    }

    #[test]
    fn guided_transcode_accepts_m4a() {
        assert_eq!(guided_transcode("audio_only.m4a"), Ok(1));
    }

    #[test]
    fn guided_transcode_accepts_audio_only_mp4() {
        assert_eq!(guided_transcode("audio_only.mp4"), Ok(1));
    }

    #[test]
    fn guided_transcode_accepts_mp4_with_video_track() {
        assert_eq!(guided_transcode("video_and_audio.mp4"), Ok(1));
    }

    #[test]
    fn guided_transcode_of_video_only_mp4_is_no_audio_track() {
        // Used to hang forever (gst 1.26.2): decodebin exposed only
        // the video pad, nothing ever linked, no EOS, no error.
        assert_eq!(
            guided_transcode("video_only.mp4"),
            Err(AudioFileError::NoAudioTrack),
        );
    }

    #[test]
    fn a_failed_delete_keeps_the_audio_file() {
        // #52: the audio goes only with its row. A delete that fails
        // (a sync holding the database) says so and offers no Undo,
        // whose natural end would remove the file. Undo through core;
        // a restore that fails is offered again.
        use crate::gtk_test::{button_in, page_anchor, respond};
        crate::gtk_test::run(|| {
            let (app, window, nav) = crate::gtk_test::chooser_host();
            window.set_content(None::<&gtk::Widget>);
            let overlay = adw::ToastOverlay::new();
            overlay.set_child(Some(&nav));
            window.set_content(Some(&overlay));
            let audio = meditate_core::audio_files::guided_file_path(&crate::sync_runner::local_guided_dir(), "guided-a");
            crate::gtk_test::write_file(&audio, b"talk");
            let stored = || app.with_db(|db| meditate_core::db::find_guided_file_by_uuid_from_db(db, "guided-a")).unwrap().unwrap().is_some();
            let delete = || {
                present_delete_dialog(&page_anchor(&nav), &app, "guided-a", "Body Scan", Rc::new(|| {}), &overlay, crate::preview_button::Preview::new(|| {}));
                respond(&window, "delete");
            };
            crate::gtk_test::without_db(&app, delete);
            assert!(crate::db::shows_toast(&overlay, "Couldn't delete. Try again in a moment; if it keeps failing, free up storage.") && audio.exists() && stored(), "said, nothing gone");
            assert!(crate::gtk_test::widgets_in(&overlay).iter().all(|w| w.downcast_ref::<gtk::Button>().and_then(|b| b.label()).as_deref() != Some("Undo")), "no Undo");
            overlay.dismiss_all();
            crate::gtk_test::settle();
            delete();
            assert!(!stored() && audio.exists(), "the audio waits for the Undo");
            crate::gtk_test::without_db(&app, || button_in(&overlay, "Undo").emit_clicked());
            crate::gtk_test::settle();
            button_in(&overlay, "Undo").emit_clicked();
            assert!(stored() && audio.exists(), "restored on the second try");
            delete();
            overlay.dismiss_all();
            crate::gtk_test::settle();
            assert!(!audio.exists(), "gone once the Undo time ends");
        });
    }
}
