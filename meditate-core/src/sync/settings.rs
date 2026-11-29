//! Persisted Nextcloud sync configuration. Thin layer over the
//! `Database`'s `sync_state` KV: server URL and username live here
//! (the password is in libsecret via the shell's `keychain` glue).
//! Offers a typed `NextcloudAccount` value so callers don't pass
//! loose strings.
//!
//! Account is `Some` only when both URL and username are non-empty —
//! a half-configured state ("URL but no username", "username but no
//! URL") is reported as `None` so the caller's "is sync set up?"
//! check has a single clean predicate.
//!
//! Connection-test + save/test validation live in the sibling
//! `sync::credentials` module — they don't touch the DB so they
//! stayed split out.

use crate::db::{Database, Result};
use crate::sync::indicator::SyncFailureKey;

pub const KEY_URL: &str = "nextcloud_url";
pub const KEY_USERNAME: &str = "nextcloud_username";
pub const KEY_LAST_SYNC_UNIX_TS: &str = "nextcloud_last_sync_unix_ts";
/// The last failure's English text, for the log; non-empty while the
/// last sync failed.
pub const KEY_LAST_SYNC_ERROR: &str = "nextcloud_last_sync_error";
/// Why it failed (`LastFailure`), kept apart from the text so a copy
/// edit can't break the routing.
pub const KEY_LAST_SYNC_ERROR_KIND: &str = "nextcloud_last_sync_error_kind";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextcloudAccount {
    pub url: String,
    pub username: String,
}

/// Return the configured account, or `None` if either field is unset/
/// empty. Callers use this as the "is sync set up?" predicate; they
/// don't need to know which specific field was missing.
pub fn nextcloud_account_from_db(db: &Database) -> Result<Option<NextcloudAccount>> {
    let [url, username] = db.sync_states([KEY_URL, KEY_USERNAME])?;
    Ok(account(url, username))
}

/// The account the two stored values make: both are needed.
pub(crate) fn account(url: String, username: String) -> Option<NextcloudAccount> {
    (!url.is_empty() && !username.is_empty()).then_some(NextcloudAccount { url, username })
}

/// Persist (or update) the configured account. Both fields are written
/// in a single logical "save" — leaving one stale would create a
/// half-configured state that `nextcloud_account_from_db` would still
/// report as `None`, but cleaner to just keep the pair consistent.
/// The next pass resets what belonged to the old account (`adopt_account`).
pub fn set_nextcloud_account(db: &Database, url: &str, username: &str) -> Result<()> {
    db.set_sync_state(KEY_URL, url)?;
    db.set_sync_state(KEY_USERNAME, username)?;
    Ok(())
}

/// The account (URL and username) the upload trackers belong to.
pub const KEY_TRACKED_ACCOUNT: &str = "tracked_account";

/// The account as the trackers compare it: trailing slashes and the
/// case of scheme and host don't make another server; the path keeps
/// its case (Nextcloud user names are case-sensitive). `marker` is
/// `"<url>\n<username>"`, stored as typed, as 26.11.1 compares it.
fn same_account(a: &str, b: &str) -> bool {
    fn normalised(marker: &str) -> Option<String> {
        let (url, username) = marker.split_once('\n')?;
        let url = url.trim_end_matches('/');
        let Some((scheme, rest)) = url.split_once("://") else { return Some(format!("{url}\n{username}")) };
        let (host, path) = rest.split_once('/').map_or((rest, ""), |(host, path)| (host, path));
        let sep = if path.is_empty() { "" } else { "/" };
        Some(format!("{}://{}{sep}{path}\n{username}", scheme.to_ascii_lowercase(), host.to_ascii_lowercase()))
    }
    normalised(a).is_some_and(|a| normalised(b) == Some(a))
}

