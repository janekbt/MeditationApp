//! Bell-sound chooser — the NavigationPage pushed when the user taps
//! a bell-sound row in the timer setup (Starting Bell sound, per-
//! interval-bell sound, Completion Sound). Lists every row in the
//! `bell_sounds` library (bundled + custom) with a per-row Play
//! button preview. Tapping a row body picks that sound and pops the
//! page; the caller's `on_selected` callback receives the chosen
//! UUID.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::application::MeditateApplication;
use crate::db::{write_ok, Failed, BellSound, BellSoundCategory};
use crate::i18n::gettext;
use crate::name_dialog::{name_dialog, taken_in, NameRow};
use crate::preview_button::{add_preview_button, Preview, RevertWhen};
use meditate_core::bell_volume::BellSlot;
use meditate_core::sound::AudioFileError;

/// Push the bell-sound chooser onto the navigation view in selection
/// mode. `current_uuid` is the row to mark with a checkmark when
/// the page opens — pass `None` for "nothing selected yet". The
/// `on_selected` callback fires when the user taps a row body and
/// receives the chosen UUID; the page pops automatically right
/// after.
pub fn push_sounds_chooser(
    nav_view: &adw::NavigationView,
    app: &MeditateApplication,
    slot: Option<BellSlot>,
    current_uuid: Option<String>,
    volume: meditate_core::bell_volume::BellVolume,
    on_selected: impl Fn(String) + 'static,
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
        .tag("bell-sounds-chooser")
        .title(gettext("Choose Bell Sound"))
        .child(&toolbar)
        .build();

    let on_selected = Rc::new(on_selected);
    let nav_view_clone = nav_view.clone();

    // Track every row we add so a rebuild can drain them by ref.
    // Adw.PreferencesGroup wraps its rows inside an internal GtkBox,
    // so group.first_child() returns the wrapper — iterating that
    // would spin forever (and yell "tried to remove non-child" at
    // every loop). Holding row refs ourselves bypasses the wrapper
    // entirely.
    let rows: Rc<RefCell<Vec<gtk::Widget>>> = Rc::default();

    // One for the page: the sound playing outlives a rebuild of the rows.
    // Back or a pick stops it, so a bell doesn't ring on into Setup.
    let preview = Preview::new(crate::sound::stop_preview);
    crate::preview_button::stop_when_hidden(&page, &preview);
    let app_for_rb = app.clone();
    crate::Rebuilder::new(&page, move |rebuilder| {
        rebuild_chooser_rows(
            &group,
            &rows,
            &app_for_rb,
            slot,
            current_uuid.as_deref(),
            &preview,
            volume,
            &nav_view_clone,
            on_selected.clone(),
            rebuilder.clone(),
        );
    })
    .rebuild();

    nav_view.push(&page);
}

/// Drain every previously-added row from the chooser's group, then
/// rebuild from the current bell_sounds library state. The synthetic
/// "Choose your own…" row goes back at the top.
fn rebuild_chooser_rows(
    group: &adw::PreferencesGroup,
    rows: &Rc<RefCell<Vec<gtk::Widget>>>,
    app: &MeditateApplication,
    slot: Option<BellSlot>,
    current_uuid: Option<&str>,
    preview: &Preview,
    volume: meditate_core::bell_volume::BellVolume,
    nav_view: &adw::NavigationView,
    on_selected: Rc<dyn Fn(String)>,
    rebuilder: crate::Rebuilder,
) {
    // A failed read keeps the rows shown (rare: nothing changes).
    // An interval bell has no slot.
    let category = BellSlot::category(slot);
    let listed = app.with_db(|db| db.list_bell_sounds_for_slot(slot));
    let Some(sounds) = crate::db::read_then_clear("sounds.list", listed, group, rows) else { return };
    // A breath sound previews at its phase's length.
    let breath = slot.and_then(|slot| crate::sound::preview_breath(app, slot));

    // "Choose your own…" — synthetic, always at the top, opens a
    // file picker. The closure borrows the same rebuilder so a
    // successful import re-renders the list with the new row. The
    // chooser's category flows through to the insert call so an
    // import from a Box Breath phase chooser auto-tags BoxBreath.
    let import_row = adw::ActionRow::builder()
        .title(gettext("Choose your own…"))
        .activatable(true)
        .build();
    let chooser_arrow = gtk::Image::from_icon_name("document-open-symbolic");
    chooser_arrow.add_css_class("dim-label");
    import_row.add_suffix(&chooser_arrow);
    let app_for_import = app.clone();
    let rebuilder_for_import = rebuilder.clone();
    import_row.connect_activated(move |row| {
        let rebuilder = rebuilder_for_import.clone();
        present_file_picker(
            row,
            &app_for_import,
            category,
            Box::new(move || {
                rebuilder.rebuild();
            }),
        );
    });
    group.add(&import_row);
    rows.borrow_mut().push(import_row.upcast());

    let selection = SelectionContext {
        current_uuid: current_uuid.map(std::string::ToString::to_string),
        on_selected,
        nav_view: nav_view.clone(),
        preview: preview.clone(),
        volume,
        breath,
    };

    for sound in sounds {
        let row = build_sound_row(&sound, app, rebuilder.clone(), &selection);
        group.add(&row);
        rows.borrow_mut().push(row.upcast());
    }
}

