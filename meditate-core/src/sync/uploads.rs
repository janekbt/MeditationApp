//! Audio uploads that failed: the only code that decides what a failed
//! upload means. One row per file (`upload_failures`), changed one
//! file at a time, and a sync number in place of a clock: a file is
//! parked at once for a lasting refusal, or when it fails in a second
//! sync; retries and follow-up passes inside one sync share a number.

use crate::db::{Database, Known, Result};

/// `sync_state` key: the number of the current sync, raised when one starts.
const KEY_SYNC_NO: &str = "sync_no";

/// `sync_state` key where 26.11 kept its list of refused uploads.
const KEY_REFUSED_UPLOADS: &str = "refused_uploads";

/// The status of an upload over the size sync carries.
pub(crate) const TOO_LARGE_TO_SYNC: u16 = 0;
/// A download over the size sync carries.
pub(crate) const TOO_LARGE_TO_DOWNLOAD: u16 = 1;
/// An upload of a file this device can't open.
pub(crate) const UNREADABLE: u16 = 2;
/// A download this device couldn't save (a full disk).
pub(crate) const NOT_SAVED: u16 = 3;

/// Why an audio file wasn't synced. Deserialized from 26.11's list of
/// refused uploads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
pub enum SyncRefusal {
    /// Over the size sync carries (a guided file imported before the
    /// import refused such files).
    TooLargeToSync,
    /// 413: the server (or a proxy before it) takes no file this big.
    TooLargeForServer,
    /// 507: the account's storage is full.
    ServerFull,
    /// A file on the server over the size sync carries.
    TooLargeToDownload,
    /// This device can't open its own file.
    Unreadable,
    /// This device couldn't save the downloaded file.
    NotSaved,
    /// Any other status the server answered the upload with.
    Refused(u16),
}

impl SyncRefusal {
    fn from_status(status: u16) -> Self {
        match status {
            TOO_LARGE_TO_SYNC => Self::TooLargeToSync,
            TOO_LARGE_TO_DOWNLOAD => Self::TooLargeToDownload,
            UNREADABLE => Self::Unreadable,
            NOT_SAVED => Self::NotSaved,
            413 => Self::TooLargeForServer,
            507 => Self::ServerFull,
            other => Self::Refused(other),
        }
    }

    fn status(self) -> u16 {
        match self {
            Self::TooLargeToSync => TOO_LARGE_TO_SYNC,
            Self::TooLargeToDownload => TOO_LARGE_TO_DOWNLOAD,
            Self::Unreadable => UNREADABLE,
            Self::NotSaved => NOT_SAVED,
            Self::TooLargeForServer => 413,
            Self::ServerFull => 507,
            Self::Refused(status) => status,
        }
    }
}

/// Whether an answer refuses the file for good, so it is parked at once.
fn lasting(status: u16) -> bool {
    matches!(status, TOO_LARGE_TO_SYNC | TOO_LARGE_TO_DOWNLOAD | UNREADABLE | 507) || (400..500).contains(&status) && !matches!(status, 400 | 404 | 408 | 409 | 423 | 429)
}

fn parked(status: u16, syncs: i64) -> bool {
    lasting(status) || syncs >= 2
}

/// At open: 26.11's list of refused uploads moves into the table, as
/// parked. A list that doesn't parse was read as empty by that release too.
pub(crate) fn adopt_old_list(db: &Database) -> Result<()> {
    #[derive(serde::Deserialize)]
    struct Refused {
        uuid: String,
        reason: SyncRefusal,
    }
    if db.get_sync_state(KEY_REFUSED_UPLOADS, "")?.is_empty() {
        return Ok(());
    }
    // Read again under the write lock: another connection may have
    // moved it already, and a Sync Now released some since.
    let tx = db.tx()?;
    let raw = db.get_sync_state(KEY_REFUSED_UPLOADS, "")?;
    for entry in serde_json::from_str::<Vec<Refused>>(&raw).unwrap_or_default() {
        db.park_upload(&entry.uuid, entry.reason.status())?;
    }
    db.set_sync_state(KEY_REFUSED_UPLOADS, "")?;
    tx.commit()
}

