//! `upload_failures`: one row per audio file whose upload (or download) failed. Only
//! `sync::uploads` calls these outside tests; it owns what a row means.
//! A row of a file the trackers know as uploaded doesn't count (26.11.1,
//! which ignores the table, may have uploaded it meanwhile); recording a
//! failure (`uploads::fail`) drops the file from the trackers.

use rusqlite::params;

use super::{Database, Result};

/// A failure as `(uuid, status, syncs, the file's name)`; no name when
/// the file's row was deleted.
pub(crate) type UploadFailure = (String, u16, i64, Option<String>);

/// Rows (`f`) of files not known as uploaded.
const UNKNOWN: &str = "f.uuid NOT IN (SELECT bell_uuid FROM known_remote_sounds)
    AND f.uuid NOT IN (SELECT guided_uuid FROM known_remote_guided_files)";

impl Database {
    /// Count a failed upload of `uuid` in sync `sync_no` and return how
    /// many syncs it has failed in. The count is raised by SQLite from
    /// the row as it is now, never from a copy read earlier: a row the
    /// user released meanwhile starts again at 1.
    pub(crate) fn record_upload_failure(&self, uuid: &str, status: u16, sync_no: i64) -> Result<i64> {
        Ok(self.conn.query_row(
            "INSERT INTO upload_failures (uuid, status, syncs, last_sync) VALUES (?1, ?2, 1, ?3)
             ON CONFLICT (uuid) DO UPDATE SET status = excluded.status,
                 syncs = syncs + (last_sync <> excluded.last_sync), last_sync = excluded.last_sync
             RETURNING syncs",
            params![uuid, status, sync_no],
            |row| row.get(0),
        )?)
    }

    /// `(status, syncs, last_sync)` of `uuid`'s failure, if any.
    pub(crate) fn upload_failure(&self, uuid: &str) -> Result<Option<(u16, i64, i64)>> {
        self.query_one(
            &format!("SELECT status, syncs, last_sync FROM upload_failures f WHERE f.uuid = ?1 AND {UNKNOWN}"),
            [uuid],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
    }

    /// Every failure, by the file's name.
    pub(crate) fn upload_failures(&self) -> Result<Vec<UploadFailure>> {
        self.query_rows(
            &format!(
                "SELECT f.uuid, f.status, f.syncs, COALESCE(b.name, g.name) FROM upload_failures f
                 LEFT JOIN bell_sounds b ON b.uuid = f.uuid LEFT JOIN guided_files g ON g.uuid = f.uuid
                 WHERE {UNKNOWN} ORDER BY COALESCE(b.name, g.name), f.uuid"
            ),
            [],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
        )
    }

    /// Write `uuid`'s row as failed in two syncs: parked.
    pub(crate) fn park_upload(&self, uuid: &str, status: u16) -> Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO upload_failures (uuid, status, syncs, last_sync) VALUES (?1, ?2, 2, 0)",
            params![uuid, status],
        )?;
        Ok(())
    }

    pub(crate) fn clear_upload_failure(&self, uuid: &str) -> Result<()> {
        self.conn.execute("DELETE FROM upload_failures WHERE uuid = ?1", [uuid])?;
        Ok(())
    }

    pub(crate) fn clear_upload_failures(&self) -> Result<()> {
        self.conn.execute("DELETE FROM upload_failures", [])?;
        Ok(())
    }
}