/// Selection-mode parameters for the unified row builder. The
/// chooser tap-picks the row's uuid via `on_selected` and pops the
/// nav view; `current_uuid` is the entry to mark with a checkmark.
struct SelectionContext {
    current_uuid: Option<String>,
    on_selected: Rc<dyn Fn(String)>,
    nav_view: adw::NavigationView,
    /// One preview for all rows: another row's Play supersedes it.
    preview: Preview,
    /// The volume of the bell the chooser is open for: previews play at it.
    volume: meditate_core::bell_volume::BellVolume,
    /// The phase and length a breath sound previews at.
    breath: crate::sound::Breath,
}

/// Build a sound-library row for the chooser: tap-to-pick body
/// plus per-row Play/Stop preview, Rename, and (for non-bundled
/// rows) Delete.
fn build_sound_row(
    sound: &BellSound,
    app: &MeditateApplication,
    rebuilder: crate::Rebuilder,
    selection: &SelectionContext,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .use_markup(false)
        .title(&sound.name)
        .subtitle(if sound.lasts_its_phase() {
            gettext("Lasts as long as the phase")
        } else if sound.is_bundled {
            gettext("Bundled")
        } else {
            gettext("Custom")
        })
        .activatable(true)
        .build();

    // Checkmark for the currently-selected row. Lives left of the
    // buttons because suffix order is left→right on the right side,
    // so adding it first lands it adjacent to the title block.
    if selection.current_uuid.as_deref() == Some(sound.uuid.as_str()) {
        let check = gtk::Image::from_icon_name("object-select-symbolic");
        check.add_css_class("selected-check");
        row.add_suffix(&check);
    }

    let playing = sound.clone();
    let (volume, breath) = (selection.volume, selection.breath);
    add_preview_button(&row, sound.uuid.as_str(), gettext("Preview sound"), &selection.preview, move || {
        Ok(RevertWhen::NotPlaying(crate::sound::play_preview(&playing, volume, breath)))
    });
    add_rename_button(&row, sound, app, rebuilder.clone());
    if !sound.is_bundled {
        // Bundled rows stay permanent — the seed re-creates them on
        // every open anyway, and an accidental tombstone could
        // confuse a peer.
        add_delete_button(&row, sound, app, rebuilder, &selection.preview);
    }

    let uuid = sound.uuid.to_string();
    let on_selected = selection.on_selected.clone();
    let nav_view = selection.nav_view.clone();
    row.connect_activated(move |_| {
        on_selected(uuid.clone());
        nav_view.pop();
    });
    row
}

fn add_rename_button(
    row: &adw::ActionRow,
    sound: &BellSound,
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
    let uuid = sound.uuid.to_string();
    let name = sound.name.clone();
    rename_btn.connect_clicked(move |btn| {
        present_rename_dialog(btn, &app, &uuid, &name, rebuilder.clone());
    });
    row.add_suffix(&rename_btn);
}

