//! The crash backup's writes and clears: one that fails is kept and
//! tried again until it lands, so the backup mends itself without
//! asking the user anything. Storage that stays broken shows when
//! Save fails.

use std::time::Duration;

use crate::db::{Database, Result, SessionInProgress};

/// How long a failed write or clear waits before it is tried again.
const RETRY_AFTER: Duration = Duration::from_secs(5);

/// One app's backup writes; the app keeps one for its whole life.
#[derive(Debug, Default)]
pub struct BackupRetry {
    /// The newest write that failed, and whether it was the end's hold.
    write: Option<(SessionInProgress, bool)>,
    /// Start texts of discarded sessions whose clear failed.
    clears: Vec<String>,
    /// When the last attempt failed.
    failed_at: Option<Duration>,
}

impl BackupRetry {
    /// Write a session's backup: `hold` keeps an ended one
    /// (`hold_ended_session`), else the running one's time
    /// (`set_session_in_progress`). Clears go first: a discarded
    /// session left behind would be saved into the Log by this write.
    pub fn write(&mut self, db: &Database, snapshot: SessionInProgress, hold: bool, now: Duration) -> Result<bool> {
        let written = self.clear_pending(db).and_then(|()| {
            if hold { db.hold_ended_session(&snapshot) } else { db.set_session_in_progress(&snapshot) }
        });
        // The newest write of the session replaces an older failed one;
        // one for a session saved meanwhile lands as nothing.
        self.write = written.is_err().then_some((snapshot, hold));
        self.attempted(&written, now);
        written
    }

    /// Drop a discarded session's backup; its failed write goes too.
    pub fn clear(&mut self, db: &Database, start_iso: &str, now: Duration) -> Result<()> {
        self.write = None;
        self.clears.push(start_iso.to_string());
        self.flush_clears(db, now)
    }

    /// Try again what failed; callers ask `due` first.
    pub fn retry(&mut self, db: &Database, now: Duration) -> Result<bool> {
        match self.write.take() {
            Some((snapshot, hold)) => self.write(db, snapshot, hold, now),
            None => self.flush_clears(db, now).map(|()| false),
        }
    }

    /// Something failed and `RETRY_AFTER` passed, so a caller polling
    /// often takes the database only then.
    pub fn due(&self, now: Duration) -> bool {
        self.pending() && !self.failed_at.is_some_and(|at| now < at + RETRY_AFTER)
    }

    /// Save stored the session: its failed write is moot. (An Undo of
    /// that save must not find it waiting.)
    pub fn session_saved(&mut self) {
        self.write = None;
        if self.clears.is_empty() {
            self.failed_at = None;
        }
    }

    /// Something waits to be tried again.
    pub fn pending(&self) -> bool {
        self.write.is_some() || !self.clears.is_empty()
    }

    fn flush_clears(&mut self, db: &Database, now: Duration) -> Result<()> {
        let cleared = self.clear_pending(db);
        self.attempted(&cleared, now);
        cleared
    }

    fn clear_pending(&mut self, db: &Database) -> Result<()> {
        while let Some(start_iso) = self.clears.first() {
            db.clear_session_in_progress(start_iso)?;
            self.clears.remove(0);
        }
        Ok(())
    }