/// Called by each pass before it talks to the server. When the account
/// changed since the trackers were written, they describe another
/// server: forget them, queue the whole history for upload, and drop
/// the failed uploads the old server answered, in one write with the
/// new marker. Running on the sync thread, a pass still going for the
/// old account can't mix into the new one. A missing marker (installs
/// from before it) adopts the account as is.
pub fn adopt_account(db: &Database, url: &str, username: &str) -> Result<()> {
    let account = format!("{url}\n{username}");
    let tracked = db.get_sync_state(KEY_TRACKED_ACCOUNT, "")?;
    if same_account(&tracked, &account) {
        // The same server: no reset, only the spelling 26.11.1 compares.
        return if tracked == account { Ok(()) } else { db.set_sync_state(KEY_TRACKED_ACCOUNT, &account) };
    }
    let tx = db.tx()?;
    if !tracked.is_empty() {
        db.reset_remote_trackers()?;
    }
    db.set_sync_state(KEY_TRACKED_ACCOUNT, &account)?;
    tx.commit()
}

/// Wipe the stored account. After this `nextcloud_account_from_db` returns
/// `None`. The keychain entry for the password is the caller's
/// responsibility — clearing the account doesn't touch libsecret
/// (the user might want to keep the password for later).
pub fn clear_nextcloud_account(db: &Database) -> Result<()> {
    db.set_sync_state(KEY_URL, "")?;
    db.set_sync_state(KEY_USERNAME, "")?;
    Ok(())
}

/// Why the last sync failed, as stored. 26.11's formats stay: the two
/// bare strings, JSON of a reason, or empty for an error stored before
/// reasons existed; so either release reads what the other wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastFailure {
    Reason(Option<SyncFailureKey>),
    /// The server's folder is gone: a tap opens the recovery dialog.
    RemoteDataLost,
    /// No password is stored, so no sync can start.
    PasswordMissing,
}

const REMOTE_DATA_LOST: &str = "remote_data_lost";
const PASSWORD_MISSING: &str = "password_missing";

impl LastFailure {
    fn read(kind: &str) -> Self {
        match kind {
            REMOTE_DATA_LOST => Self::RemoteDataLost,
            PASSWORD_MISSING => Self::PasswordMissing,
            kind => Self::Reason(serde_json::from_str(kind).ok()),
        }
    }

    fn stored(self) -> String {
        match self {
            Self::RemoteDataLost => REMOTE_DATA_LOST.into(),
            Self::PasswordMissing => PASSWORD_MISSING.into(),
            Self::Reason(reason) => reason.map(|r| serde_json::to_string(&r).unwrap_or_default()).unwrap_or_default(),
        }
    }
}

fn write_error(db: &Database, message: &str, kind: &str) -> Result<()> {
    let tx = db.tx()?;
    db.set_sync_state(KEY_LAST_SYNC_ERROR, message)?;
    db.set_sync_state(KEY_LAST_SYNC_ERROR_KIND, kind)?;
    tx.commit()
}

/// Record a successful sync at `unix_ts`; it clears the last failure.
pub fn record_successful_sync(db: &Database, unix_ts: i64) -> Result<()> {
    let tx = db.tx()?;
    db.set_sync_state(KEY_LAST_SYNC_UNIX_TS, &unix_ts.to_string())?;
    write_error(db, "", "")?;
    tx.commit()
}

/// Record a failed sync. The last success time stays, so "synced 3
/// minutes ago" stays true.
pub fn record_failure(db: &Database, message: &str, failure: LastFailure) -> Result<()> {
    // The text says whether the last sync failed: never empty for one.
    write_error(db, if message.is_empty() { "sync failed" } else { message }, &failure.stored())
}

/// The last sync's failure, `None` after a success.
pub fn last_failure(db: &Database) -> Result<Option<LastFailure>> {
    let [message, kind] = db.sync_states([KEY_LAST_SYNC_ERROR, KEY_LAST_SYNC_ERROR_KIND])?;
    Ok(failure(&message, &kind))
}

/// The failure the two stored values say: an empty text is none.
pub(crate) fn failure(message: &str, kind: &str) -> Option<LastFailure> {
    (!message.is_empty()).then(|| LastFailure::read(kind))
}

/// Clear the last failure without touching the success time: the
/// recovery flows take the status out of its warning at once.
pub fn clear_sync_error(db: &Database) -> Result<()> {
    write_error(db, "", "")
}

