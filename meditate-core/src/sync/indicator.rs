//! Headerbar sync-status indicator: state derivation, the action a
//! tap triggers and the status panel's buttons. The visual rendering
//! (icon, CSS class, the panel's text) stays shell-side; this module
//! owns the rules, from the persisted sync facts and whether a sync
//! is in flight, so both apps behave alike.

/// What the headerbar sync-status indicator should display right
/// now. The shell maps each variant to its icon / css class /
/// tooltip; the typed enum makes the dispatch exhaustive and lets
/// the click-handler dispatch off the same value rather than
/// re-deriving from raw DB reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncIndicatorState {
    /// No Nextcloud account configured — hide the button entirely.
    /// Nothing for the user to see or click on.
    Hidden,
    /// A sync is currently running. Show the animated spinner.
    Syncing,
    /// Last sync attempt failed. `reason` is what the status names,
    /// `None` for an error stored before reasons existed; `data_lost`
    /// is true when the orchestrator reported the remote-data-lost
    /// variant (i.e. the WebDAV root is missing the events tree we
    /// expect).
    Error {
        reason: Option<SyncFailureKey>,
        data_lost: bool,
    },
    /// At least one sync succeeded. `ts` is the Unix timestamp of
    /// the last success — fed to `synced_ago_key` for the tooltip.
    OkWithTs(i64),
    /// Account configured, but no sync has completed yet: neutral
    /// sync arrows, so there is no blank between saving the account
    /// and the first sync.
    OkNoTs,
    /// Sync works, but these audio files weren't synced (not uploaded,
    /// or too large to download); automatic syncs skip them until the
    /// user taps Sync Now.
    NotSynced(Vec<NotSynced>),
    /// No password is stored for the account, so no sync can start.
    NeedsPassword,
}

/// An audio file that wasn't synced, by its current name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotSynced {
    pub name: String,
    pub reason: crate::sync::uploads::SyncRefusal,
}

/// Why the last sync failed, as the status names it. Each app
/// translates it; the English detail stays in the diagnostics log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SyncFailureKey {
    Network,
    Unauthorized,
    /// The server's HTTP status; `None` only in errors stored by 26.11.
    Server(Option<u16>),
    /// A redirect: usually a wrong address or http for https.
    Redirected,
    UnreadableReply,
    LocalDatabase,
    /// A folder or file on this device couldn't be written (a full disk).
    LocalFile,
    /// The connection test's 404: the address isn't a WebDAV folder.
    NotWebDavRoot,
    Keyring,
    /// No keyring to keep the password safe (Linux only).
    NoKeyring,
}

/// The one map from a server error to the reason the status and the
/// connection test name.
impl From<&crate::sync::WebDavError> for SyncFailureKey {
    fn from(e: &crate::sync::WebDavError) -> Self {
        use crate::sync::WebDavError as W;
        match e {
            W::Network(_) => Self::Network,
            W::Unauthorized => Self::Unauthorized,
            // A missing folder lists as empty; a 404 here is a file's.
            W::NotFound | W::RateLimited { .. } | W::Server { .. } => Self::Server(e.status()),
            W::Redirected => Self::Redirected,
            W::MalformedResponse { .. } | W::ResponseTooLarge { .. } => Self::UnreadableReply,
        }
    }
}

/// What a tap on the sync-status button does: the recovery dialog
/// after a wiped server, else the status panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncIndicatorAction {
    /// Remote-data-lost variant — the WebDAV root was wiped. Send
    /// the user to the recovery dialog where they can pick push-
    /// local or wipe-local-and-pull.
    OpenRecovery,
    /// Show the status panel with `status_buttons`.
    ShowStatus,
}

/// A button on the status panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusButton {
    /// Preferences on the sync page.
    Preferences,
    /// Release the parked uploads the status lists (`sync_now`), then sync.
    SyncNow,
    /// Preferences on the sync page, to enter the password.
    EnterPassword,
}