fn add_delete_button(
    row: &adw::ActionRow,
    sound: &BellSound,
    app: &MeditateApplication,
    rebuilder: crate::Rebuilder,
    preview: &Preview,
) {
    let delete_btn = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .tooltip_text(gettext("Delete sound"))
        .css_classes(["flat", "circular", "destructive-action"])
        .valign(gtk::Align::Center)
        .build();
    let app = app.clone();
    let uuid = sound.uuid.to_string();
    let preview = preview.clone();
    delete_btn.connect_clicked(move |btn| {
        present_delete_dialog(btn, &app, &uuid, rebuilder.clone(), preview.clone());
    });
    row.add_suffix(&delete_btn);
}

/// Open a file picker, validate the chosen file, and (on confirm)
/// import it into the bell-sound library. Calls `on_imported` after
/// a successful import so the caller can rebuild its list.
fn present_file_picker(
    anchor: &adw::ActionRow,
    app: &MeditateApplication,
    category: BellSoundCategory,
    on_imported: Box<dyn Fn()>,
) {
    let file_dialog = gtk::FileDialog::builder()
        .title(gettext("Choose Sound File"))
        .build();

    file_dialog.set_default_filter(Some(&audio_file_filter()));

    let parent = anchor
        .root()
        .and_then(|r| r.downcast::<gtk::Window>().ok());
    let on_imported = Rc::new(on_imported);
    let app = app.clone();
    let anchor = anchor.clone();
    file_dialog.open(
        parent.as_ref(),
        None::<&gtk::gio::Cancellable>,
        move |result| {
            let Ok(file) = result else { return; };
            let Some(path) = file.path() else { return; };

            // A file without audio is refused by the conversion itself,
            // after the name: no probe holds the window here.
            if let Some(refusal) = size_refusal(&path) {
                crate::db::show_failure(&anchor, refusal);
                return;
            }

            present_import_confirm_dialog(
                &anchor,
                &app,
                category,
                &path,
                on_imported.clone(),
            );
        },
    );
}

/// Why a sound file can't be imported, by its size: too large, or a
/// size that can't be read.
fn size_refusal(path: &std::path::Path) -> Option<String> {
    match std::fs::metadata(path) {
        Err(e) => Some(crate::sound::audio_error_text(&AudioFileError::Other(format!("size of {}: {e}", path.display())))),
        Ok(m) if !meditate_core::sound::is_within_size_limit(m.len()) => Some(gettext("This sound is larger than 10 MB. Pick a shorter sound.")),
        Ok(_) => None,
    }
}

/// File-dialog filter for every importable audio format. Suffix
/// rules are always case-insensitive (`.MP4`, `.Mp4` …), including
/// through the file-chooser portal. Shared by the bell and guided
/// pickers.
pub(crate) fn audio_file_filter() -> gtk::FileFilter {
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&gettext("Audio files")));
    for ext in meditate_core::sound::IMPORTABLE_EXTENSIONS {
        filter.add_suffix(ext);
    }
    filter
}


