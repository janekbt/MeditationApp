//! Drop files: how another activity or receiver hands a result (a
//! pick, an export or CSV result, a widget tap) to the tick loop; they
//! survive the process. Kotlin writes them atomically
//! (MeditateDropFile.kt); the Rust side reads and removes them here,
//! once. Signals that mean nothing after the process are events
//! (`guided::take_events`).

#![cfg(target_os = "android")]

use android_activity::AndroidApp;

/// `<internal data>/meditate`: the database, the sounds, the guided
/// files and the drop files.
pub fn meditate_dir(app: &AndroidApp) -> Option<std::path::PathBuf> {
    Some(app.internal_data_path()?.join("meditate"))
}

/// Read `<data>/meditate/<name>` and remove it. Removed even when the
/// caller then fails to parse it, so a bad file can't repeat every
/// tick. `None` when nothing is pending.
pub fn take(app: &AndroidApp, name: &str) -> Option<String> {
    let path = meditate_dir(app)?.join(name);
    let raw = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    Some(raw)
}

/// `take`, trimmed; `None` when it held nothing but blanks.
pub fn take_line(app: &AndroidApp, name: &str) -> Option<String> {
    Some(take(app, name)?.trim().to_string()).filter(|line| !line.is_empty())
}