/// The indicator's state from the database and whether a sync runs:
/// one read of the sync state, then the parked files only when the
/// last sync was good. A failed read shows as no account: the
/// indicator is observability, never a reason to fail.
pub fn state_from_db(db: &crate::db::Database, is_syncing: bool) -> SyncIndicatorState {
    use crate::sync::settings::{self, LastFailure};
    let [url, username, ts, error, kind] = db
        .sync_states([settings::KEY_URL, settings::KEY_USERNAME, settings::KEY_LAST_SYNC_UNIX_TS, settings::KEY_LAST_SYNC_ERROR, settings::KEY_LAST_SYNC_ERROR_KIND])
        .unwrap_or_default();
    if settings::account(url, username).is_none() {
        return SyncIndicatorState::Hidden;
    }
    // The spinner shows what happens now, not the last pass.
    if is_syncing {
        return SyncIndicatorState::Syncing;
    }
    match settings::failure(&error, &kind) {
        Some(LastFailure::PasswordMissing) => return SyncIndicatorState::NeedsPassword,
        Some(LastFailure::RemoteDataLost) => return SyncIndicatorState::Error { reason: None, data_lost: true },
        Some(LastFailure::Reason(reason)) => return SyncIndicatorState::Error { reason, data_lost: false },
        None => {}
    }
    let files = not_synced(db);
    if !files.is_empty() {
        return SyncIndicatorState::NotSynced(files);
    }
    ts.parse().map_or(SyncIndicatorState::OkNoTs, SyncIndicatorState::OkWithTs)
}

/// The parked files whose row is still here, by their name now.
fn not_synced(db: &crate::db::Database) -> Vec<NotSynced> {
    crate::sync::uploads::listed(db)
        .unwrap_or_else(|e| {
            crate::diag::log("sync.status", &format!("parked files unreadable: {e:?}"));
            Vec::new()
        })
        .into_iter()
        .map(|(_, name, reason)| NotSynced { name, reason })
        .collect()
}

/// Sync Now's release: the parked files the status lists go up again.
/// It lists them only after a good sync (`uploads::listed` says which).
/// One transaction, every read checked, so a failure says so.
pub fn sync_now(db: &crate::db::Database) -> crate::db::Result<()> {
    let tx = db.tx()?;
    if crate::sync::settings::last_failure(db)?.is_none() {
        for (uuid, ..) in crate::sync::uploads::listed(db)? {
            crate::sync::uploads::release(db, &uuid)?;
        }
    }
    tx.commit()
}

/// Click-action dispatch. Errors with the data-lost flag route to
/// recovery; everything else shows the status.
pub fn action_for(state: &SyncIndicatorState) -> SyncIndicatorAction {
    match state {
        SyncIndicatorState::Error { data_lost: true, .. } => SyncIndicatorAction::OpenRecovery,
        _ => SyncIndicatorAction::ShowStatus,
    }
}

/// The status panel's buttons. Empty where no panel shows (no account,
/// a wiped server): an open panel closes.
pub fn status_buttons(state: &SyncIndicatorState) -> &'static [StatusButton] {
    use StatusButton::*;
    match state {
        SyncIndicatorState::Hidden | SyncIndicatorState::Error { data_lost: true, .. } => &[],
        SyncIndicatorState::Syncing => &[Preferences],
        SyncIndicatorState::NeedsPassword => &[EnterPassword],
        SyncIndicatorState::Error { .. }
        | SyncIndicatorState::NotSynced(_)
        | SyncIndicatorState::OkWithTs(_)
        | SyncIndicatorState::OkNoTs => &[Preferences, SyncNow],
    }
}

/// What the sync symbol shows; each app draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncTone {
    Hidden,
    /// A sync runs: the spinner.
    Busy,
    Warning,
    /// The last sync succeeded: the check.
    Success,
    /// Set up, no sync finished yet: neutral sync arrows, no check.
    Waiting,
}