fn present_import_confirm_dialog(
    anchor: &adw::ActionRow,
    app: &MeditateApplication,
    category: BellSoundCategory,
    source_path: &std::path::Path,
    on_imported: Rc<Box<dyn Fn()>>,
) {
    let stem = meditate_core::sound::display_name_from_path(source_path);
    let filename = source_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();

    // Import is a custom button (not an AdwAlertDialog response) so
    // the dialog stays open while the worker thread transcodes —
    // responses auto-dismiss on dispatch and can't host a "loading"
    // state. With Import as a regular gtk::Button we can swap its
    // child for a spinner while the file IO is in flight, then
    // force_close the dialog when the worker reports back.
    let import_btn = gtk::Button::builder()
        .label(gettext("Import"))
        .css_classes(["suggested-action"])
        .hexpand(true)
        .build();

    // The shared name row: its hint says why Import is off, next to
    // the greyed button (tooltips don't reach touch users on the
    // Librem). One name set over both categories.
    let btn_for_row = import_btn.downgrade();
    let row = NameRow::new(
        &stem,
        taken_in(app, |db, name| meditate_core::db::is_bell_sound_name_taken_from_db(db, name, "")),
        move |savable| {
            if let Some(btn) = btn_for_row.upgrade() {
                btn.set_sensitive(savable);
            }
        },
    );

    // Wider gap (18px) between the form and Import so
    // import_btn↔Cancel and entry↔import_btn feel symmetric (Cancel
    // sits in AdwAlertDialog's own response row below extra_child).
    let extra_box = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .build();
    extra_box.append(&row.widget);
    extra_box.append(&import_btn);

    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Import Sound"))
        .body(gettext("Importing: {name}").replace("{name}", &filename))
        .extra_child(&extra_box)
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));
    row.enter_taps(&import_btn);

    // (uuid, mime) of a converted file whose store failed.
    let converted: crate::name_dialog::PendingImport<(String, &'static str)> = crate::name_dialog::pending_import(&dialog);

    // Store the converted file under the typed name: the dialog closes
    // with it, or stays with the name and says why (#428).
    // The Import button comes in: it holds this.
    let store = {
        let app = app.clone();
        let dialog = dialog.downgrade();
        let row = row.clone();
        let converted = converted.clone();
        Rc::new(move |import_btn: &gtk::Button, uuid: String, path: std::path::PathBuf, mime: &'static str| {
            let Some(dialog) = dialog.upgrade() else { return };
            let stored = app.with_db(|db| {
                db.import_bell_sound(&uuid, &row.name(), &path.to_string_lossy(), mime, category).map(drop)
            });
            if matches!(stored, Some(Ok(()))) {
                dialog.force_close();
                on_imported();
                return;
            }
            dialog.set_can_close(true);
            dialog.set_response_enabled("cancel", true);
            row.import_failed(import_btn, "sound.import", stored);
            *converted.borrow_mut() = Some(((uuid, mime), path));
        })
    };

    let source_for_click = source_path.to_path_buf();
    let row_for_click = row.clone();
    let dialog_for_click = dialog.downgrade();
    let anchor_for_click = anchor.clone();
    import_btn.connect_clicked(move |btn| {
        let Some(dialog) = dialog_for_click.upgrade() else { return };
        // Converted already, its store failed: store it again.
        let pending = converted.borrow_mut().take();
        if let Some(((uuid, mime), path)) = pending {
            store(btn, uuid, path, mime);
            return;
        }

        // Lock the dialog while the worker runs — Cancel disabled,
        // entry frozen, button greyed and showing a spinner.
        // can_close=false suppresses Escape too. The only exit
        // path is the spawn_local closure's force_close().
        dialog.set_can_close(false);
        dialog.set_response_enabled("cancel", false);
        row_for_click.entry.set_sensitive(false);
        btn.set_sensitive(false);

        show_converting(btn);

        // Off-thread: copy or transcode the file. !Send GTK widgets
        // stay on the main thread inside the spawn_local closure;
        // only the source PathBuf crosses into spawn_blocking.
        let source = source_for_click.clone();
        let anchor = anchor_for_click.clone();
        let (store, btn) = (store.clone(), btn.clone());
        glib::MainContext::default().spawn_local(async move {
            let import_result = gtk::gio::spawn_blocking(move || {
                do_import_io(&source, &crate::sync_runner::local_sounds_dir())
            }).await;

            match import_result.unwrap_or_else(|_| Err(AudioFileError::Other("import worker died".into()))) {
                Ok((new_uuid, dest_path, mime)) => return store(&btn, new_uuid, dest_path, mime),
                Err(e) => crate::db::show_failure(&anchor, crate::sound::audio_error_text(&e)),
            }
            // A failed conversion used up its pick: a retry starts anew.
            dialog.force_close();
        });
    });

    dialog.present(Some(anchor));
    row.entry.grab_focus();
}

/// Worker-thread half of the custom-sound import. Copies or
/// transcodes the source into `dest_dir` (the sounds folder) as
/// `<uuid>.<ext>` and returns the generated UUID, dest path, and
/// mime type so the caller can insert the bell_sounds row on the
/// main thread (Database is !Send). Anything that isn't already
/// WAV or OGG gets transcoded to OGG/Vorbis to dodge the gst 1.26.x
/// decodebin3 assertion-fail (see `transcode_to_ogg`).
fn do_import_io(
    source: &std::path::Path,
    dest_dir: &std::path::Path,
) -> std::result::Result<(String, std::path::PathBuf, &'static str), AudioFileError> {
    // wav and ogg pass through; everything else (no extension too)
    // transcodes to OGG/Vorbis on import. Core decides, for both apps.
    let (dest_ext, mime) = meditate_core::sound::import_target(source);

    let new_uuid = crate::db::mint_uuid();
    std::fs::create_dir_all(dest_dir).map_err(|e| e.to_string())?;
    let dest_path = meditate_core::audio_files::custom_sound_path(dest_dir, &new_uuid, dest_ext);

    if meditate_core::sound::import_passes_through(source) {
        // Don't use std::fs::copy — it follows symlinks at the
        // destination, which would let a pre-planted link at
        // dest_path silently overwrite an arbitrary file. The core
        // helper uses O_CREAT|O_EXCL plus O_NOFOLLOW to refuse a
        // pre-existing or symlinked destination.
        meditate_core::sound::safe_copy_no_follow(source, &dest_path)
            .map_err(|e| e.to_string())?;
    } else if let Err(e) = transcode_to_ogg(source, &dest_path, None) {
        let _ = std::fs::remove_file(&dest_path);
        return Err(e);
    }

    Ok((new_uuid, dest_path, mime))
}