/// Prepare "Push My Data" after a wiped server, in one write: forget
/// the trackers, queue every event and clear the error. The caller
/// starts the sync.
pub fn prepare_push_local_recovery(db: &Database) -> Result<()> {
    let tx = db.tx()?;
    db.reset_remote_trackers()?;
    clear_sync_error(db)?;
    tx.commit()
}

/// Prepare "wipe local to match remote", in one write: erase every
/// user-content row (events, sessions, labels, the trackers) and clear
/// the error. Settings, sync_state and the device identity survive. The
/// caller starts the sync, which replays the server into the empty store.
pub fn prepare_wipe_local_recovery(db: &Database) -> Result<()> {
    let tx = db.tx()?;
    db.wipe_local_event_log()?;
    clear_sync_error(db)?;
    tx.commit()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Known;

    fn fresh() -> Database {
        // In-memory DB so each test starts clean.
        Database::open_in_memory().unwrap()
    }

    // ── NextcloudAccount round-trip ──────────────────────────────────────────

    #[test]
    fn get_account_on_fresh_db_returns_none() {
        let db = fresh();
        assert_eq!(nextcloud_account_from_db(&db).unwrap(), None);
    }

    #[test]
    fn set_then_get_round_trips_url_and_username() {
        let db = fresh();
        set_nextcloud_account(&db, "https://nc.example.com/", "janek").unwrap();
        assert_eq!(
            nextcloud_account_from_db(&db).unwrap(),
            Some(NextcloudAccount {
                url: "https://nc.example.com/".to_string(),
                username: "janek".to_string(),
            }),
        );
    }

    #[test]
    fn set_account_replaces_prior_values() {
        let db = fresh();
        set_nextcloud_account(&db, "https://old.example/",  "old-user").unwrap();
        set_nextcloud_account(&db, "https://new.example/",  "new-user").unwrap();
        let got = nextcloud_account_from_db(&db).unwrap().unwrap();
        assert_eq!(got.url, "https://new.example/");
        assert_eq!(got.username, "new-user");
    }

    /// Saving a new account wiped the trackers but left every event
    /// marked synced, so the new server never got the old history; and
    /// a pass still running for the old server kept writing trackers.
    /// Now each pass resets them itself when the account changed.
    #[test]
    fn a_pass_for_a_new_account_uploads_everything_again() {
        let db = fresh();
        db.insert_label("focus").unwrap();
        adopt_account(&db, "https://old.example/", "u").unwrap();
        let events: Vec<i64> = db.pending_events().unwrap().iter().map(|(id, _)| *id).collect();
        db.mark_events_synced(&events).unwrap();
        db.record_known_remote(Known::Files, "from-old-server").unwrap();

        // Saving only writes the account: the pass does the reset.
        set_nextcloud_account(&db, "https://new.example/", "u").unwrap();
        assert_eq!(db.known_remote(Known::Files).unwrap().len(), 1);

        adopt_account(&db, "https://new.example/", "u").unwrap();
        assert!(db.known_remote(Known::Files).unwrap().is_empty());
        assert_eq!(db.pending_events().unwrap().len(), events.len());

        // The next pass for the same account leaves its work alone.
        db.record_known_remote(Known::Files, "on-new-server").unwrap();
        adopt_account(&db, "https://new.example/", "u").unwrap();
        assert_eq!(db.known_remote(Known::Files).unwrap().len(), 1);
    }

    #[test]
    fn a_new_account_starts_with_no_parked_files() {
        let db = fresh();
        adopt_account(&db, "https://old.example/", "u").unwrap();
        crate::sync::uploads::fail(&db, "x", 413, 1).unwrap();
        adopt_account(&db, "https://new.example/", "u").unwrap();
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap(), []);
    }

    #[test]
    fn a_username_change_is_a_new_account() {
        let db = fresh();
        adopt_account(&db, "https://nc.example/", "alice").unwrap();
        db.record_known_remote(Known::Files, "from-alice").unwrap();
        adopt_account(&db, "https://nc.example/", "bob").unwrap();
        assert!(db.known_remote(Known::Files).unwrap().is_empty());
    }

    /// The same server, saved again with a slash or another case in its
    /// host: nothing goes up again (#268).
    #[test]
    fn the_same_server_written_another_way_is_the_same_account() {
        let db = fresh();
        adopt_account(&db, "https://Cloud.example.org/remote.php/dav/files/u", "u").unwrap();
        synced_label_known_as(&db, "a");
        for url in ["https://cloud.example.org/remote.php/dav/files/u/", "HTTPS://CLOUD.example.org/remote.php/dav/files/u//"] {
            adopt_account(&db, url, "u").unwrap();
            assert_eq!(db.known_remote(Known::Files).unwrap().len(), 1, "{url}");
            assert!(db.pending_events().unwrap().is_empty(), "{url}: nothing goes up again");
        }
        assert_eq!(
            db.get_sync_state(KEY_TRACKED_ACCOUNT, "").unwrap(),
            "HTTPS://CLOUD.example.org/remote.php/dav/files/u//\nu",
            "stored as typed last: 26.11.1 compares it so",
        );
    }

    #[test]
    fn a_path_written_another_way_is_another_account() {
        for other in ["https://cloud.example.org/remote.php/dav/files/U", "https://cloud.example.org/remote.php/dav/files/u/Meditate"] {
            let db = fresh();
            adopt_account(&db, "https://cloud.example.org/remote.php/dav/files/u", "u").unwrap();
            synced_label_known_as(&db, "a");
            adopt_account(&db, other, "u").unwrap();
            assert!(db.known_remote(Known::Files).unwrap().is_empty(), "{other}");
            assert_eq!(db.pending_events().unwrap().len(), 1, "{other}: everything goes up again");
        }
    }

    /// A keyring that fails with no text: the failure still shows.
    #[test]
    fn a_failure_without_text_is_still_a_failure() {
        let db = fresh();
        record_failure(&db, "", LastFailure::Reason(Some(SyncFailureKey::Keyring))).unwrap();
        assert_eq!(last_failure(&db).unwrap(), Some(LastFailure::Reason(Some(SyncFailureKey::Keyring))));
    }

    /// Re-saved another way: no reset, but the marker takes the new
    /// spelling, as 26.11.1 compares it.
    #[test]
    fn the_marker_follows_the_spelling_saved_last() {
        let db = fresh();
        adopt_account(&db, "https://Cloud.example.org/x", "u").unwrap();
        synced_label_known_as(&db, "a");
        adopt_account(&db, "https://cloud.example.org/x/", "u").unwrap();
        assert_eq!(db.get_sync_state(KEY_TRACKED_ACCOUNT, "").unwrap(), "https://cloud.example.org/x/\nu");
        assert_eq!(db.known_remote(Known::Files).unwrap().len(), 1);
    }

    /// Makes flagging the events fail, as a full disk or a kill would.
    fn cut_the_flagging(db: &Database) {
        crate::db::test_helpers::sql(db, "CREATE TEMP TRIGGER cut BEFORE UPDATE OF synced ON events BEGIN SELECT RAISE(FAIL, 'cut'); END;");
    }

    fn synced_label_known_as(db: &Database, batch: &str) {
        db.insert_label("focus").unwrap();
        let ids: Vec<i64> = db.pending_events().unwrap().iter().map(|(id, _)| *id).collect();
        db.mark_events_synced(&ids).unwrap();
        db.record_known_remote(Known::Files, batch).unwrap();
    }

    /// #263: cut short, the server was left empty and the status green.
    #[test]
    fn a_push_local_cut_short_changes_nothing() {
        let db = fresh();
        synced_label_known_as(&db, "a");
        record_failure(&db, "wiped", LastFailure::RemoteDataLost).unwrap();
        cut_the_flagging(&db);
        assert!(prepare_push_local_recovery(&db).is_err());
        assert_eq!(db.known_remote(Known::Files).unwrap().len(), 1, "nothing forgotten");
        assert!(db.pending_events().unwrap().is_empty());
        assert_eq!(last_failure(&db).unwrap(), Some(LastFailure::RemoteDataLost), "the recovery still waits");
        crate::db::test_helpers::sql(&db, "DROP TRIGGER cut;");
        prepare_push_local_recovery(&db).unwrap();
        assert_eq!(db.pending_events().unwrap().len(), 1, "trying again uploads every session");
    }

    #[test]
    fn a_reset_for_a_new_account_cut_short_changes_nothing() {
        let db = fresh();
        adopt_account(&db, "https://old.example/", "u").unwrap();
        synced_label_known_as(&db, "a");
        cut_the_flagging(&db);
        assert!(adopt_account(&db, "https://new.example/", "u").is_err());
        assert_eq!(db.known_remote(Known::Files).unwrap().len(), 1, "nothing forgotten");
        crate::db::test_helpers::sql(&db, "DROP TRIGGER cut;");
        adopt_account(&db, "https://new.example/", "u").unwrap();
        assert!(db.known_remote(Known::Files).unwrap().is_empty());
        assert_eq!(db.pending_events().unwrap().len(), 1, "the next sync does the whole reset");
    }

    /// Installs from before the marker: the trackers belong to the
    /// current account, so nothing goes up again.
    #[test]
    fn the_first_pass_adopts_the_current_account_as_it_is() {
        let db = fresh();
        db.insert_label("focus").unwrap();
        let events: Vec<i64> = db.pending_events().unwrap().iter().map(|(id, _)| *id).collect();
        db.mark_events_synced(&events).unwrap();
        db.record_known_remote(Known::Files, "a").unwrap();
        adopt_account(&db, "https://nc.example/", "alice").unwrap();
        assert_eq!(db.known_remote(Known::Files).unwrap().len(), 1);
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn a_missing_password_is_recorded_as_its_own_kind() {
        let db = fresh();
        record_successful_sync(&db, 1_700_000_000).unwrap();
        record_failure(&db, "no password saved", LastFailure::PasswordMissing).unwrap();
        assert_eq!(last_failure(&db).unwrap(), Some(LastFailure::PasswordMissing));
        assert_eq!(db.get_sync_state(KEY_LAST_SYNC_UNIX_TS, "").unwrap(), "1700000000");
        record_failure(&db, "network down", LastFailure::Reason(None)).unwrap();
        assert_eq!(last_failure(&db).unwrap(), Some(LastFailure::Reason(None)));
    }

    // ── prepare_push_local_recovery ──────────────────────────────────────

    #[test]
    fn prepare_push_local_recovery_wipes_known_remote_files() {
        let db = fresh();
        db.record_known_remote(Known::Files, "a").unwrap();
        db.record_known_remote(Known::Files, "b").unwrap();
        prepare_push_local_recovery(&db).unwrap();
        assert!(db.known_remote(Known::Files).unwrap().is_empty());
    }

    /// A file parked by the server that was wiped belongs in the new
    /// folder too.
    #[test]
    fn prepare_push_local_recovery_releases_parked_files() {
        let db = fresh();
        crate::sync::uploads::fail(&db, "x", 507, 1).unwrap();
        prepare_push_local_recovery(&db).unwrap();
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap(), []);
    }

    #[test]
    fn prepare_push_local_recovery_flags_all_events_unsynced() {
        let db = fresh();
        // Authoring a label emits a `label_insert` event.
        db.insert_label("focus").unwrap();
        db.insert_label("calm").unwrap();
        let ids: Vec<i64> = db.pending_events().unwrap().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids.len(), 2, "sanity: each label emits one event");
        db.mark_events_synced(&ids).unwrap();
        assert!(db.pending_events().unwrap().is_empty());
        prepare_push_local_recovery(&db).unwrap();
        assert_eq!(db.pending_events().unwrap().len(), 2,
            "recovery must put every synced event back up for upload");
    }

    #[test]
    fn prepare_push_local_recovery_clears_error_and_kind() {
        let db = fresh();
        record_failure(&db, "remote data appears wiped", LastFailure::RemoteDataLost).unwrap();
        prepare_push_local_recovery(&db).unwrap();
        assert_eq!(last_failure(&db).unwrap(), None);
    }

    #[test]
    fn prepare_push_local_recovery_preserves_last_sync_unix_ts() {
        let db = fresh();
        record_successful_sync(&db, 1_700_000_000).unwrap();
        record_failure(&db, "remote data appears wiped", LastFailure::RemoteDataLost).unwrap();
        prepare_push_local_recovery(&db).unwrap();
        assert_eq!(db.get_sync_state(KEY_LAST_SYNC_UNIX_TS, "").unwrap(), "1700000000",
            "the success timestamp must survive the recovery prep");
    }

    // ── prepare_wipe_local_recovery ──────────────────────────────────────

    /// The trackers are emptied: a row hidden while its file counted as
    /// uploaded would list again.
    #[test]
    fn prepare_wipe_local_recovery_forgets_failed_uploads() {
        let db = fresh();
        crate::sync::uploads::fail(&db, "x", 413, 1).unwrap();
        prepare_wipe_local_recovery(&db).unwrap();
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap(), []);
    }

    #[test]
    fn prepare_wipe_local_recovery_clears_user_content() {
        let db = fresh();
        db.insert_label("focus").unwrap();
        let pending_before = db.pending_events().unwrap().len();
        assert!(pending_before > 0,
            "sanity: authoring a label must create a pending event");
        prepare_wipe_local_recovery(&db).unwrap();
        assert_eq!(crate::db::list_labels_from_db(&db).unwrap().len(), 0);
        assert_eq!(db.pending_events().unwrap().len(), 0);
    }

    #[test]
    fn prepare_wipe_local_recovery_preserves_sync_account() {
        // Same constraint as set_nextcloud_account: the user is
        // wiping local state to match the configured Nextcloud, NOT
        // unconfiguring sync. URL+username must survive.
        let db = fresh();
        set_nextcloud_account(&db, "https://nc.example/", "alice").unwrap();
        prepare_wipe_local_recovery(&db).unwrap();
        let account = nextcloud_account_from_db(&db).unwrap();
        assert_eq!(account, Some(NextcloudAccount {
            url: "https://nc.example/".to_string(),
            username: "alice".to_string(),
        }));
    }

    #[test]
    fn prepare_wipe_local_recovery_clears_error_and_kind() {
        let db = fresh();
        record_failure(&db, "remote data appears wiped", LastFailure::RemoteDataLost).unwrap();
        prepare_wipe_local_recovery(&db).unwrap();
        assert_eq!(last_failure(&db).unwrap(), None);
    }

    // ── Error recording invariants ───────────────────────────────────────

    #[test]
    fn a_failure_keeps_the_last_success_time() {
        let db = fresh();
        record_successful_sync(&db, 1_700_000_000).unwrap();
        record_failure(&db, "boom", LastFailure::Reason(None)).unwrap();
        assert_eq!(db.get_sync_state(KEY_LAST_SYNC_UNIX_TS, "").unwrap(), "1700000000");
        assert_eq!(db.get_sync_state(KEY_LAST_SYNC_ERROR, "").unwrap(), "boom");
    }

    #[test]
    fn record_successful_sync_clears_prior_error_and_kind() {
        let db = fresh();
        record_failure(&db, "wiped", LastFailure::RemoteDataLost).unwrap();
        record_successful_sync(&db, 1_700_000_100).unwrap();
        assert_eq!(last_failure(&db).unwrap(), None);
    }

    #[test]
    fn a_later_failure_replaces_remote_data_lost() {
        // After a remote-data-lost failure, the next *different*
        // failure must NOT keep the remote-data-lost tag — that
        // would route the indicator click to the recovery dialog
        // for a generic error.
        let db = fresh();
        record_failure(&db, "wiped", LastFailure::RemoteDataLost).unwrap();
        record_failure(&db, "network down", LastFailure::Reason(None)).unwrap();
        assert_eq!(db.get_sync_state(KEY_LAST_SYNC_ERROR, "").unwrap(), "network down");
        assert_eq!(last_failure(&db).unwrap(), Some(LastFailure::Reason(None)));
    }
}
