//! Guided-mode SAF file-picker bridge (Phase 6.5 GM-2).
//!
//! `NativeActivity` never delivers `onActivityResult` to native
//! code (same wall as the widget `onNewIntent`), so a tiny Kotlin
//! Activity (`MeditateFilePickerActivity`) runs
//! `ACTION_OPEN_DOCUMENT`, copies the pick into app storage,
//! probes its duration, and writes a drop-file the Rust tick loop
//! polls — exactly the channel the widget launch uses.
//!
//! Same app-classloader JNI escape hatch as `widget.rs` /
//! `audio.rs`. `#[cfg(target_os = "android")]`-gated.

#![cfg(target_os = "android")]

use android_activity::AndroidApp;
use jni::objects::JObject;

const PICKER_CLASS_DOTTED: &str =
    "io.github.janekbt.Meditate.MeditateGuidedPicker";
const PLAYER_CLASS_DOTTED: &str =
    "io.github.janekbt.Meditate.MeditateGuided";
const IMPORT_CLASS_DOTTED: &str =
    "io.github.janekbt.Meditate.MeditateGuidedImport";
const LOCAL_CLASS_DOTTED: &str =
    "io.github.janekbt.Meditate.MeditateLocalFolder";
const EVENTS_CLASS_DOTTED: &str =
    "io.github.janekbt.Meditate.MeditateEvents";
/// The chosen tree's address, from MeditateFilePickerActivity's
/// "folder" route.
const LOCAL_PICK_FILENAME: &str = "local_folder_pick";
/// Drop-file the picker Activity writes: absolute path / display
/// name / duration in whole seconds / optional no-audio marker —
/// parsed by `meditate_core::sound::parse_pick`.
const PICK_FILENAME: &str = "guided_pick";
/// Same format, written when the picker was opened with
/// target="bell" (BI custom-sound import) — separate file so the
/// two import flows can't consume each other's picks.
const SOUND_PICK_FILENAME: &str = "sound_pick";
/// Written by the export CREATE_DOCUMENT flow: "ok" / "err:<msg>".
const EXPORT_RESULT_FILENAME: &str = "export_result";
/// Written by the CSV-import OPEN_DOCUMENT flow:
/// "<path>\n<kind>" with kind = meditate | insight.
const CSV_PICK_FILENAME: &str = "csv_pick";

/// Launch the system audio picker (fire-and-forget). The result
/// arrives asynchronously via the drop-file; poll
/// `take_pending_pick`. Best-effort: a JNI hiccup is logged, the
/// Guided row just stays unset.
pub fn open_picker(app: &AndroidApp) {
    if let Err(e) = invoke_open(
        app,
        "guided",
        meditate_core::sound::ANDROID_PICKER_MIME_TYPES,
    ) {
        meditate_core::log(
            "guided",
            &format!("open_picker FAILED: {e:?}"),
        );
    }
}

/// Same picker, bell-import route: the transient copy lands in
/// `sounds/` and the result in the `sound_pick` drop-file (BI).
pub fn open_sound_picker(app: &AndroidApp) {
    if let Err(e) = invoke_open(
        app,
        "bell",
        meditate_core::sound::ANDROID_PICKER_MIME_TYPES,
    ) {
        meditate_core::log(
            "guided",
            &format!("open_sound_picker FAILED: {e:?}"),
        );
    }
}

/// Bell-import twin of `take_pending_pick` — reads + removes the
/// `sound_pick` drop-file.
pub fn take_pending_sound_pick(app: &AndroidApp) -> Option<PickResult> {
    take_pick_file(app, SOUND_PICK_FILENAME)
}

/// Take the pending pick and delete the drop-file (single
/// consumption, so the tick poll doesn't re-apply it). `None`
/// when nothing is pending / the file is malformed / blank path;
/// `Some(Err(NoAudioTrack))` when the picked file has no audio.
pub fn take_pending_pick(app: &AndroidApp) -> Option<PickResult> {
    take_pick_file(app, PICK_FILENAME)
}

pub type PickResult = Result<
    meditate_core::sound::PickedFile,
    meditate_core::sound::AudioFileError,
>;

fn take_pick_file(app: &AndroidApp, filename: &str) -> Option<PickResult> {
    meditate_core::sound::parse_pick(&crate::drop_file::take(app, filename)?)
}