/// Start a sync: the number its retries and follow-up passes share.
pub(crate) fn start_sync(db: &Database) -> Result<()> {
    db.set_sync_state(KEY_SYNC_NO, &(current_sync(db)? + 1).to_string())
}

pub(crate) fn current_sync(db: &Database) -> Result<i64> {
    Ok(db.get_sync_state(KEY_SYNC_NO, "0")?.parse().unwrap_or(0))
}

/// Why a sync doesn't send or fetch a file now.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Skip {
    Parked,
    /// It failed in this sync already, with this status: not tried
    /// again, not counted again, but the sync still fails with it
    /// (`error`).
    FailedThisSync(u16),
}

/// The error a failure recorded earlier in this sync stands for.
pub(crate) fn error(status: u16) -> crate::sync::SyncError {
    match status {
        NOT_SAVED => crate::sync::SyncError::LocalFile("a file couldn't be saved earlier in this sync".into()),
        status => crate::sync::webdav::WebDavError::from_status(status, None, "").into(),
    }
}

pub(crate) fn skip(db: &Database, uuid: &str, sync_no: i64) -> Result<Option<Skip>> {
    Ok(db.upload_failure(uuid)?.and_then(|(status, syncs, last_sync)| {
        if parked(status, syncs) {
            Some(Skip::Parked)
        } else {
            (last_sync == sync_no).then_some(Skip::FailedThisSync(status))
        }
    }))
}

/// Count a failed upload or download; true when the file is parked
/// now. The file stops counting as known: this device can't vouch for
/// the server's copy, and a known row would hide the failure.
pub(crate) fn fail(db: &Database, uuid: &str, status: u16, sync_no: i64) -> Result<bool> {
    let tx = db.tx()?;
    db.forget_known_remote(uuid)?;
    let syncs = db.record_upload_failure(uuid, status, sync_no)?;
    tx.commit()?;
    Ok(parked(status, syncs))
}

/// The file went up: known on the server, its failures forgotten.
pub(crate) fn succeeded(db: &Database, known: Known, uuid: &str) -> Result<()> {
    let tx = db.tx()?;
    db.record_known_remote(known, uuid)?;
    db.clear_upload_failure(uuid)?;
    tx.commit()
}

/// The parked files whose file is still here, as `(uuid, name, why)`:
/// what the status lists and what Sync Now releases.
pub(crate) fn listed(db: &Database) -> Result<Vec<(String, String, SyncRefusal)>> {
    Ok(db.upload_failures()?
        .into_iter()
        .filter(|(_, status, syncs, _)| parked(*status, *syncs))
        .filter_map(|(uuid, status, _, name)| Some((uuid, name?, SyncRefusal::from_status(status))))
        .collect())
}

/// Sync Now on `uuid`: the next sync tries it again, counting from none.
pub(crate) fn release(db: &Database, uuid: &str) -> Result<()> {
    db.clear_upload_failure(uuid)
}

/// Another server, or the folder pushed again: every file goes up anew.
pub(crate) fn forget_all(db: &Database) -> Result<()> {
    db.clear_upload_failures()
}

