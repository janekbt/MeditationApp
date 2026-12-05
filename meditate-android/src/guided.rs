//! Guided-mode SAF file-picker bridge (Phase 6.5 GM-2).
//!
//! `NativeActivity` never delivers `onActivityResult` to native
//! code (same wall as the widget `onNewIntent`), so a tiny Kotlin
//! Activity (`MeditateFilePickerActivity`) runs
//! `ACTION_OPEN_DOCUMENT`, copies the pick into app storage,
//! probes its duration, and writes a drop-file the Rust tick loop
//! polls — exactly the channel the widget launch uses.
//!

#![cfg(target_os = "android")]

use android_activity::AndroidApp;

use crate::jni_call::{call, Arg};
use crate::kotlin;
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
    open_for(app, "guided", meditate_core::sound::ANDROID_PICKER_MIME_TYPES);
}

/// Same picker, bell-import route: the transient copy lands in
/// `sounds/` and the result in the `sound_pick` drop-file (BI).
pub fn open_sound_picker(app: &AndroidApp) {
    open_for(app, "bell", meditate_core::sound::ANDROID_PICKER_MIME_TYPES);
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
    open_for(app, target, &[]);
}

/// Open the picker activity for `target`; false (logged) when it
/// couldn't be launched.
fn open_for(app: &AndroidApp, target: &str, mime_types: &[&str]) -> bool {
    call::<()>(app, &kotlin::OPEN_FOR, &[Arg::Ctx, Arg::Str(target), Arg::Strs(mime_types)]).is_some()
}

/// Launch the export CREATE_DOCUMENT flow (DP): the CSV is
/// pre-written to `src_path`; the Activity copies it to the pick
/// and reports via `take_export_result`. `false` when the dialog
/// couldn't be launched.
pub fn open_export(app: &AndroidApp, src_path: &str, suggested: &str) -> bool {
    call::<()>(app, &kotlin::OPEN_EXPORT, &[Arg::Ctx, Arg::Str(src_path), Arg::Str(suggested)]).is_some()
}

/// Take the export outcome (single consumption).
pub fn take_export_result(app: &AndroidApp) -> Option<Result<(), meditate_core::sound::AudioFileError>> {
    Some(meditate_core::sound::parse_import_result(&crate::drop_file::take(app, EXPORT_RESULT_FILENAME)?))
}

/// Take a landed CSV import pick: `Ok((abs path, kind))` with kind
/// "meditate" | "insight" | "meditation-assistant", or `Err(message)` when the copy into app
/// storage failed (see `app::parse_csv_pick`). Single consumption.
pub fn take_csv_pick(app: &AndroidApp) -> Option<Result<(String, String), String>> {
    crate::app::parse_csv_pick(&crate::drop_file::take(app, CSV_PICK_FILENAME)?)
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
    let (what, tree) = match local {
        Some((tree, doc)) => (doc, Some(tree)),
        None => (path, None),
    };
    let started = call::<bool>(app, &kotlin::START_AUDIO, &[Arg::Ctx, Arg::Str(what), Arg::OptStr(tree), Arg::Long(n as i64)]);
    if started != Some(true) {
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
    call::<()>(app, &kotlin::PAUSE_AUDIO, &[]);
}
pub fn resume(app: &AndroidApp) {
    call::<()>(app, &kotlin::RESUME_AUDIO, &[Arg::Ctx]);
}
pub fn stop(app: &AndroidApp) {
    PLAYER.with_borrow_mut(crate::app::GuidedPlayer::stop);
    call::<()>(app, &kotlin::STOP_AUDIO, &[Arg::Ctx]);
}

/// Every signal the Kotlin side posted since the last tick
/// (MeditateEvents), oldest first.
pub fn take_events(app: &AndroidApp) -> Vec<crate::app::Event> {
    crate::jni_call::call_str(app, &kotlin::TAKE_EVENTS, &[]).map_or_else(Vec::new, |text| crate::app::parse_events(&text))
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
    let args = [Arg::Str(src), Arg::Str(dest), Arg::Long(i64::from(duration_secs))];
    call::<()>(app, &kotlin::START_IMPORT, &args).is_some()
}

/// Current transcode percent (0–99) of import `uuid`, or `None`
/// before the worker reports one.
pub fn import_progress(app: &AndroidApp, uuid: &str) -> Option<u8> {
    let percent: i32 = call(app, &kotlin::IMPORT_PROGRESS, &[Arg::Str(uuid)])?;
    u8::try_from(percent).ok().map(|p| p.min(100))
}

/// Ask the worker of import `uuid` to abort; it deletes the partial
/// dest and reports nothing. Mirrors GTK's `cancel.store(true)`.
pub fn request_import_cancel(app: &AndroidApp, uuid: &str) {
    call::<()>(app, &kotlin::IMPORT_CANCEL, &[Arg::Str(uuid)]);
}

// ── Guided Local Folder (MeditateLocalFolder) ───────────────────────

/// Open the system folder picker; the chosen folder's address
/// arrives through `take_folder_pick`. `false` when it couldn't open.
pub fn open_folder_picker(app: &AndroidApp) -> bool {
    open_for(app, "folder", &[])
}

pub fn take_folder_pick(app: &AndroidApp) -> Option<String> {
    crate::drop_file::take_line(app, LOCAL_PICK_FILENAME)
}

/// Walk `tree` on a worker thread; the result comes as a `Scan`
/// event. `false` when the walk never started.
pub fn start_local_scan(app: &AndroidApp, tree: &str) -> bool {
    call::<()>(app, &kotlin::SCAN, &[Arg::Ctx, Arg::Str(tree)]).is_some()
}

/// Read the lengths of `files` (id, document under `tree`) on a worker
/// thread; each result comes as a `Length` event. `false` when the
/// worker never started.
pub fn read_local_lengths(app: &AndroidApp, tree: &str, files: &[(i64, String)]) -> bool {
    let ids: Vec<i64> = files.iter().map(|(id, _)| *id).collect();
    let docs: Vec<&str> = files.iter().map(|(_, doc)| doc.as_str()).collect();
    call::<()>(app, &kotlin::READ_LENGTHS, &[Arg::Ctx, Arg::Str(tree), Arg::Longs(&ids), Arg::Strs(&docs)]).is_some()
}