/// CSV-import picker route (DP): target "import-meditate",
/// "import-insight" or "import-meditation-assistant"; the landed copy arrives via `take_csv_pick`.
pub fn open_picker_for_csv(app: &AndroidApp, target: &str) {
    if let Err(e) = invoke_open(app, target, &[]) {
        meditate_core::log(
            "data.import",
            &format!("open_picker_for_csv FAILED: {e:?}"),
        );
    }
}

/// Launch the export CREATE_DOCUMENT flow (DP): the CSV is
/// pre-written to `src_path`; the Activity copies it to the pick
/// and reports via `take_export_result`. `false` when the dialog
/// couldn't be launched.
pub fn open_export(app: &AndroidApp, src_path: &str, suggested: &str) -> bool {
    match invoke_open_export(app, src_path, suggested) {
        Ok(()) => true,
        Err(e) => {
            meditate_core::log("data.export", &format!("open_export FAILED: {e:?}"));
            false
        }
    }
}

/// Take the export outcome (single consumption).
pub fn take_export_result(
    app: &AndroidApp,
) -> Option<Result<(), String>> {
    let raw = crate::drop_file::take(app, EXPORT_RESULT_FILENAME)?;
    let trimmed = raw.trim();
    if trimmed == "ok" {
        Some(Ok(()))
    } else {
        Some(Err(trimmed
            .strip_prefix("err:")
            .unwrap_or(trimmed)
            .to_string()))
    }
}

/// Take a landed CSV import pick: `Ok((abs path, kind))` with kind
/// "meditate" | "insight" | "meditation-assistant", or `Err(message)` when the copy into app
/// storage failed (see `app::parse_csv_pick`). Single consumption.
pub fn take_csv_pick(app: &AndroidApp) -> Option<Result<(String, String), String>> {
    crate::app::parse_csv_pick(&crate::drop_file::take(app, CSV_PICK_FILENAME)?)
}

fn invoke_open_export(
    app: &AndroidApp,
    src_path: &str,
    suggested: &str,
) -> Result<(), jni::errors::Error> {
    crate::jni_call::with_env(app, |env, activity| {
        let jsrc = env.new_string(src_path)?;
        let jname = env.new_string(suggested)?;
        let class = crate::jni_call::load_class(env, activity, PICKER_CLASS_DOTTED)?;
        env.call_static_method(
            class,
            "openExport",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V",
            &[activity.into(), (&jsrc).into(), (&jname).into()],
        )?;
        Ok(())
    })
}

fn invoke_open(
    app: &AndroidApp,
    target: &str,
    mime_types: &[&str],
) -> Result<(), jni::errors::Error> {
    crate::jni_call::with_env(app, |env, activity| {
        let jtarget = env.new_string(target)?;
        let jmimes = env.new_object_array(
            i32::try_from(mime_types.len()).unwrap_or(0),
            "java/lang/String",
            JObject::null(),
        )?;
        for (i, m) in mime_types.iter().enumerate() {
            let jm = env.new_string(m)?;
            env.set_object_array_element(
                &jmimes,
                i32::try_from(i).unwrap_or(0),
                jm,
            )?;
        }
        let class = crate::jni_call::load_class(env, activity, PICKER_CLASS_DOTTED)?;
        env.call_static_method(
            class,
            "openFor",
            "(Landroid/content/Context;Ljava/lang/String;[Ljava/lang/String;)V",
            &[activity.into(), (&jtarget).into(), (&jmimes).into()],
        )?;
        Ok(())
    })
}

// ── Guided audio playback (MeditateGuided) ──────────────────────────

thread_local! {
    /// The one guided player's current playback (`app::GuidedPlayer`).
    static PLAYER: std::cell::RefCell<crate::app::GuidedPlayer> = std::cell::RefCell::default();
}

/// Open `path` and play it once it is ready; a session's track
/// (`session`) or a preview. A Local Folder file opens by `local`: its
/// folder and the document the last walk found it as. Supersedes any
/// prior playback. False when it couldn't start (the audio refused, a
/// JNI failure); otherwise `on_event` says how it went.
pub fn play(app: &AndroidApp, path: &str, local: Option<(&str, &str)>, session: bool) -> bool {
    let n = PLAYER.with_borrow_mut(|p| p.open(session, path));
    let started = match local {
        Some((tree, doc)) => invoke_play(app, doc, Some(tree), n),
        None => invoke_play(app, path, None, n),
    };
    if !matches!(started, Ok(true)) {
        meditate_core::log("guided", &format!("play FAILED: {path} {started:?}"));
        PLAYER.with_borrow_mut(crate::app::GuidedPlayer::stop);
        return false;
    }
    true
}

