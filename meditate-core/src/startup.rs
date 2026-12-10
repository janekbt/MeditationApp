//! The apps' database start: one sequence for both, so they can't
//! drift (seeding, the crash rescue, the leftover-file sweep).

use std::path::Path;

use crate::db::{Database, FinalizedSession};
use crate::format::DbOpenFailureKey;

/// What went wrong at startup without stopping it; each app says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartupNotice {
    /// A default (labels, presets, patterns, phases, bells) is missing;
    /// the next start tries again.
    DefaultsMissing,
    /// The session left by a crash couldn't be saved; it is kept.
    RecoveryFailed,
}

/// The open database and what the start found.
pub struct Opened {
    pub db: Database,
    /// The session a crash left, now in the Log (for the Undo notice).
    pub recovered: Option<FinalizedSession>,
    pub notices: Vec<StartupNotice>,
}

/// Open the app's database at `path`: seed, rescue a crashed session,
/// delete leftover files. `bell_path` gives a bundled bell file's path;
/// `bell_files_ok` is false when the app couldn't put those files in place.
pub fn open_for_app(
    path: &Path,
    bell_path: impl Fn(&str) -> String,
    bell_files_ok: bool,
    sounds_dir: &Path,
    guided_dir: &Path,
) -> Result<Opened, DbOpenFailureKey> {
    if let Some(parent) = path.parent() {
        if let Err(e) = std::fs::create_dir_all(parent) {
            crate::diag::log("db.open", &format!("FAILED mkdir {}: {e}", parent.display()));
            return Err(DbOpenFailureKey::Other);
        }
    }
    let db = Database::open(path).map_err(|e| {
        crate::diag::log("db.open", &format!("FAILED path={} err={e:?}", path.display()));
        crate::format::db_open_failure_key(&e)
    })?;
    let mut notices = Vec::new();
    // Each on its own: one failure doesn't skip the others.
    let bells = ("bell_sounds", db.seed_bundled_bell_sounds(&bell_path));
    let rest = crate::db::NON_AUDIO_SEEDS.iter().map(|(what, seed)| (*what, seed(&db)));
    let mut failed = !bell_files_ok;
    for (what, result) in std::iter::once(bells).chain(rest) {
        if let Err(e) = result {
            crate::diag::log("db.seed", &format!("{what} FAILED: {e:?}"));
            failed = true;
        }
    }
    if failed {
        notices.push(StartupNotice::DefaultsMissing);
    }
    let recovered = rescue(&db, &mut notices);
    // What an interrupted import or download left behind, before the first sync.
    match crate::audio_files::remove_orphan_files(&db, sounds_dir, guided_dir) {
        Ok(0) => {}
        Ok(n) => crate::diag::log("files.orphans", &format!("removed {n}")),
        Err(e) => crate::diag::log("files.orphans", &format!("FAILED: {e:?}")),
    }
    // The start's own writes are no change to show or sync.
    db.take_committed();
    crate::diag::log("db.open", &format!("ok path={}", path.display()));
    Ok(Opened { db, recovered, notices })
}

/// Save the session a lost screen or a crash left, saying so in
/// `notices` when it can't be saved (it is kept for the next try).
pub fn rescue(db: &Database, notices: &mut Vec<StartupNotice>) -> Option<FinalizedSession> {
    match db.finalize_session_in_progress() {
        Ok(found) => {
            if let Some(r) = &found {
                crate::diag::log("session.recovery", &format!("finalised uuid={} duration_secs={}", r.session_uuid, r.duration_secs));
            }
            found
        }
        Err(e) => {
            crate::diag::log("session.recovery", &format!("finalize FAILED: {e:?}"));
            notices.push(StartupNotice::RecoveryFailed);
            None
        }
    }
}

/// Whether the database file at `path` reads without damage. Run beside
/// the app at each start; a check that can't run counts as healthy.
pub fn integrity_ok(path: &Path) -> bool {
    use rusqlite::ErrorCode;
    let check = read_only(path).and_then(|conn| conn.query_row("PRAGMA quick_check", [], |row| row.get::<_, String>(0)));
    match check {
        Ok(ok) if ok == "ok" => true,
        Ok(problem) => {
            crate::diag::log("db.integrity_check", &format!("failed: {problem}"));
            false
        }
        Err(e) if matches!(e.sqlite_error_code(), Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)) => {
            crate::diag::log("db.integrity_check", &format!("failed: {e}"));
            false
        }
        Err(e) => {
            crate::diag::log("db.integrity_check", &format!("couldn't run: {e}"));
            true
        }
    }
}

/// The language picked on this device, read before the app opens its
/// database (Linux sets up gettext first). Read-only: no file or no row
/// reads as System (`None`); a failed read too, and it is logged.
pub fn language(path: &Path) -> Option<&'static str> {
    use rusqlite::OptionalExtension;
    if !path.exists() {
        return None;
    }
    let read = read_only(path).and_then(|conn| {
        conn.query_row("SELECT value FROM sync_state WHERE key = ?1", [crate::settings_keys::LANGUAGE_KEY], |row| row.get::<_, String>(0))
            .optional()
    });
    match read {
        Ok(code) => crate::settings_keys::known_language(&code?),
        Err(e) => {
            crate::diag::log("language.read", &format!("failed: {e}"));
            None
        }
    }
}