/// Every parked file, listed or not, by uuid.
#[cfg(test)]
pub(crate) fn parked_files(db: &Database) -> Result<Vec<(String, SyncRefusal)>> {
    let mut parked_files: Vec<_> = db.upload_failures()?
        .into_iter()
        .filter(|(_, status, syncs, _)| parked(*status, *syncs))
        .map(|(uuid, status, ..)| (uuid, SyncRefusal::from_status(status)))
        .collect();
    parked_files.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(parked_files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_answers_park_at_once() {
        for status in [TOO_LARGE_TO_SYNC, 403, 413, 415, 507] {
            assert!(lasting(status), "{status} parks at once");
        }
        for status in [400, 404, 408, 409, 423, 429, 500, 502, 503, 504] {
            assert!(!lasting(status), "{status} waits for a second sync");
        }
    }

    #[test]
    fn a_failure_counts_once_per_sync_and_parks_at_the_second() {
        let db = Database::open_in_memory().unwrap();
        assert!(!fail(&db, "s", 503, 1).unwrap());
        assert!(!fail(&db, "s", 503, 1).unwrap(), "a retry in the same sync");
        assert_eq!(skip(&db, "s", 1).unwrap(), Some(Skip::FailedThisSync(503)));
        assert_eq!(skip(&db, "s", 2).unwrap(), None);
        assert!(fail(&db, "s", 504, 2).unwrap());
        assert_eq!(skip(&db, "s", 3).unwrap(), Some(Skip::Parked));
        assert_eq!(parked_files(&db).unwrap(), [("s".to_string(), SyncRefusal::Refused(504))]);
    }

    #[test]
    fn a_list_from_the_last_release_stays_parked() {
        let db = crate::db::test_helpers::release_v26_11_1_database(
            r#"INSERT INTO known_remote_guided_files (guided_uuid) VALUES ('g9');
               INSERT INTO sync_state (key, value) VALUES ('nextcloud_url', 'https://cloud.example'), ('nextcloud_username', 'me');
               INSERT INTO guided_files (uuid, name, file_path, duration_secs, created_iso, updated_iso)
                   VALUES ('g1', 'Retreat talk', 'guided/g1.ogg', 9000, '2026-10-01T00:00:00Z', '2026-10-01T00:00:00Z');
               INSERT INTO sync_state (key, value) VALUES ('refused_uploads',
                 '[{"uuid":"g1","reason":"TooLargeForServer"},{"uuid":"s1","reason":{"Refused":503}},{"uuid":"s2","reason":"TooLargeToSync"},{"uuid":"g9","reason":"ServerFull"}]');"#,
        );
        assert_eq!(
            parked_files(&db).unwrap(),
            [
                ("g1".to_string(), SyncRefusal::TooLargeForServer),
                ("s1".to_string(), SyncRefusal::Refused(503)),
                ("s2".to_string(), SyncRefusal::TooLargeToSync),
            ],
        );
        assert_eq!(skip(&db, "s1", current_sync(&db).unwrap() + 1).unwrap(), Some(Skip::Parked));
        assert_eq!(db.get_sync_state("refused_uploads", "").unwrap(), "", "moved once");
        use crate::sync::indicator::{state_from_db, sync_now, NotSynced, SyncIndicatorState};
        assert_eq!(
            state_from_db(&db, false),
            SyncIndicatorState::NotSynced(vec![NotSynced { name: "Retreat talk".into(), reason: SyncRefusal::TooLargeForServer }]),
            "the status lists it",
        );
        sync_now(&db).unwrap();
        assert_eq!(skip(&db, "g1", current_sync(&db).unwrap() + 1).unwrap(), None, "until Sync Now");
    }

    /// 26.11.1 ignores the table: run after this release parked a file,
    /// it may upload it, and the row must not list it when this release
    /// opens the database again.
    #[test]
    fn a_file_an_older_release_uploaded_is_no_longer_parked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("meditate.db");
        {
            let db = Database::open(&path).unwrap();
            fail(&db, "g", 413, 1).unwrap();
            db.record_known_remote(Known::GuidedFiles, "g").unwrap(); // what 26.11.1 does
        }
        let db = Database::open(&path).unwrap();
        assert_eq!(parked_files(&db).unwrap(), []);
    }

    /// This device uploaded it once; the server's copy was replaced by
    /// one over the cap since.
    #[test]
    fn a_download_too_large_shows_for_a_file_uploaded_from_here() {
        let db = Database::open_in_memory().unwrap();
        db.record_known_remote(Known::GuidedFiles, "g").unwrap();
        fail(&db, "g", TOO_LARGE_TO_DOWNLOAD, 1).unwrap();
        assert_eq!(parked_files(&db).unwrap(), [("g".to_string(), SyncRefusal::TooLargeToDownload)]);
    }
}