/// The file a waiting session start opens.
pub fn opening_session() -> Option<String> {
    PLAYER.with_borrow(|p| p.opening_session().map(str::to_string))
}

/// What a player event means for the current playback.
pub fn on_event(event: &crate::app::Event) -> crate::app::PlayerAction {
    PLAYER.with_borrow_mut(|p| p.on_event(event))
}

/// Pause / resume / stop the guided track in step with the
/// session's pause/resume/stop. `stop` releases the player, and
/// nothing of the stopped playback counts any more.
pub fn pause(app: &AndroidApp) {
    if let Err(e) = invoke_player_noarg(app, "pauseAudio") {
        meditate_core::log("guided", &format!("pauseAudio FAILED: {e:?}"));
    }
}
pub fn resume(app: &AndroidApp) {
    if let Err(e) = invoke_player_noarg(app, "resumeAudio") {
        meditate_core::log("guided", &format!("resumeAudio FAILED: {e:?}"));
    }
}
pub fn stop(app: &AndroidApp) {
    PLAYER.with_borrow_mut(crate::app::GuidedPlayer::stop);
    if let Err(e) = invoke_player_noarg(app, "stopAudio") {
        meditate_core::log("guided", &format!("stopAudio FAILED: {e:?}"));
    }
}

/// Every signal the Kotlin side posted since the last tick
/// (MeditateEvents), oldest first.
pub fn take_events(app: &AndroidApp) -> Vec<crate::app::Event> {
    let taken = crate::jni_call::with_env(app, |env, activity| {
        let class = crate::jni_call::load_class(env, activity, EVENTS_CLASS_DOTTED)?;
        let text = env.call_static_method(class, "take", "()Ljava/lang/String;", &[])?.l()?;
        let text: String = env.get_string(&jni::objects::JString::from(text))?.into();
        Ok(text)
    });
    match taken {
        Ok(text) => crate::app::parse_events(&text),
        Err(e) => {
            meditate_core::log("guided", &format!("take events FAILED: {e:?}"));
            Vec::new()
        }
    }
}

// ── Guided import transcode (MeditateGuidedImport) ──────────────────

/// Kick off the background transcode (or wav/ogg passthrough copy)
/// of `src` → `dest` (`<data>/meditate/guided/<uuid>.ogg`). The
/// result comes as an `ImportResult` event with dest's stem.
/// `false` when the worker never started. Mirrors GTK's
/// `spawn_blocking(do_import_io)`.
pub fn start_import(
    app: &AndroidApp,
    src: &str,
    dest: &str,
    duration_secs: u32,
) -> bool {
    match invoke_import(app, src, dest, duration_secs) {
        Ok(()) => true,
        Err(e) => {
            meditate_core::log("guided", &format!("start_import FAILED: {e:?}"));
            false
        }
    }
}

/// Current transcode percent (0–99) of import `uuid`, or `None`
/// before the worker reports one.
pub fn import_progress(app: &AndroidApp, uuid: &str) -> Option<u8> {
    let percent = crate::jni_call::with_env(app, |env, activity| {
        let juuid = env.new_string(uuid)?;
        let class = crate::jni_call::load_class(env, activity, EVENTS_CLASS_DOTTED)?;
        env.call_static_method(class, "progress", "(Ljava/lang/String;)I", &[(&juuid).into()])?.i()
    });
    percent.ok().and_then(|p| u8::try_from(p).ok()).map(|p| p.min(100))
}

/// Ask the worker of import `uuid` to abort; it deletes the partial
/// dest and reports nothing. Mirrors GTK's `cancel.store(true)`.
pub fn request_import_cancel(app: &AndroidApp, uuid: &str) {
    let cancelled = crate::jni_call::with_env(app, |env, activity| {
        let juuid = env.new_string(uuid)?;
        let class = crate::jni_call::load_class(env, activity, EVENTS_CLASS_DOTTED)?;
        env.call_static_method(class, "cancel", "(Ljava/lang/String;)V", &[(&juuid).into()])?;
        Ok(())
    });
    if let Err(e) = cancelled {
        meditate_core::log("guided", &format!("import cancel FAILED: {e:?}"));
    }
}