/// The import button while its file converts: a spinner and "Converting…".
pub(crate) fn show_converting(btn: &gtk::Button) {
    let busy = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(8)
        .halign(gtk::Align::Center)
        .build();
    busy.append(&adw::Spinner::new());
    busy.append(&gtk::Label::new(Some(&gettext("Converting…"))));
    btn.set_child(Some(&busy));
}

/// Decode `source` (any format gst reads) and write it to `dest` as
/// OGG/Vorbis at quality 0.4, keeping its channels; runs on the
/// calling thread. `cancel` is polled every 250 ms: when it flips the
/// pipeline stops and this returns `Cancelled`.
///
///   filesrc ! decodebin ! audioconvert ! audioresample !
///   vorbisenc quality=0.4 ! oggmux ! filesink
///
/// Legacy `decodebin`, not `decodebin3`: the newer element has a race
/// in `mq_slot_handle_stream_start` that aborts the process on some
/// MP3 streams (gst 1.26.x).
pub(crate) fn transcode_to_ogg(
    source: &std::path::Path,
    dest: &std::path::Path,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> std::result::Result<(), AudioFileError> {
    use gst::prelude::*;
    use gst::MessageView::{Eos, Error};
    use gstreamer as gst;

    gst::init().map_err(|e| format!("gst init failed: {e}"))?;

    let pipeline = gst::Pipeline::new();
    let make = |name: &str| -> Result<gst::Element, String> {
        gst::ElementFactory::make(name)
            .build()
            .map_err(|e| format!("create {name}: {e}"))
    };
    let filesrc = gst::ElementFactory::make("filesrc")
        .property("location", source.to_string_lossy().as_ref())
        .build()
        .map_err(|e| format!("create filesrc: {e}"))?;
    let decodebin = make("decodebin")?;
    let audioconvert = make("audioconvert")?;
    let audioresample = make("audioresample")?;
    let vorbisenc = gst::ElementFactory::make("vorbisenc")
        .property("quality", 0.4f32)
        .build()
        .map_err(|e| format!("create vorbisenc: {e}"))?;
    let oggmux = make("oggmux")?;
    let filesink = gst::ElementFactory::make("filesink")
        .property("location", dest.to_string_lossy().as_ref())
        .build()
        .map_err(|e| format!("create filesink: {e}"))?;

    let chain = [&audioconvert, &audioresample, &vorbisenc, &oggmux, &filesink];
    pipeline.add(&filesrc).map_err(|e| e.to_string())?;
    pipeline.add(&decodebin).map_err(|e| e.to_string())?;
    for el in chain {
        pipeline.add(el).map_err(|e| e.to_string())?;
    }
    filesrc.link(&decodebin).map_err(|e| e.to_string())?;
    gst::Element::link_many(chain).map_err(|e| e.to_string())?;

    // decodebin adds its source pads once typefind knows the input;
    // the audio one is linked in pad-added.
    connect_audio_pads(&decodebin, &audioconvert)?;

    pipeline
        .set_state(gst::State::Playing)
        .map_err(|e| e.to_string())?;

    let bus = pipeline
        .bus()
        .ok_or_else(|| "pipeline missing bus".to_string())?;
    let mut transcode_err: Option<AudioFileError> = None;
    let timeout = gst::ClockTime::from_mseconds(250);
    loop {
        if cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed)) {
            let _ = pipeline.set_state(gst::State::Null);
            return Err(AudioFileError::Cancelled);
        }
        let Some(msg) = bus.timed_pop(timeout) else { continue };
        if is_no_audio_message(&msg) {
            transcode_err = Some(AudioFileError::NoAudioTrack);
            break;
        }
        match msg.view() {
            Eos(..) => break,
            Error(err) => {
                transcode_err = Some(AudioFileError::Other(format!(
                    "{} ({})",
                    err.error(),
                    err.debug().unwrap_or_default()
                )));
                break;
            }
            _ => {}
        }
    }
    let _ = pipeline.set_state(gst::State::Null);
    transcode_err.map_or(Ok(()), Err)
}

