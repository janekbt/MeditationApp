//! `device` table: stable device UUID + Lamport clock.

use rusqlite::{params, Connection, OptionalExtension};

use super::{Database, Result};

/// This database's device id, minting it on a fresh database. Reads
/// first, so an open of an existing database takes no write lock; two
/// opens of a fresh one race to one row (`WHERE NOT EXISTS`). Two rows
/// left by an older build become one; a fold that fails waits for the
/// next open.
pub(super) fn seed_device(conn: &Connection) -> Result<String> {
    // `LIMIT 1` as older builds read it, with the row count in one go.
    let read = || {
        conn.query_row("SELECT device_id, (SELECT COUNT(*) FROM device) FROM device LIMIT 1", [], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })
        .optional()
    };
    let (id, rows) = match read()? {
        Some(read) => read,
        None => {
            conn.execute(
                "INSERT INTO device (device_id) SELECT ?1 WHERE NOT EXISTS (SELECT 1 FROM device)",
                params![super::mint_uuid()],
            )?;
            read()?.ok_or(rusqlite::Error::QueryReturnedNoRows)?
        }
    };
    // Two rows only come from a build before the one-row trigger.
    if rows > 1 {
        if let Err(e) = fold_device_rows(conn, &id) {
            crate::diag::log("db.open", &format!("folding the device rows FAILED, again at the next open: {e}"));
        }
    }
    Ok(id)
}

/// Keep the row with `id`, the one the older build read and stamped its
/// events with, at the larger clock, so the clock never goes back.
fn fold_device_rows(conn: &Connection, id: &str) -> rusqlite::Result<()> {
    let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
    tx.execute("UPDATE device SET lamport_clock = (SELECT MAX(lamport_clock) FROM device) WHERE device_id = ?1", [id])?;
    tx.execute("DELETE FROM device WHERE device_id != ?1", [id])?;
    tx.commit()
}

impl Database {
    /// This database's stable device UUID: tags every locally-authored
    /// event so devices can attribute writes during merge.
    pub fn device_id(&self) -> &str {
        &self.device_id
    }

    /// Current Lamport clock value (0 on a fresh DB).
    pub fn lamport_clock(&self) -> Result<i64> {
        Ok(self.conn.query_row("SELECT MAX(lamport_clock) FROM device", [], |row| row.get(0))?)
    }

    /// Increment the Lamport clock by 1; return the new value (so the
    /// caller can stamp the event they're about to author with it).
    pub(crate) fn bump_lamport_clock(&self) -> Result<i64> {
        // The clock is never negative, so observing 0 is a plain step.
        self.observe_remote_lamport(0)
    }

    /// Apply the Lamport observation rule: set `local = max(local,
    /// remote) + 1`, returning the new local value. Always strictly
    /// increases the clock, so any event authored after observation
    /// sorts after the remote one we just witnessed.
    pub(crate) fn observe_remote_lamport(&self, remote_ts: i64) -> Result<i64> {
        Ok(self.conn.prepare_cached(
            // Every row to the same value: two rows an unfolded older
            // build left must not hand out a smaller stamp.
            "UPDATE device SET lamport_clock = MAX((SELECT MAX(lamport_clock) FROM device), ?1) + 1 RETURNING lamport_clock",
        )?.query_row(params![remote_ts], |row| row.get(0))?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_helpers::*;

    #[test]
    fn device_id_is_a_v4_uuid() {
        let db = Database::open_in_memory().unwrap();
        let id = db.device_id();
        assert!(looks_like_uuid_v4(id),
            "device_id `{id}` doesn't match v4 shape");
    }

    #[test]
    fn device_id_is_stable_across_calls_within_one_process() {
        let db = Database::open_in_memory().unwrap();
        let a = db.device_id();
        let b = db.device_id();
        assert_eq!(a, b);
    }

    #[test]
    fn device_id_is_stable_across_database_reopens() {
        // Persistence: closing the DB and reopening the same file must
        // yield the same device_id. This is the actual cross-restart
        // contract; the in-memory variant above only proves "same call,
        // same answer".
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("device_id.db");
        let id_first = {
            let db = Database::open(&path).unwrap();
            db.device_id().to_string()
        };
        let id_second = {
            let db = Database::open(&path).unwrap();
            db.device_id().to_string()
        };
        assert_eq!(id_first, id_second);
    }

    #[test]
    fn two_separate_databases_get_different_device_ids() {
        let db_a = Database::open_in_memory().unwrap();
        let db_b = Database::open_in_memory().unwrap();
        assert_ne!(db_a.device_id(), db_b.device_id());
    }

    #[test]
    fn lamport_clock_is_zero_on_a_fresh_database() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.lamport_clock().unwrap(), 0);
    }