    /// Logs the first failure of a run and the write that ends it,
    /// not every attempt of storage that stays broken.
    fn attempted<T>(&mut self, result: &Result<T>, now: Duration) {
        match (result, self.failed_at) {
            (Err(e), None) => crate::diag::log("session.recovery", &format!("backup FAILED, tried again every {}s: {e}", RETRY_AFTER.as_secs())),
            (Ok(_), Some(_)) => crate::diag::log("session.recovery", "backup settled after retrying (written, or its session saved meanwhile)"),
            _ => {}
        }
        self.failed_at = result.is_err().then_some(now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_helpers::sql;
    use crate::SessionMode;

    fn snapshot(start: &str, secs: u32) -> SessionInProgress {
        SessionInProgress {
            start_iso: start.into(),
            accumulated_secs: secs,
            mode: SessionMode::Timer,
            guided_file_name: None,
            label_id: None,
            guided_file_uuid: None,
        }
    }

    /// The app's connection, and a second one (a sync) that can hold
    /// the database locked.
    fn two_connections() -> (tempfile::TempDir, Database, Database) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.db");
        let app = Database::open(&path).unwrap();
        let sync = Database::open(&path).unwrap();
        app.set_busy_timeout(Duration::ZERO).unwrap();
        (dir, app, sync)
    }

    fn lock(sync: &Database) {
        sql(sync, "BEGIN IMMEDIATE; INSERT INTO sync_state (key, value) VALUES ('busy', '1');");
    }

    fn unlock(sync: &Database) {
        sql(sync, "ROLLBACK;");
    }

    const T0: Duration = Duration::from_secs(100);

    #[test]
    fn a_failed_write_is_tried_again_until_it_lands() {
        let (_dir, app, sync) = two_connections();
        let mut backup = BackupRetry::default();
        lock(&sync);
        assert!(backup.write(&app, snapshot("2026-12-06T08:00:00", 60), false, T0).is_err());
        assert!(backup.pending());
        assert!(backup.due(T0 + RETRY_AFTER));
        assert!(backup.retry(&app, T0 + RETRY_AFTER).is_err(), "still locked");
        unlock(&sync);
        assert!(!backup.retry(&app, T0 + 2 * RETRY_AFTER).unwrap());
        assert!(!backup.pending());
        assert_eq!(app.get_session_in_progress().unwrap(), Some(snapshot("2026-12-06T08:00:00", 60)));
        // The end's hold is tried again the same way.
        lock(&sync);
        assert!(backup.write(&app, snapshot("2026-12-06T08:00:00", 600), true, T0).is_err());
        unlock(&sync);
        backup.retry(&app, T0 + RETRY_AFTER).unwrap();
        assert_eq!(app.get_session_in_progress().unwrap().unwrap().accumulated_secs, 600);
    }

    #[test]
    fn a_failed_clear_goes_before_the_next_session() {
        let (_dir, app, sync) = two_connections();
        let mut backup = BackupRetry::default();
        backup.write(&app, snapshot("2026-12-06T08:00:00", 300), false, T0).unwrap();
        lock(&sync);
        assert!(backup.clear(&app, "2026-12-06T08:00:00", T0).is_err());
        assert!(backup.pending());
        unlock(&sync);
        // The next Start comes before any retry.
        assert!(!backup.write(&app, snapshot("2026-12-06T09:00:00", 0), false, T0 + Duration::from_secs(1)).unwrap(), "no kept session saved");
        assert_eq!(crate::db::count_sessions_from_db(&app).unwrap(), 0, "the discarded session is not in the Log");
        assert_eq!(app.get_session_in_progress().unwrap(), Some(snapshot("2026-12-06T09:00:00", 0)));
        assert!(!backup.pending());
    }

    #[test]
    fn a_saved_session_is_not_written_back() {
        let (_dir, app, sync) = two_connections();
        let mut backup = BackupRetry::default();
        lock(&sync);
        assert!(backup.write(&app, snapshot("2026-12-06T08:00:00", 60), true, T0).is_err());
        unlock(&sync);
        // Save stores it (and clears the backup) before the retry.
        let saved = crate::db::Session::started("2026-12-06T08:00:00".into(), 60, None, None, SessionMode::Timer, None, None);
        app.insert_session_counting_local_play(&saved, None).unwrap();
        assert!(!backup.retry(&app, T0 + RETRY_AFTER).unwrap());
        assert!(!backup.pending());
        assert_eq!(app.get_session_in_progress().unwrap(), None, "not brought back");
        // Discarded: its failed write goes with it.
        lock(&sync);
        assert!(backup.write(&app, snapshot("2026-12-06T09:00:00", 60), false, T0).is_err());
        unlock(&sync);
        backup.clear(&app, "2026-12-06T09:00:00", T0).unwrap();
        assert!(!backup.pending());
        assert_eq!(app.get_session_in_progress().unwrap(), None);
    }

    #[test]
    fn an_undone_save_is_not_brought_back() {
        // Auto-Finish saves, the user taps Undo, then the end's failed
        // hold comes due: the session the user undid must stay gone.
        let (_dir, app, sync) = two_connections();
        let mut backup = BackupRetry::default();
        lock(&sync);
        assert!(backup.write(&app, snapshot("2026-12-06T08:00:00", 600), true, T0).is_err());
        unlock(&sync);
        let saved = crate::db::Session::started("2026-12-06T08:00:00".into(), 600, None, None, SessionMode::Timer, None, None);
        let (_, saved) = app.insert_session_counting_local_play(&saved, None).unwrap();
        backup.session_saved();
        app.undo_session_save(saved.uuid.as_str(), None).unwrap();
        assert!(!backup.due(T0 + RETRY_AFTER));
        assert_eq!(app.get_session_in_progress().unwrap(), None);
    }

    #[test]
    fn a_retry_waits_five_seconds() {
        let (_dir, app, sync) = two_connections();
        let mut backup = BackupRetry::default();
        lock(&sync);
        assert!(backup.write(&app, snapshot("2026-12-06T08:00:00", 60), false, T0).is_err());
        unlock(&sync);
        assert!(!backup.due(T0 + Duration::from_secs(2)), "too soon");
        assert!(backup.pending());
        assert!(backup.due(T0 + Duration::from_secs(5)));
        backup.retry(&app, T0 + Duration::from_secs(5)).unwrap();
        assert!(!backup.due(T0 + Duration::from_secs(10)), "nothing left");
    }
}