impl SyncIndicatorState {
    pub fn tone(&self) -> SyncTone {
        match self {
            Self::Hidden => SyncTone::Hidden,
            Self::Syncing => SyncTone::Busy,
            Self::Error { .. } | Self::NotSynced(_) | Self::NeedsPassword => SyncTone::Warning,
            Self::OkWithTs(_) => SyncTone::Success,
            Self::OkNoTs => SyncTone::Waiting,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sync_symbol_claims_success_only_after_a_sync() {
        use SyncIndicatorState as S;
        let refusal = crate::sync::uploads::SyncRefusal::ServerFull;
        for (state, tone) in [
            (S::Hidden, SyncTone::Hidden),
            (S::Syncing, SyncTone::Busy),
            (S::Error { reason: None, data_lost: false }, SyncTone::Warning),
            (S::NotSynced(vec![NotSynced { name: "a.ogg".into(), reason: refusal }]), SyncTone::Warning),
            (S::NeedsPassword, SyncTone::Warning),
            (S::OkWithTs(1), SyncTone::Success),
            (S::OkNoTs, SyncTone::Waiting),
        ] {
            assert_eq!(state.tone(), tone, "{state:?}");
        }
    }

    #[test]
    fn refused_uploads_show_by_name_until_retried() {
        // Skipping a refused file kept the status green while the file
        // was missing on every other device.
        use crate::sync::{settings, uploads::{self, SyncRefusal}};
        let db = crate::db::Database::open_in_memory().unwrap();
        settings::set_nextcloud_account(&db, "https://cloud.example", "me").unwrap();
        let guide = "5d4c3b2a-1f0e-4d9c-8b7a-6f5e4d3c2b1a";
        db.insert_guided_file_with_uuid(guide, "Body scan", "/x/b.ogg", 600, false).unwrap();
        uploads::fail(&db, guide, 507, 1).unwrap();
        // Its row was deleted since: it drops off.
        uploads::fail(&db, "gone", 403, 1).unwrap();
        let state = state_from_db(&db, false);
        assert_eq!(
            state,
            SyncIndicatorState::NotSynced(vec![NotSynced { name: "Body scan".into(), reason: SyncRefusal::ServerFull }]),
        );
        assert_eq!(action_for(&state), SyncIndicatorAction::ShowStatus);
        assert_eq!(status_buttons(&state), [StatusButton::Preferences, StatusButton::SyncNow]);
        crate::sync::indicator::sync_now(&db).unwrap();
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::OkNoTs);
    }

    #[test]
    fn sync_now_releases_only_the_parked_files_it_shows() {
        use crate::sync::{settings, uploads};
        let db = crate::db::Database::open_in_memory().unwrap();
        settings::set_nextcloud_account(&db, "https://cloud.example", "me").unwrap();
        let guide = "5d4c3b2a-1f0e-4d9c-8b7a-6f5e4d3c2b1a";
        db.insert_guided_file_with_uuid(guide, "Body scan", "/x/b.ogg", 600, false).unwrap();
        uploads::fail(&db, guide, 413, 1).unwrap();
        // A deleted file's row, kept for Undo and not listed.
        uploads::fail(&db, "deleted", 413, 1).unwrap();
        settings::record_failure(&db, "503", settings::LastFailure::Reason(Some(SyncFailureKey::Server(Some(503))))).unwrap();
        sync_now(&db).unwrap();
        assert_eq!(uploads::parked_files(&db).unwrap().len(), 2, "the red status didn't list it");

        settings::record_successful_sync(&db, 1_700_000_000).unwrap();
        sync_now(&db).unwrap();
        assert_eq!(
            uploads::parked_files(&db).unwrap(),
            [("deleted".to_string(), uploads::SyncRefusal::TooLargeForServer)],
            "the listed file goes up again, the unlisted one stays",
        );
    }

    #[test]
    fn a_sync_now_that_cant_read_says_so() {
        let db = crate::db::Database::open_in_memory().unwrap();
        crate::db::test_helpers::sql(&db, "DROP TABLE upload_failures");
        assert!(sync_now(&db).is_err());
    }

    /// A sync that never started for want of a password showed as
    /// healthy; and "retry" can't help there, so only the settings.
    #[test]
    fn a_missing_password_offers_only_enter_password() {
        use crate::sync::settings;
        let db = crate::db::Database::open_in_memory().unwrap();
        settings::set_nextcloud_account(&db, "https://cloud.example", "me").unwrap();
        settings::record_failure(&db, "no password saved", settings::LastFailure::PasswordMissing).unwrap();
        let state = state_from_db(&db, false);
        assert_eq!(state, SyncIndicatorState::NeedsPassword);
        assert_eq!(action_for(&state), SyncIndicatorAction::ShowStatus);
        assert_eq!(status_buttons(&state), [StatusButton::EnterPassword]);
        assert_eq!(state_from_db(&db, true), SyncIndicatorState::Syncing);
    }

    #[test]
    fn a_good_sync_offers_preferences_and_sync_now() {
        use crate::sync::settings;
        let db = crate::db::Database::open_in_memory().unwrap();
        settings::set_nextcloud_account(&db, "https://cloud.example", "me").unwrap();
        let s = state_from_db(&db, false);
        assert_eq!(s, SyncIndicatorState::OkNoTs);
        assert_eq!(status_buttons(&s), [StatusButton::Preferences, StatusButton::SyncNow]);
        settings::record_successful_sync(&db, 1_700_000_000).unwrap();
        let s = state_from_db(&db, false);
        // The time the status turns into "Synced N ago".
        assert_eq!(s, SyncIndicatorState::OkWithTs(1_700_000_000));
        assert_eq!(action_for(&s), SyncIndicatorAction::ShowStatus);
        assert_eq!(status_buttons(&s), [StatusButton::Preferences, StatusButton::SyncNow]);
    }

    #[test]
    fn a_running_sync_offers_no_second_sync() {
        let s = SyncIndicatorState::Syncing;
        assert_eq!(action_for(&s), SyncIndicatorAction::ShowStatus);
        assert_eq!(status_buttons(&s), [StatusButton::Preferences]);
    }

    /// 26.11.0 stored only the English text; a tag this build doesn't
    /// know reads the same way.
    #[test]
    fn an_error_from_before_reasons_shows_no_reason() {
        use crate::sync::settings::{self, KEY_LAST_SYNC_ERROR, KEY_LAST_SYNC_ERROR_KIND};
        let db = crate::db::Database::open_in_memory().unwrap();
        settings::set_nextcloud_account(&db, "https://cloud.example", "me").unwrap();
        db.set_sync_state(KEY_LAST_SYNC_ERROR, "sync: webdav: network error: dns").unwrap();
        for kind in ["", "server:", "server:abc", "from_a_newer_build"] {
            db.set_sync_state(KEY_LAST_SYNC_ERROR_KIND, kind).unwrap();
            assert_eq!(
                state_from_db(&db, false),
                SyncIndicatorState::Error { reason: None, data_lost: false },
                "{kind}",
            );
        }
        settings::record_failure(&db, "dns", settings::LastFailure::Reason(Some(SyncFailureKey::Network))).unwrap();
        assert_eq!(
            state_from_db(&db, false),
            SyncIndicatorState::Error { reason: Some(SyncFailureKey::Network), data_lost: false },
        );
    }

    fn with_account() -> crate::db::Database {
        let db = crate::db::Database::open_in_memory().unwrap();
        crate::sync::settings::set_nextcloud_account(&db, "https://cloud.example", "me").unwrap();
        db
    }

    #[test]
    fn no_account_hides_the_indicator_whatever_else_is_stored() {
        use crate::sync::settings::{self, LastFailure};
        let db = crate::db::Database::open_in_memory().unwrap();
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::Hidden);
        settings::record_failure(&db, "err", LastFailure::RemoteDataLost).unwrap();
        assert_eq!(state_from_db(&db, true), SyncIndicatorState::Hidden);
        settings::set_nextcloud_account(&db, "https://cloud.example", "").unwrap();
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::Hidden, "half an account");
    }

    #[test]
    fn a_running_sync_wins_over_a_stale_error() {
        let db = with_account();
        crate::sync::settings::record_failure(&db, "stale", crate::sync::settings::LastFailure::Reason(None)).unwrap();
        assert_eq!(state_from_db(&db, true), SyncIndicatorState::Syncing);
    }

    #[test]
    fn a_wiped_server_shows_the_data_lost_error() {
        let db = with_account();
        crate::sync::settings::record_failure(&db, "fail", crate::sync::settings::LastFailure::RemoteDataLost).unwrap();
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::Error { reason: None, data_lost: true });
    }

    /// 26.11.1 wrote these two as bare strings; this release writes them
    /// the same way, so either reads the other's.
    #[test]
    fn kinds_stored_by_the_last_release_still_route() {
        use crate::sync::settings::{KEY_LAST_SYNC_ERROR, KEY_LAST_SYNC_ERROR_KIND};
        let db = with_account();
        db.set_sync_state(KEY_LAST_SYNC_ERROR, "no password saved").unwrap();
        db.set_sync_state(KEY_LAST_SYNC_ERROR_KIND, "password_missing").unwrap();
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::NeedsPassword);
        db.set_sync_state(KEY_LAST_SYNC_ERROR_KIND, "remote_data_lost").unwrap();
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::Error { reason: None, data_lost: true });
        db.set_sync_state(KEY_LAST_SYNC_ERROR_KIND, r#"{"Server":503}"#).unwrap();
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::Error { reason: Some(SyncFailureKey::Server(Some(503))), data_lost: false });
    }

    #[test]
    fn a_good_sync_shows_its_time_and_a_new_account_none() {
        let db = with_account();
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::OkNoTs);
        crate::sync::settings::record_successful_sync(&db, 12345).unwrap();
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::OkWithTs(12345));
    }

    #[test]
    fn action_for_data_lost_error_opens_recovery() {
        let s = SyncIndicatorState::Error { reason: None, data_lost: true };
        assert_eq!(action_for(&s), SyncIndicatorAction::OpenRecovery);
        // No panel for it: an open one closes.
        assert!(status_buttons(&s).is_empty());
        assert!(status_buttons(&SyncIndicatorState::Hidden).is_empty());
    }
}