/// Structure name of the application message `connect_audio_pads`
/// posts when decodebin has exposed every stream and none is audio.
const NO_AUDIO_MESSAGE: &str = "meditate-no-audio-track";

/// Link decodebin's first **audio** pad to `audioconvert` (video or
/// subtitle pads are left unlinked), and post `NO_AUDIO_MESSAGE` on
/// the bus if decodebin finishes exposing pads without an audio one.
/// Without that, a video-only file hung the transcode forever
/// (gst 1.26.2: no EOS, no error once nothing links).
pub(crate) fn connect_audio_pads(
    decodebin: &gstreamer::Element,
    audioconvert: &gstreamer::Element,
) -> Result<(), AudioFileError> {
    use gstreamer as gst;
    use gst::prelude::*;

    let sink = audioconvert
        .static_pad("sink")
        .ok_or("audioconvert missing sink pad".to_string())?;
    let sink_for_pads = sink.clone();
    decodebin.connect_pad_added(move |_, src_pad| {
        let is_audio = src_pad
            .current_caps()
            .unwrap_or_else(|| src_pad.query_caps(None))
            .structure(0)
            .is_some_and(|s| s.name().starts_with("audio/"));
        if is_audio && !sink_for_pads.is_linked() {
            let _ = src_pad.link(&sink_for_pads);
        }
    });
    decodebin.connect_no_more_pads(move |decodebin| {
        if !sink.is_linked() {
            let msg = gst::message::Application::builder(
                gst::Structure::new_empty(NO_AUDIO_MESSAGE),
            )
            .src(decodebin)
            .build();
            let _ = decodebin.post_message(msg);
        }
    });
    Ok(())
}

/// True for the message `connect_audio_pads` posts on a file
/// without an audio stream.
pub(crate) fn is_no_audio_message(msg: &gstreamer::Message) -> bool {
    match msg.view() {
        gstreamer::MessageView::Application(app) => app
            .structure()
            .is_some_and(|s| s.name() == NO_AUDIO_MESSAGE),
        _ => false,
    }
}

fn present_rename_dialog(
    anchor: &gtk::Button,
    app: &MeditateApplication,
    uuid: &str,
    current_name: &str,
    rebuilder: crate::Rebuilder,
) {
    // One name set over both categories; its own name is no clash.
    let except = uuid.to_string();
    let taken = taken_in(app, move |db, name| meditate_core::db::is_bell_sound_name_taken_from_db(db, name, &except));
    let app = app.clone();
    let uuid = uuid.to_string();
    name_dialog(anchor, &gettext("Rename Sound"), current_name, "", &gettext("Rename"), taken, move |name| {
        let renamed = app.with_db(|db| db.rename_bell_sound(&uuid, name));
        if matches!(renamed, Some(Ok(()))) {
            rebuilder.rebuild();
        }
        renamed
    });
}