    #[test]
    fn a_second_device_row_is_refused() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.conn.execute("INSERT INTO device (device_id) VALUES ('second')", []).is_err());
        assert_eq!(db.query_one("SELECT COUNT(*) FROM device", [], |r| r.get::<_, i64>(0)).unwrap(), Some(1));
    }

    #[test]
    fn two_device_rows_from_an_older_build_become_one() {
        let older = "INSERT INTO device (device_id, lamport_clock) VALUES ('b', 7), ('a', 3);";
        // The id the older build read, and so stamped its events with.
        let conn = release_v26_11_1_connection(older);
        let read: String = conn.query_row("SELECT device_id FROM device LIMIT 1", [], |r| r.get(0)).unwrap();
        assert_eq!(read, "a");

        let db = Database::init(conn).unwrap();
        let rows: Vec<(String, i64)> = db
            .query_rows("SELECT device_id, lamport_clock FROM device", [], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap();
        assert_eq!(rows, vec![("a".to_string(), 7)]);
        assert_eq!(db.device_id(), "a");
    }

    #[test]
    fn bump_lamport_clock_returns_post_increment_value() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.bump_lamport_clock().unwrap(), 1);
        assert_eq!(db.bump_lamport_clock().unwrap(), 2);
        assert_eq!(db.bump_lamport_clock().unwrap(), 3);
    }

    #[test]
    fn bump_lamport_clock_persists_the_increment() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.bump_lamport_clock().unwrap(), 1);
        assert_eq!(db.lamport_clock().unwrap(), 1);
    }

    #[test]
    fn bump_lamport_clock_persists_across_database_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lamport.db");
        let mid = {
            let db = Database::open(&path).unwrap();
            db.bump_lamport_clock().unwrap();
            db.bump_lamport_clock().unwrap()
        };
        assert_eq!(mid, 2);
        let after_reopen = {
            let db = Database::open(&path).unwrap();
            db.lamport_clock().unwrap()
        };
        assert_eq!(after_reopen, 2);
        let bumped = {
            let db = Database::open(&path).unwrap();
            db.bump_lamport_clock().unwrap()
        };
        assert_eq!(bumped, 3);
    }

    #[test]
    fn observe_remote_lamport_advances_when_remote_is_ahead() {
        let db = Database::open_in_memory().unwrap();
        let new_local = db.observe_remote_lamport(42).unwrap();
        assert_eq!(new_local, 43);
        assert_eq!(db.lamport_clock().unwrap(), 43);
    }

    #[test]
    fn observe_remote_lamport_keeps_advancing_when_local_is_already_ahead() {
        let db = Database::open_in_memory().unwrap();
        for _ in 0..100 { db.bump_lamport_clock().unwrap(); }
        let new_local = db.observe_remote_lamport(7).unwrap();
        assert_eq!(new_local, 101);
        assert_eq!(db.lamport_clock().unwrap(), 101);
    }

    #[test]
    fn observe_remote_lamport_treats_equal_as_max_plus_one() {
        let db = Database::open_in_memory().unwrap();
        for _ in 0..5 { db.bump_lamport_clock().unwrap(); }
        let new_local = db.observe_remote_lamport(5).unwrap();
        assert_eq!(new_local, 6);
    }

    #[test]
    fn observe_remote_lamport_handles_zero() {
        let db = Database::open_in_memory().unwrap();
        let new_local = db.observe_remote_lamport(0).unwrap();
        assert_eq!(new_local, 1);
    }
}

