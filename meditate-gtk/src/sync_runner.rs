//! One sync attempt: core's runner (`meditate_core::sync::runner`)
//! with this app's keyring and folders. Synchronous — meant to be
//! called from a worker thread (see `application::trigger_sync`).

use std::path::Path;

use meditate_core::sync::runner::{run_attempt, RunError};
use meditate_core::sync::SyncStats;

/// Run one pass of a sync against the database at `db_path`
/// (`new_sync`: core's, kept across the passes of one drain); the
/// outcome lands in `sync_state` for the status indicator, and
/// `changed` gets the screens each try changed.
pub fn run_sync_attempt(
    db_path: &Path,
    new_sync: &mut bool,
    changed: impl FnMut(meditate_core::db::Refresh),
) -> Result<SyncStats, RunError> {
    run_attempt(db_path, local_sounds_dir(), local_guided_dir(), new_sync, |url, username| {
        crate::keychain::read_password(url, username).map_err(|e| e.to_string())
    }, changed)
}

/// Canonical local directory for custom-imported bell-sound audio
/// files. Used by both the import flow (B.5) and the orchestrator's
/// sync push/pull paths.
pub fn local_sounds_dir() -> std::path::PathBuf {
    crate::data_dir().join("sounds")
}

/// Canonical local directory for imported guided-meditation OGG
/// files. Used by the guided import flow and the orchestrator's
/// sync push/pull paths.
pub fn local_guided_dir() -> std::path::PathBuf {
    crate::data_dir().join("guided")
}

#[cfg(test)]
mod tests {
    use crate::test_src::source;
    /// A file the server refused shows by name in the status, and
    /// Sync Now sends it again: automatic syncs skip it.
    #[test]
    fn refused_uploads_show_by_name_and_retry_sends_them_again() {
        use meditate_core::sync::indicator::{NotSynced, SyncIndicatorState};
        use meditate_core::sync::uploads::SyncRefusal as R;
        let line = |reason| crate::window::not_synced_line(&NotSynced { name: "Rain.ogg".into(), reason });
        assert_eq!(line(R::TooLargeToSync), "Rain.ogg: too large to sync");
        assert_eq!(line(R::TooLargeForServer), "Rain.ogg: too large for the server");
        assert_eq!(line(R::ServerFull), "Rain.ogg: the server is full");
        assert_eq!(line(R::TooLargeToDownload), "Rain.ogg: too large to download");
        assert_eq!(line(R::Unreadable), "Rain.ogg: can't be read on this device");
        assert_eq!(line(R::NotSaved), "Rain.ogg: couldn't be saved on this device");
        assert_eq!(line(R::Refused(403)), "Rain.ogg: refused by the server (403)");
        assert_eq!(crate::window::status_title(&SyncIndicatorState::NotSynced(Vec::new())), "Some files weren't synced");
        let src = source("src/window/imp.rs");
        assert!(src.contains("SyncIndicatorState::NotSynced(files) => files.iter().map(not_synced_line)"), "the status lists them");
        assert!(src.contains(
            "StatusButton::SyncNow => {\n                            \
             let cleared = app.with_db(meditate_core::sync::indicator::sync_now);\n                            \
             crate::db::write_ok(&obj, \"sync.retry\", cleared, crate::db::Failed::Save);\n                            \
             app.trigger_sync();"
        ));
    }

    /// A sync that never started for want of a password showed as
    /// healthy. The status says so; its only button opens the settings.
    #[test]
    fn a_missing_password_shows_in_the_status() {
        use meditate_core::sync::indicator::SyncIndicatorState;
        assert_eq!(crate::window::status_title(&SyncIndicatorState::NeedsPassword), "No password saved");
        assert!(source("src/window/imp.rs").contains("SyncIndicatorState::NeedsPassword => gettext(\"No password saved\"),"), "translated");
    }

    /// Save kept an empty password field even with nothing stored for a
    /// changed URL, and Test sent the password over http. Both now run
    /// the same checks, so every error has its toast.
    #[test]
    fn save_and_test_check_the_password_and_https_alike() {
        let src = source("src/preferences.rs");
        assert!(!src.contains("unreachable!("));
        // One mapping, used by both.
        for text in ["URL must start with https://", "Enter a password", "Keyring read failed"] {
            assert_eq!(src.matches(&format!("gettext(\"{text}\")")).count(), 1, "{text}");
        }
        assert_eq!(src.matches(".map_err(settings_error_text)").count(), 2, "Test and Save");
    }
}