fn present_delete_dialog(
    anchor: &gtk::Button,
    app: &MeditateApplication,
    uuid: &str,
    rebuilder: crate::Rebuilder,
    preview: Preview,
) {
    let dialog = adw::AlertDialog::builder()
        .heading(gettext("Delete Sound?"))
        .body(gettext("Bells that reference this sound will lose their audio."))
        .close_response("cancel")
        .default_response("cancel")
        .build();
    dialog.add_response("cancel", &gettext("Cancel"));
    dialog.add_response("delete", &gettext("Delete"));
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);

    let app = app.clone();
    let uuid = uuid.to_string();
    let anchor_for_failure = anchor.clone();
    dialog.connect_response(None, move |_, id| {
        if id != "delete" { return; }
        preview.stop_if(&uuid);
        let deleted = app.with_db(|db| db.delete_bell_sound_with_files(&uuid, &crate::sync_runner::local_sounds_dir()));
        write_ok(&anchor_for_failure, "sound.delete", deleted, Failed::Delete);
        rebuilder.rebuild();
    });

    dialog.present(Some(anchor));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inhale_chooser_notes_the_breath_sounds() {
        use meditate_core::db::Phase;
        crate::gtk_test::run(|| {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            let rows = |phase| -> Vec<(String, String)> {
                push_sounds_chooser(&nav, &app, Some(BellSlot::BoxBreathCue(phase)), None, Default::default(), |_| {});
                let rows = crate::gtk_test::widgets_in(&nav.visible_page().unwrap()).into_iter()
                    .filter_map(|w| w.downcast::<adw::ActionRow>().ok())
                    .map(|r| (r.title().to_string(), r.subtitle().map(|s| s.to_string()).unwrap_or_default()))
                    .collect();
                nav.pop();
                rows
            };
            let note = "Lasts as long as the phase".to_string();
            let inhale = rows(Phase::In);
            for name in ["Air", "Ocean", "Whisper", "Wind", "Natural"] {
                assert!(inhale.contains(&(name.to_string(), note.clone())), "{name} in {inhale:?}");
            }
            assert!(!inhale.iter().any(|(t, _)| t.starts_with("No sounds")), "{inhale:?}");
            let hold = rows(Phase::HoldIn);
            assert!(hold.iter().any(|(t, s)| t == "Woodblock" && *s != note), "{hold:?}");
            assert!(!hold.iter().any(|(t, _)| t == "Air"), "{hold:?}");
        });
    }

    /// A closed import dialog is freed with its field (#352).
    #[test]
    fn a_closed_sound_import_dialog_is_freed() {
        crate::gtk_test::run(|| {
            let (app, _window, _nav) = crate::gtk_test::chooser_host();
            crate::gtk_test::assert_dialog_freed(|anchor| {
                present_import_confirm_dialog(anchor, &app, BellSoundCategory::General, std::path::Path::new("/nonexistent/chime.ogg"), Rc::new(Box::new(|| {})));
            });
        });
    }

    /// Leaving the page frees it and every widget in it (#352), also
    /// while a preview plays (a file that isn't there: no sound).
    #[test]
    fn a_closed_sound_chooser_is_freed() {
        crate::gtk_test::run(|| {
            let (app, _window, nav) = crate::gtk_test::chooser_host();
            crate::gtk_test::assert_freed_when_popped(&nav, || {
                push_sounds_chooser(&nav, &app, None, None, Default::default(), |_| {});
                crate::gtk_test::row_button(&nav, "My Chime", crate::gtk_test::DELETE);
            });
            crate::gtk_test::assert_freed_when_popped(&nav, || {
                push_sounds_chooser(&nav, &app, None, None, Default::default(), |_| {});
                crate::gtk_test::row_button(&nav, "My Chime", crate::gtk_test::PLAY).emit_clicked();
            });
        });
    }

    /// A deleted sound's preview stops before the write, as on the
    /// phone, so it also stops when the delete fails; another sound's
    /// delete leaves it. One preview per page: a rebuild after a
    /// rename, import or delete keeps knowing what plays.
    #[test]
    fn the_sound_delete_stops_its_preview_first() {
        use crate::gtk_test::{page_anchor, respond, start_preview, PLAY};
        crate::gtk_test::run(|| {
            let (app, window, nav) = crate::gtk_test::chooser_host();
            // In the list.
            push_sounds_chooser(&nav, &app, None, None, Default::default(), |_| {});
            let playing = crate::gtk_test::delete_while_previewing(&window, &nav, "My Chime");
            assert_eq!(playing.icon_name().as_deref(), Some(PLAY));
            assert!(!crate::sound::previewing(), "stopped with its sound");
            crate::gtk_test::settle();
            nav.pop();

            // Ids no real file has.
            let (uuid, other) = ("gong-a".to_string(), "gong-b".to_string());
            for (id, name) in [(&uuid, "Gong A"), (&other, "Gong B")] {
                app.with_db(|db| db.insert_bell_sound_with_uuid(id, name, "/nonexistent/x.ogg", false, "audio/ogg", BellSoundCategory::General)).unwrap().unwrap();
            }
            let (app_for_stop, uuid_for_stop) = (app.clone(), uuid.clone());
            let (preview, stops) = crate::gtk_test::recording_preview(move || {
                app_for_stop.with_db(|db| db.list_bell_sounds().unwrap()).unwrap().iter().any(|s| s.uuid == uuid_for_stop)
            });
            let playing = start_preview(&preview, &uuid);
            for doomed in [&other, &uuid] {
                present_delete_dialog(&page_anchor(&nav), &app, doomed, crate::Rebuilder::default(), preview.clone());
                respond(&window, "delete");
                assert_eq!(*stops.borrow(), if *doomed == uuid { vec![true] } else { vec![] });
            }
            assert_eq!(playing.icon_name().as_deref(), Some(PLAY));
        });
        // One preview per page: after a rebuild (another sound's
        // delete) the page still knows what plays.
        crate::gtk_test::run(|| {
            use crate::gtk_test::{respond, row_button, DELETE};
            let (app, window, nav) = crate::gtk_test::chooser_host();
            crate::gtk_test::write_file(&crate::gtk_test::my_chime_file(&app), &crate::gtk_test::silent_wav(3));
            app.with_db(|db| db.insert_bell_sound_with_uuid("gong-b", "Gong B", "/nonexistent/x.ogg", false, "audio/ogg", BellSoundCategory::General)).unwrap().unwrap();
            push_sounds_chooser(&nav, &app, None, None, Default::default(), |_| {});
            row_button(&nav, "My Chime", PLAY).emit_clicked();
            row_button(&nav, "Gong B", DELETE).emit_clicked();
            respond(&window, "delete");
            assert!(crate::sound::previewing(), "another sound's delete leaves it");
            row_button(&nav, "My Chime", DELETE).emit_clicked();
            respond(&window, "delete");
            assert!(!crate::sound::previewing(), "the rebuilt page still stops it");
        });
    }

    #[test]
    fn a_sound_file_whose_size_cant_be_read_is_refused() {
        crate::gtk_test::run(|| {
            let gone = std::path::Path::new("/nonexistent/chime.wav");
            assert_eq!(size_refusal(gone).as_deref(), Some("Couldn't import this file. Try another audio file."), "not counted as 0 bytes");
            let small = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio_only.m4a");
            assert_eq!(size_refusal(&small), None);
        });
    }

    // mp4 import (issue #2): the transcode without a cancel, as bells
    // run it, on the same fixtures as guided.rs.
    fn bell_transcode(name: &str) -> Result<u32, AudioFileError> {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name);
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("out.ogg");
        transcode_to_ogg(&src, &dest, None)?;
        crate::guided::probe_duration_secs(&dest)
    }

    #[test]
    fn a_bell_file_without_an_extension_is_converted() {
        let dir = tempfile::tempdir().unwrap();
        let bowl = dir.path().join("bowl");
        std::fs::copy(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/audio_only.m4a"), &bowl).unwrap();
        let sounds = dir.path().join("sounds");
        let (uuid, dest, mime) = do_import_io(&bowl, &sounds).unwrap();
        assert_eq!((dest, mime), (sounds.join(format!("{uuid}.ogg")), "audio/ogg"));
        assert_eq!(crate::guided::probe_duration_secs(&sounds.join(format!("{uuid}.ogg"))), Ok(1), "a real OGG");
    }

    #[test]
    fn bell_transcode_accepts_m4a() {
        assert_eq!(bell_transcode("audio_only.m4a"), Ok(1));
    }

    #[test]
    fn bell_transcode_accepts_audio_only_mp4() {
        assert_eq!(bell_transcode("audio_only.mp4"), Ok(1));
    }

    #[test]
    fn bell_transcode_accepts_mp4_with_video_track() {
        assert_eq!(bell_transcode("video_and_audio.mp4"), Ok(1));
    }

    #[test]
    fn bell_transcode_of_video_only_mp4_is_no_audio_track() {
        // Used to hang forever — see the guided.rs twin.
        assert_eq!(
            bell_transcode("video_only.mp4"),
            Err(AudioFileError::NoAudioTrack),
        );
    }
}