/// `path` opened read-only, before the app opens it, waiting for a
/// writer as sync does.
fn read_only(path: &Path) -> rusqlite::Result<rusqlite::Connection> {
    let conn = rusqlite::Connection::open_with_flags(path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(crate::db::SYNC_BUSY_TIMEOUT)?;
    Ok(conn)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{SessionInProgress, SessionMode};

    struct Dirs {
        _tmp: tempfile::TempDir,
        db: std::path::PathBuf,
        sounds: std::path::PathBuf,
        guided: std::path::PathBuf,
    }

    fn dirs() -> Dirs {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("meditate").join("meditate.db");
        let sounds = tmp.path().join("sounds");
        let guided = tmp.path().join("guided");
        Dirs { db, sounds, guided, _tmp: tmp }
    }

    fn open(d: &Dirs) -> Opened {
        open_for_app(&d.db, |file| format!("/bells/{file}"), true, &d.sounds, &d.guided)
            .unwrap_or_else(|_| panic!("open failed"))
    }

    #[test]
    fn the_language_is_read_before_the_app_opens() {
        let d = dirs();
        assert_eq!(language(&d.db), None, "first start");
        assert!(!d.db.exists(), "reading creates no database");
        let opened = open(&d);
        assert_eq!(language(&d.db), None, "nothing picked");
        crate::settings_keys::set_language(&opened.db, Some("de")).unwrap();
        drop(opened);
        let before = std::fs::read(&d.db).unwrap();
        assert_eq!(language(&d.db), Some("de"));
        assert_eq!(std::fs::read(&d.db).unwrap(), before, "the database is left as it was");
    }

    fn sql(d: &Dirs, sql: &str) {
        rusqlite::Connection::open(&d.db).unwrap().execute_batch(sql).unwrap();
    }

    fn count(d: &Dirs, table: &str) -> i64 {
        rusqlite::Connection::open(&d.db)
            .unwrap()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    fn crashed_session() -> SessionInProgress {
        SessionInProgress {
            start_iso: "2026-12-04T07:00:00".into(),
            accumulated_secs: 600,
            mode: SessionMode::Timer,
            guided_file_name: None,
            label_id: None,
            guided_file_uuid: None,
        }
    }

    #[test]
    fn a_first_start_seeds_everything() {
        let d = dirs();
        std::fs::create_dir_all(&d.sounds).unwrap();
        let orphan = d.sounds.join("0b0c3a52-6a3c-4c2e-9d55-111111111111.ogg");
        std::fs::write(&orphan, b"x").unwrap();
        let opened = open(&d);
        assert!(opened.notices.is_empty());
        drop(opened);
        assert!(!orphan.exists(), "a file no bell owns is swept");
        assert_eq!(count(&d, "labels"), 3, "the default labels");
        assert!(count(&d, "presets") >= 1, "the default presets");
        assert_eq!(count(&d, "vibration_patterns"), 5, "the bundled patterns");
        assert_eq!(count(&d, "box_breath_phases"), 4, "the box-breath phases");
        assert_eq!(count(&d, "bell_sounds"), 16, "the bundled bells and breath sounds");
        let path: String = rusqlite::Connection::open(&d.db)
            .unwrap()
            .query_row("SELECT file_path FROM bell_sounds WHERE file_path LIKE '%bowl.ogg'", [], |r| r.get(0))
            .unwrap();
        assert_eq!(path, "/bells/bowl.ogg", "the app's path for a bundled bell");
    }

    #[test]
    fn a_newer_database_is_refused_untouched() {
        let d = dirs();
        drop(open(&d));
        sql(&d, "PRAGMA user_version = 999;");
        let sessions = count(&d, "sessions");
        let before = std::fs::read(&d.db).unwrap();
        let refused = open_for_app(&d.db, |f| f.to_string(), true, &d.sounds, &d.guided);
        assert!(matches!(refused, Err(DbOpenFailureKey::SchemaTooNew { db: 999, .. })));
        assert_eq!(std::fs::read(&d.db).unwrap(), before, "nothing written");
        assert_eq!(count(&d, "sessions"), sessions);
    }

    #[test]
    fn a_release_database_opens_unchanged() {
        let d = dirs();
        std::fs::create_dir_all(d.db.parent().unwrap()).unwrap();
        sql(&d, include_str!("db/fixtures/schema_v26_11_1.sql"));
        sql(&d, "PRAGMA user_version = 1;
            INSERT INTO sync_state (key, value) VALUES ('cache_schema_version', '2');
            INSERT INTO sessions (start_iso, duration_secs, mode, uuid)
                VALUES ('2026-10-01T07:00:00', 1200, 'timer', 's1');");
        let opened = open(&d);
        assert!(opened.notices.is_empty());
        let sessions = crate::db::list_sessions_from_db(&opened.db).unwrap();
        assert_eq!(sessions.len(), 1);
        assert_eq!(sessions[0].1.duration_secs, 1200);
    }

    #[test]
    fn a_failed_seed_opens_and_is_tried_again() {
        let d = dirs();
        std::fs::create_dir_all(d.db.parent().unwrap()).unwrap();
        drop(Database::open(&d.db).unwrap());
        sql(&d, "CREATE TRIGGER no_labels BEFORE INSERT ON labels BEGIN SELECT RAISE(ABORT, 'no'); END;");
        let opened = open(&d);
        assert_eq!(opened.notices, vec![StartupNotice::DefaultsMissing]);
        drop(opened);
        // The app's bell files missing too: still one notice.
        let both = open_for_app(&d.db, |f| f.to_string(), false, &d.sounds, &d.guided).unwrap_or_else(|_| panic!("open failed"));
        assert_eq!(both.notices, vec![StartupNotice::DefaultsMissing]);
        drop(both);
        assert_eq!(count(&d, "labels"), 0);
        assert_eq!(count(&d, "vibration_patterns"), 5, "the other defaults still came");
        assert_eq!(count(&d, "bell_sounds"), 16);
        sql(&d, "DROP TRIGGER no_labels;");
        let again = open(&d);
        assert!(again.notices.is_empty());
        drop(again);
        let files = open_for_app(&d.db, |f| f.to_string(), false, &d.sounds, &d.guided).unwrap_or_else(|_| panic!("open failed"));
        assert_eq!(files.notices, vec![StartupNotice::DefaultsMissing], "only the bell files missing");
        drop(files);
        assert_eq!(count(&d, "labels"), 3, "tried again at the next start");
    }

    #[test]
    fn a_failed_rescue_keeps_the_session_for_the_next_start() {
        let d = dirs();
        drop(open(&d));
        Database::open(&d.db).unwrap().set_session_in_progress(&crashed_session()).unwrap();
        sql(&d, "CREATE TRIGGER no_sessions BEFORE INSERT ON sessions BEGIN SELECT RAISE(ABORT, 'no'); END;");
        let opened = open(&d);
        assert_eq!(opened.notices, vec![StartupNotice::RecoveryFailed]);
        assert!(opened.recovered.is_none());
        assert_eq!(opened.db.get_session_in_progress().unwrap(), Some(crashed_session()), "kept");
        drop(opened);
        sql(&d, "DROP TRIGGER no_sessions;");
        let again = open(&d);
        assert_eq!(again.recovered.map(|r| r.duration_secs), Some(600), "saved at the next start");
        assert_eq!(count(&d, "sessions"), 1);
    }

    #[test]
    fn a_rebuilt_screen_saves_the_session_its_old_screen_held() {
        // Android rebuilds its screen in the same process: the session
        // on the old screen's Done page is gone with it, its row stays.
        let d = dirs();
        let opened = open(&d);
        opened.db.hold_ended_session(&crashed_session()).unwrap();
        let mut notices = Vec::new();
        let rescued = rescue(&opened.db, &mut notices);
        assert_eq!(rescued.map(|r| r.duration_secs), Some(600));
        assert!(notices.is_empty());
        assert_eq!(opened.db.get_session_in_progress().unwrap(), None);
        assert_eq!(crate::db::list_sessions_from_db(&opened.db).unwrap().len(), 1);
    }

    #[test]
    fn a_rebuilt_screen_whose_rescue_failed_keeps_the_old_session() {
        // The next session saves the old screen's session first instead
        // of overwriting it.
        let d = dirs();
        let opened = open(&d);
        opened.db.hold_ended_session(&crashed_session()).unwrap();
        sql(&d, "CREATE TRIGGER no_sessions BEFORE INSERT ON sessions BEGIN SELECT RAISE(ABORT, 'no'); END;");
        let mut notices = Vec::new();
        assert!(rescue(&opened.db, &mut notices).is_none());
        assert_eq!(notices, vec![StartupNotice::RecoveryFailed]);
        sql(&d, "DROP TRIGGER no_sessions;");
        let next = SessionInProgress { start_iso: "2026-12-04T10:00:00".into(), ..crashed_session() };
        assert!(opened.db.set_session_in_progress(&next).unwrap(), "the kept session saved first");
        assert_eq!(crate::db::list_sessions_from_db(&opened.db).unwrap().len(), 1);
    }

    #[test]
    fn the_file_check_finds_a_damaged_page() {
        let d = dirs();
        let opened = open(&d);
        for i in 0..500 {
            opened
                .db
                .set_setting(&format!("filler_{i}"), &"x".repeat(200))
                .unwrap();
        }
        drop(opened);
        // Fold the WAL into the file, so the damage below hits real pages.
        sql(&d, "PRAGMA wal_checkpoint(TRUNCATE);");
        assert!(integrity_ok(&d.db), "healthy");
        assert!(integrity_ok(&d.db.with_file_name("missing.db")), "a missing file is no damage");

        let mut bytes = std::fs::read(&d.db).unwrap();
        let page = 4096;
        let middle = (bytes.len() / page / 2) * page;
        bytes[middle..middle + page].fill(0xA5);
        std::fs::write(&d.db, bytes).unwrap();
        assert!(!integrity_ok(&d.db), "damaged");
    }
}