fn invoke_import(
    app: &AndroidApp,
    src: &str,
    dest: &str,
    duration_secs: u32,
) -> Result<(), jni::errors::Error> {
    crate::jni_call::with_env(app, |env, activity| {
        let jsrc = env.new_string(src)?;
        let jdest = env.new_string(dest)?;
        let class = crate::jni_call::load_class(env, activity, IMPORT_CLASS_DOTTED)?;
        env.call_static_method(
            class,
            "startImport",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;J)V",
            &[
                activity.into(),
                (&jsrc).into(),
                (&jdest).into(),
                jni::objects::JValue::Long(i64::from(duration_secs)),
            ],
        )?;
        Ok(())
    })
}

fn invoke_play(
    app: &AndroidApp,
    path: &str,
    tree: Option<&str>,
    n: u64,
) -> Result<bool, jni::errors::Error> {
    crate::jni_call::with_env(app, |env, activity| {
        let jpath = env.new_string(path)?;
        let jtree = match tree {
            Some(tree) => JObject::from(env.new_string(tree)?),
            None => JObject::null(),
        };
        let class = crate::jni_call::load_class(env, activity, PLAYER_CLASS_DOTTED)?;
        let started = env.call_static_method(
            class,
            "startAudio",
            "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;J)Z",
            &[activity.into(), (&jpath).into(), (&jtree).into(), jni::objects::JValue::Long(n as i64)],
        )?;
        started.z()
    })
}

fn invoke_player_noarg(
    app: &AndroidApp,
    method: &str,
) -> Result<(), jni::errors::Error> {
    crate::jni_call::with_env(app, |env, activity| {
        let class = crate::jni_call::load_class(env, activity, PLAYER_CLASS_DOTTED)?;
        env.call_static_method(
            class,
            method,
            "(Landroid/content/Context;)V",
            &[activity.into()],
        )?;
        Ok(())
    })
}

// ── Guided Local Folder (MeditateLocalFolder) ───────────────────────

/// Open the system folder picker; the chosen folder's address
/// arrives through `take_folder_pick`. `false` when it couldn't open.
pub fn open_folder_picker(app: &AndroidApp) -> bool {
    let opened = invoke_open(app, "folder", &[]);
    if let Err(e) = &opened {
        meditate_core::log("guided", &format!("open_folder_picker FAILED: {e:?}"));
    }
    opened.is_ok()
}

pub fn take_folder_pick(app: &AndroidApp) -> Option<String> {
    crate::drop_file::take_line(app, LOCAL_PICK_FILENAME)
}

/// Walk `tree` on a worker thread; the result comes as a `Scan`
/// event. `false` when the walk never started.
pub fn start_local_scan(app: &AndroidApp, tree: &str) -> bool {
    let started = crate::jni_call::with_env(app, |env, activity| {
        let jtree = env.new_string(tree)?;
        let class = crate::jni_call::load_class(env, activity, LOCAL_CLASS_DOTTED)?;
        env.call_static_method(
            class,
            "scan",
            "(Landroid/content/Context;Ljava/lang/String;)V",
            &[activity.into(), (&jtree).into()],
        )?;
        Ok(())
    });
    if let Err(e) = &started {
        meditate_core::log("guided", &format!("start_local_scan FAILED: {e:?}"));
    }
    started.is_ok()
}

/// Read the lengths of `files` (id, document under `tree`) on a worker
/// thread; each result comes as a `Length` event. `false` when the
/// worker never started.
pub fn read_local_lengths(app: &AndroidApp, tree: &str, files: &[(i64, String)]) -> bool {
    let started = crate::jni_call::with_env(app, |env, activity| {
        let jtree = env.new_string(tree)?;
        let len = i32::try_from(files.len()).unwrap_or(0);
        let jids = env.new_long_array(len)?;
        let ids: Vec<i64> = files.iter().map(|(id, _)| *id).collect();
        env.set_long_array_region(&jids, 0, &ids)?;
        let jdocs = env.new_object_array(len, "java/lang/String", JObject::null())?;
        for (i, (_, doc)) in files.iter().enumerate() {
            let jdoc = env.new_string(doc)?;
            env.set_object_array_element(&jdocs, i32::try_from(i).unwrap_or(0), jdoc)?;
        }
        let class = crate::jni_call::load_class(env, activity, LOCAL_CLASS_DOTTED)?;
        env.call_static_method(
            class,
            "readLengths",
            "(Landroid/content/Context;Ljava/lang/String;[J[Ljava/lang/String;)V",
            &[activity.into(), (&jtree).into(), (&jids).into(), (&jdocs).into()],
        )?;
        Ok(())
    });
    if let Err(e) = &started {
        meditate_core::log("guided", &format!("read_local_lengths FAILED: {e:?}"));
    }
    started.is_ok()
}
