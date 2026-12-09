//! One sync attempt, shared by both apps: the account from
//! `sync_state`, the password from the app's keyring, one pass, and
//! its outcome recorded for the status indicator, including the
//! failures that stop a pass before it starts. Meant for a worker
//! thread: it opens its own connection, so a long sync never holds
//! the UI's; SQLite's WAL handles the two connections.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::credentials::KeyringError;
use super::indicator::SyncFailureKey;
use super::settings::{self, LastFailure};
use super::{HttpWebDav, Sync, SyncError, SyncStats, WebDav, WebDavError, REMOTE_BASE_PATH};
use crate::db::{Database, DbError, Refresh};

#[derive(Debug)]
pub enum RunError {
    /// The worker's own connection didn't open, so nothing is recorded.
    OpenDb(DbError),
    /// URL or username empty: sync isn't set up, the status is hidden.
    Unconfigured,
    /// No password stored for the account.
    PasswordMissing,
    /// The keyring couldn't be read, or there is none.
    Keyring(KeyringError),
    /// Database error while reading the account or writing the status.
    Db(DbError),
    /// The pass itself failed.
    Sync(SyncError),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenDb(e) => write!(f, "couldn't open database: {e:?}"),
            Self::Unconfigured => write!(f, "sync isn't set up"),
            Self::PasswordMissing => write!(f, "no password saved"),
            Self::Keyring(KeyringError::Failed(e)) => write!(f, "{e}"),
            Self::Keyring(KeyringError::NoKeyring) => write!(f, "no keyring found"),
            Self::Db(e) => write!(f, "database error: {e:?}"),
            Self::Sync(e) => write!(f, "{e}"),
        }
    }
}

impl From<DbError> for RunError {
    fn from(e: DbError) -> Self { Self::Db(e) }
}

/// The waits before trying again after a network failure: a phone's
/// Wi-Fi and DNS often aren't awake in the first seconds after start.
const NETWORK_RETRY_WAITS: [Duration; 2] = [Duration::from_secs(5), Duration::from_secs(10)];

/// Run one pass of a sync against the database at `db_path`.
/// `new_sync`: true until a pass of this coordinator drain got past
/// opening the database, which raises the sync number and clears it;
/// the drain's later passes and the network retries share that number.
/// `read_password(url, username)` is the app's keyring read.
/// `changed` gets what each try changed at once, a failed one too,
/// so the screens update before a retry's wait.
pub fn run_attempt(
    db_path: &Path,
    sounds_dir: PathBuf,
    guided_dir: PathBuf,
    new_sync: &mut bool,
    mut read_password: impl FnMut(&str, &str) -> Result<Option<String>, KeyringError>,
    changed: impl FnMut(Refresh),
) -> Result<SyncStats, RunError> {
    let db = Database::open_for_sync(db_path).map_err(RunError::OpenDb)?;
    let connect = |url: &str, username: &str| {
        let password = read_password(url, username).map_err(RunError::Keyring)?.ok_or(RunError::PasswordMissing)?;
        Ok(HttpWebDav::new(url, username, &password))
    };
    run_with(&db, sounds_dir, guided_dir, new_sync, connect, std::thread::sleep, changed)
}

/// The pass over any transport: tests pass a fake server and no waits.
/// `connect(url, username)` reads the password and opens the transport.
fn run_with<W: WebDav>(
    db: &Database,
    sounds_dir: PathBuf,
    guided_dir: PathBuf,
    new_sync: &mut bool,
    mut connect: impl FnMut(&str, &str) -> Result<W, RunError>,
    mut wait: impl FnMut(Duration),
    mut changed: impl FnMut(Refresh),
) -> Result<SyncStats, RunError> {
    // A new sync starts before the password or the server can fail, so
    // the follow-ups of a first pass that stopped there share its number.
    let begun = if *new_sync { super::uploads::start_sync(db) } else { Ok(()) };
    let result = begun.map_err(RunError::from).and_then(|()| {
        *new_sync = false;
        let mut waits = NETWORK_RETRY_WAITS.iter();
        loop {
            let mut refresh = Refresh::NONE;
            let result = attempt(db, &sounds_dir, &guided_dir, &mut connect, &mut refresh);
            changed(refresh);
            match (&result, waits.next()) {
                (Err(RunError::Sync(SyncError::WebDav(WebDavError::Network(_)))), Some(&pause)) => {
                    crate::diag::log("sync.attempt", &format!("network error, retrying in {}s", pause.as_secs()));
                    wait(pause);
                }
                _ => break result,
            }
        }
    });
    if let Err(e) = record_outcome(db, &result) {
        // The next pass writes the status again; the outcome is the sync's.
        crate::diag::log("sync.status", &format!("status not stored: {e}"));
    }
    result
}

fn attempt<W: WebDav>(
    db: &Database,
    sounds_dir: &Path,
    guided_dir: &Path,
    connect: &mut impl FnMut(&str, &str) -> Result<W, RunError>,
    refresh: &mut Refresh,
) -> Result<SyncStats, RunError> {
    // Read on every try: a removed or changed account counts at once.
    let account = settings::nextcloud_account_from_db(db)?.ok_or(RunError::Unconfigured)?;
    let webdav = connect(&account.url, &account.username)?;
    settings::adopt_account(db, &account.url, &account.username)?;

    let started = std::time::Instant::now();
    crate::diag::log("sync.attempt", &format!("starting pending={}", db.pending_event_count().unwrap_or(0)));
    let sync = Sync::new(db, &webdav, REMOTE_BASE_PATH, sounds_dir.to_path_buf(), guided_dir.to_path_buf());
    let stats = sync.sync();
    *refresh = sync.refresh();
    let stats = stats.map_err(RunError::Sync)?;
    let total = stats.pulled + stats.pushed;
    if total > 0 {
        let secs = started.elapsed().as_secs_f64().max(0.001);
        crate::diag::log(
            "sync.done",
            &format!(
                "pulled={} pushed={} in {secs:.2}s ({:.1}/s)",
                stats.pulled, stats.pushed, total as f64 / secs,
            ),
        );
    }
    Ok(stats)
}

/// Persist the outcome for the status indicator. Success clears any
/// previous error; a failure leaves the last success time alone, so
/// "synced 3 minutes ago" stays true.
fn record_outcome(db: &Database, result: &Result<SyncStats, RunError>) -> Result<(), RunError> {
    match result {
        Ok(_) => settings::record_successful_sync(db, crate::time::unix_now())?,
        Err(e) => if let Some(failure) = failure(e) {
            settings::record_failure(db, &e.to_string(), failure)?
        },
    }
    Ok(())
}

/// What the status shows for a failed attempt; `None` records nothing
/// (without an account the status is hidden).
fn failure(e: &RunError) -> Option<LastFailure> {
    use LastFailure::Reason;
    Some(match e {
        RunError::OpenDb(_) | RunError::Unconfigured => return None,
        RunError::PasswordMissing => LastFailure::PasswordMissing,
        RunError::Sync(SyncError::RemoteDataLost) => LastFailure::RemoteDataLost,
        RunError::Keyring(KeyringError::Failed(_)) => Reason(Some(SyncFailureKey::Keyring)),
        RunError::Keyring(KeyringError::NoKeyring) => Reason(Some(SyncFailureKey::NoKeyring)),
        RunError::Db(_) | RunError::Sync(SyncError::Db(_)) => Reason(Some(SyncFailureKey::LocalDatabase)),
        RunError::Sync(SyncError::InvalidEvent(_)) => Reason(Some(SyncFailureKey::UnreadableReply)),
        RunError::Sync(SyncError::LocalFile(_)) => Reason(Some(SyncFailureKey::LocalFile)),
        RunError::Sync(SyncError::WebDav(w)) => Reason(Some(w.into())),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::indicator::{state_from_db, status_buttons, StatusButton, SyncIndicatorState};
    use crate::sync::settings::{self, KEY_LAST_SYNC_UNIX_TS};
    use crate::sync::fake::AlwaysErrs;
    use crate::sync::FakeWebDav;

    /// #100: the sync's open waited only the app's 1 s for the lock.
    #[test]
    fn a_sync_starts_while_the_app_holds_a_write() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("meditate.db");
        let app = Database::open(&path).unwrap();
        crate::db::test_helpers::sql(&app, "BEGIN IMMEDIATE");
        let app = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            crate::db::test_helpers::sql(&app, "COMMIT");
        });
        // No account: the attempt stops right after the open.
        let result = run_attempt(&path, PathBuf::new(), PathBuf::new(), &mut true, |_, _| Ok(None), |_| {});
        app.join().unwrap();
        assert!(matches!(result, Err(RunError::Unconfigured)), "{result:?}");
    }

    fn configured_db() -> Database {
        let db = Database::open_in_memory().unwrap();
        settings::set_nextcloud_account(&db, "https://a.example", "me").unwrap();
        db.insert_label("focus").unwrap();
        db
    }

    /// `connect` as the apps build it: the password read, then the server.
    fn connect<W: WebDav + Clone>(
        password: Result<Option<String>, KeyringError>,
        server: &W,
    ) -> impl FnMut(&str, &str) -> Result<W, RunError> + '_ {
        move |_, _| match password.clone() {
            Err(e) => Err(RunError::Keyring(e)),
            Ok(None) => Err(RunError::PasswordMissing),
            Ok(Some(_)) => Ok(server.clone()),
        }
    }

    /// One pass in `dir`'s "s" and "g", with no waits.
    fn pass<W: WebDav + Clone>(
        db: &Database,
        dir: &Path,
        new_sync: &mut bool,
        password: Result<Option<String>, KeyringError>,
        server: &W,
    ) -> Result<SyncStats, RunError> {
        run_with(db, dir.join("s"), dir.join("g"), new_sync, connect(password, server), |_| {}, |_| {})
    }

    /// One sync in `dir`, as a drain's first pass.
    fn sync_once<W: WebDav + Clone>(db: &Database, dir: &Path, server: &W) -> Result<SyncStats, RunError> {
        pass(db, dir, &mut true, Ok(Some("pw".into())), server)
    }

    fn run(db: &Database, password: Result<Option<String>, KeyringError>, server: &FakeWebDav) -> Result<SyncStats, RunError> {
        pass(db, tempfile::tempdir().unwrap().path(), &mut true, password, server)
    }

    fn refresh_of<W: WebDav + Clone>(db: &Database, password: Result<Option<String>, KeyringError>, server: W) -> Refresh {
        let dir = tempfile::tempdir().unwrap();
        let mut all = Refresh::NONE;
        let _ = run_with(db, dir.path().join("s"), dir.path().join("g"), &mut true, connect(password, &server), |_| {}, |r| all |= r);
        all
    }

    #[test]
    fn an_attempt_that_fails_before_the_server_refreshes_nothing() {
        let server = FakeWebDav::new();
        let phone = configured_db();
        phone.insert_label("walking").unwrap();
        run(&phone, Ok(Some("pw".into())), &server).unwrap();

        let laptop = configured_db();
        assert_eq!(refresh_of(&laptop, Ok(None), server.clone()), Refresh::NONE, "no password");
        assert_eq!(refresh_of(&laptop, Err(KeyringError::Failed("locked".into())), server.clone()), Refresh::NONE, "keyring");
        assert_eq!(refresh_of(&laptop, Ok(Some("pw".into())), AlwaysErrs(WebDavError::Network("offline".into()))), Refresh::NONE, "offline");
        let tablet = configured_db();
        let wiped = FakeWebDav::new();
        run(&tablet, Ok(Some("pw".into())), &wiped).unwrap();
        for name in wiped.list_collection("/Meditate/events/").unwrap() {
            wiped.delete(&format!("/Meditate/events/{name}")).unwrap();
        }
        let dir = tempfile::tempdir().unwrap();
        let mut refresh = Refresh::NONE;
        let result = run_with(&tablet, dir.path().join("s"), dir.path().join("g"), &mut true, connect(Ok(Some("pw".into())), &wiped), |_| {}, |r| refresh |= r);
        assert!(matches!(result, Err(RunError::Sync(SyncError::RemoteDataLost))));
        assert_eq!(refresh, Refresh::NONE, "remote data lost");
        assert!(
            refresh_of(&laptop, Ok(Some("pw".into())), Scripted::puts(|_| Some(WebDavError::Unauthorized)).on(&server)).labels,
            "reaching the server brings the phone's label, kept though the upload then fails",
        );
    }

    /// A sync that never started for want of a password only reached
    /// the log: the status kept saying "synced".
    #[test]
    fn a_missing_password_shows_in_the_status() {
        let db = configured_db();
        settings::record_successful_sync(&db, 1_700_000_000).unwrap();
        let server = FakeWebDav::new();
        assert!(matches!(run(&db, Ok(None), &server), Err(RunError::PasswordMissing)));
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::NeedsPassword);
        assert_eq!(server.file_count(), 0);
        assert_eq!(db.get_sync_state(KEY_LAST_SYNC_UNIX_TS, "").unwrap(), "1700000000");
    }

    #[test]
    fn a_keyring_failure_shows_in_the_status() {
        let db = configured_db();
        let server = FakeWebDav::new();
        assert!(matches!(run(&db, Err(KeyringError::Failed("keychain: locked".into())), &server), Err(RunError::Keyring(_))));
        assert_eq!(
            state_from_db(&db, false),
            SyncIndicatorState::Error { reason: Some(SyncFailureKey::Keyring), data_lost: false },
        );
        // Linux without a keyring: the status says how to get one.
        assert!(matches!(run(&db, Err(KeyringError::NoKeyring), &server), Err(RunError::Keyring(KeyringError::NoKeyring))));
        assert_eq!(
            state_from_db(&db, false),
            SyncIndicatorState::Error { reason: Some(SyncFailureKey::NoKeyring), data_lost: false },
        );
    }

    #[test]
    fn without_an_account_nothing_runs_or_shows() {
        let db = Database::open_in_memory().unwrap();
        let server = FakeWebDav::new();
        assert!(matches!(run(&db, Ok(Some("pw".into())), &server), Err(RunError::Unconfigured)));
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::Hidden);
        assert_eq!(settings::last_failure(&db).unwrap(), None);
    }

    #[test]
    fn a_pass_uploads_and_records_its_time() {
        let db = configured_db();
        settings::record_failure(&db, "401 Unauthorized", settings::LastFailure::Reason(None)).unwrap();
        let server = FakeWebDav::new();
        let stats = run(&db, Ok(Some("pw".into())), &server).unwrap();
        assert_eq!(stats.pushed, 1);
        assert_eq!(server.file_count(), 1);
        assert!(matches!(state_from_db(&db, false), SyncIndicatorState::OkWithTs(ts) if ts > 1_700_000_000));
    }

    fn run_broken(db: &Database, error: WebDavError) -> Result<SyncStats, RunError> {
        let dir = tempfile::tempdir().unwrap();
        sync_once(db, dir.path(), &AlwaysErrs(error))
    }

    #[test]
    fn a_failed_pass_records_why_and_keeps_the_last_success() {
        let db = configured_db();
        settings::record_successful_sync(&db, 1_700_000_000).unwrap();
        let result = run_broken(&db, WebDavError::Server { status: 500, body: "boom".into() });
        assert!(matches!(result, Err(RunError::Sync(_))));
        assert_eq!(
            state_from_db(&db, false),
            SyncIndicatorState::Error { reason: Some(SyncFailureKey::Server(Some(500))), data_lost: false },
        );
        assert_eq!(db.get_sync_state(KEY_LAST_SYNC_UNIX_TS, "").unwrap(), "1700000000");
    }

    /// Make writing the status key `key` fail as a full disk would.
    fn refuse_status(db: &Database, key: &str) {
        crate::db::test_helpers::sql(db, &format!(
            "CREATE TRIGGER full BEFORE INSERT ON sync_state WHEN NEW.key = '{key}' BEGIN SELECT RAISE(FAIL, 'disk full'); END;"));
    }

    #[test]
    fn a_failed_status_write_keeps_a_successful_pass() {
        let db = configured_db();
        refuse_status(&db, KEY_LAST_SYNC_UNIX_TS);
        let result = run(&db, Ok(Some("pw".into())), &FakeWebDav::new());
        assert!(result.is_ok(), "{result:?}");
    }

    #[test]
    fn a_failed_status_write_keeps_the_passs_own_error() {
        let db = configured_db();
        refuse_status(&db, settings::KEY_LAST_SYNC_ERROR);
        let result = run_broken(&db, WebDavError::Server { status: 500, body: "boom".into() });
        assert!(matches!(result, Err(RunError::Sync(_))), "{result:?}");
    }

    /// The status showed the English transport text, unreadable on a
    /// phone set to another language.
    #[test]
    fn a_network_failure_records_its_reason() {
        let db = configured_db();
        settings::record_successful_sync(&db, 1_700_000_000).unwrap();
        assert!(run_broken(&db, WebDavError::Network("dns failed".into())).is_err());
        let state = state_from_db(&db, false);
        assert_eq!(state, SyncIndicatorState::Error { reason: Some(SyncFailureKey::Network), data_lost: false });
        assert_eq!(status_buttons(&state), [StatusButton::Preferences, StatusButton::SyncNow]);
        assert_eq!(db.get_sync_state(KEY_LAST_SYNC_UNIX_TS, "").unwrap(), "1700000000");
    }

    #[test]
    fn each_failure_records_its_reason() {
        use SyncFailureKey as K;
        let web = |e: WebDavError| RunError::Sync(SyncError::WebDav(e));
        let cases: Vec<(RunError, SyncFailureKey)> = vec![
            (web(WebDavError::Server { status: 503, body: "<html>".into() }), K::Server(Some(503))),
            (web(WebDavError::from_status(409, None, "")), K::Server(Some(409))),
            (web(WebDavError::RateLimited { retry_after: Some(5) }), K::Server(Some(429))),
            (web(WebDavError::Redirected), K::Redirected),
            (web(WebDavError::ResponseTooLarge { limit: 10 }), K::UnreadableReply),
            (web(WebDavError::MalformedResponse { detail: "not xml".into() }), K::UnreadableReply),
            (RunError::Sync(SyncError::InvalidEvent("batch.json: eof".into())), K::UnreadableReply),
            (web(WebDavError::Unauthorized), K::Unauthorized),
            (web(WebDavError::NotFound), K::Server(Some(404))),
            (RunError::Sync(SyncError::Db(DbError::Decode("x".into()))), K::LocalDatabase),
            (RunError::Db(DbError::Decode("x".into())), K::LocalDatabase),
            (RunError::Keyring(KeyringError::Failed("locked".into())), K::Keyring),
            (RunError::Keyring(KeyringError::NoKeyring), K::NoKeyring),
            (RunError::Sync(SyncError::LocalFile("guided: disk full".into())), K::LocalFile),
        ];
        for (error, expected) in cases {
            let db = configured_db();
            let text = error.to_string();
            record_outcome(&db, &Err(error)).unwrap();
            assert_eq!(
                state_from_db(&db, false),
                SyncIndicatorState::Error { reason: Some(expected), data_lost: false },
                "{text}",
            );
        }
    }

    #[test]
    fn a_wiped_server_opens_the_recovery_and_keeps_the_last_success() {
        let db = configured_db();
        let server = FakeWebDav::new();
        run(&db, Ok(Some("pw".into())), &server).unwrap();
        let ts = db.get_sync_state(KEY_LAST_SYNC_UNIX_TS, "").unwrap();
        for name in server.list_collection("/Meditate/events/").unwrap() {
            server.delete(&format!("/Meditate/events/{name}")).unwrap();
        }
        assert!(matches!(run(&db, Ok(Some("pw".into())), &server), Err(RunError::Sync(SyncError::RemoteDataLost))));
        assert!(matches!(state_from_db(&db, false), SyncIndicatorState::Error { data_lost: true, .. }));
        assert_eq!(db.get_sync_state(KEY_LAST_SYNC_UNIX_TS, "").unwrap(), ts);
    }

    /// After a move to another Nextcloud only new edits went up, so a
    /// new phone there saw almost no history.
    #[test]
    fn the_first_pass_on_a_new_account_uploads_the_whole_history() {
        let db = configured_db();
        run(&db, Ok(Some("pw".into())), &FakeWebDav::new()).unwrap();

        settings::set_nextcloud_account(&db, "https://b.example", "me").unwrap();
        let new_server = FakeWebDav::new();
        let stats = run(&db, Ok(Some("pw".into())), &new_server).unwrap();
        assert_eq!(stats.pushed, 1);

        let fresh = Database::open_in_memory().unwrap();
        crate::sync::Sync::new(&fresh, &new_server, REMOTE_BASE_PATH, PathBuf::new(), PathBuf::new()).pull().unwrap();
        assert_eq!(crate::db::list_labels_from_db(&fresh).unwrap().len(), 1);
    }

    use std::{cell::{Cell, RefCell}, rc::Rc};
    use crate::sync::fake::Scripted;

    fn network() -> WebDavError { WebDavError::Network("offline".into()) }
    fn status(status: u16) -> Option<WebDavError> { Some(WebDavError::from_status(status, None, "")) }
    fn counter() -> Rc<Cell<usize>> { Rc::default() }
    /// Count one more call on `c` and return the new count.
    fn bump(c: &Cell<usize>) -> usize { c.set(c.get() + 1); c.get() }

    /// A configured database with fake's sound and guided file on this
    /// device, in `dir`'s "s" and "g".
    fn with_audio(dir: &Path) -> Database {
        let db = configured_db();
        for d in ["s", "g"] { std::fs::create_dir_all(dir.join(d)).unwrap(); }
        crate::sync::fake::with_audio(&db, &dir.join("s"), &dir.join("g"));
        db
    }

    /// The result's server status, if it failed with one.
    fn status_of(result: &Result<SyncStats, RunError>) -> Option<u16> {
        match result {
            Err(RunError::Sync(SyncError::WebDav(e))) => e.status(),
            _ => None,
        }
    }

    #[test]
    fn a_network_failure_is_tried_again() {
        let db = configured_db();
        let tries = counter();
        let server = Scripted::lists(move || (bump(&tries) == 1).then(network));
        let dir = tempfile::tempdir().unwrap();
        let mut waits = Vec::new();
        let result = run_with(&db, dir.path().join("s"), dir.path().join("g"), &mut true, connect(Ok(Some("pw".into())), &server), |d| waits.push(d), |_| {});
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(waits, [Duration::from_secs(5)]);
        assert!(matches!(state_from_db(&db, false), SyncIndicatorState::OkWithTs(_)));
    }

    #[test]
    fn a_lasting_failure_is_not_tried_again() {
        let db = configured_db();
        let tries = counter();
        let t = tries.clone();
        let server = Scripted::lists(move || { bump(&t); Some(WebDavError::Unauthorized) });
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(sync_once(&db, dir.path(), &server), Err(RunError::Sync(_))));
        assert_eq!(tries.get(), 1);
    }

    #[test]
    fn a_retry_stops_when_the_account_is_gone() {
        let db = configured_db();
        let server = Scripted::lists(|| Some(network()));
        let dir = tempfile::tempdir().unwrap();
        let mut waits = 0;
        let result = run_with(&db, dir.path().join("s"), dir.path().join("g"), &mut true, connect(Ok(Some("pw".into())), &server), |_| {
            waits += 1;
            settings::set_nextcloud_account(&db, "", "").unwrap(); // removed during the wait
        }, |_| {});
        assert!(matches!(result, Err(RunError::Unconfigured)), "{result:?}");
        assert_eq!(waits, 1);
        assert_eq!(state_from_db(&db, false), SyncIndicatorState::Hidden);
    }

    #[test]
    fn a_retry_keeps_what_the_first_try_pulled() {
        let shared = FakeWebDav::new();
        let phone = configured_db();
        phone.insert_label("walking").unwrap();
        run(&phone, Ok(Some("pw".into())), &shared).unwrap();

        let laptop = configured_db();
        let puts = counter();
        let p = puts.clone();
        let server = Scripted::puts(move |_| (bump(&p) == 1).then(network)).on(&shared);
        let dir = tempfile::tempdir().unwrap();
        let seen = RefCell::new(Vec::new());
        let result = run_with(&laptop, dir.path().join("s"), dir.path().join("g"), &mut true, connect(Ok(Some("pw".into())), &server),
            |_| seen.borrow_mut().push("wait"),
            |r| if r.labels { seen.borrow_mut().push("labels") });
        assert!(result.is_ok(), "{result:?}");
        assert_eq!(seen.borrow()[..2], ["labels", "wait"], "the screens refresh before the wait");
    }

    #[test]
    fn a_retry_neither_resends_nor_parks_a_failed_file() {
        let dir = tempfile::tempdir().unwrap();
        let db = with_audio(dir.path());
        let (sound_puts, guided_puts) = (counter(), counter());
        let (s, g) = (sound_puts.clone(), guided_puts.clone());
        let server = Scripted::puts(move |p| {
            if p.contains("/sounds/") { bump(&s); return status(503); }
            (p.contains("/guided/") && bump(&g) == 1).then(network)
        });
        let result = sync_once(&db, dir.path(), &server);
        assert_eq!(status_of(&result), Some(503), "{result:?}");
        assert_eq!(sound_puts.get(), 1, "sent once in that sync");
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap(), []);
    }

    #[test]
    fn a_network_failure_does_not_count_against_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let db = with_audio(dir.path());
        let answer = Rc::new(RefCell::new(status(504)));
        let a = answer.clone();
        let server = Scripted::puts(move |p| if p.contains("/sounds/") { a.borrow().clone() } else { None });
        assert_eq!(status_of(&sync_once(&db, dir.path(), &server)), Some(504));
        *answer.borrow_mut() = Some(network());
        assert!(sync_once(&db, dir.path(), &server).is_err());
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap(), [], "still failed once");
        *answer.borrow_mut() = status(504);
        sync_once(&db, dir.path(), &server).unwrap();
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap().len(), 1, "the 504 in the sync after parks it");
    }

    #[test]
    fn a_server_error_in_two_syncs_parks_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let db = with_audio(dir.path());
        let sound_puts = counter();
        let s = sound_puts.clone();
        let server = Scripted::puts(move |p| if p.contains("/sounds/") { bump(&s); status(504) } else { None });
        assert_eq!(status_of(&sync_once(&db, dir.path(), &server)), Some(504));
        sync_once(&db, dir.path(), &server).unwrap();
        assert!(matches!(
            state_from_db(&db, false),
            SyncIndicatorState::NotSynced(files) if files.len() == 1 && files[0].name == "Gong"
        ));
        sync_once(&db, dir.path(), &server).unwrap();
        assert_eq!(sound_puts.get(), 2, "later syncs don't send it");
        crate::sync::indicator::sync_now(&db).unwrap();
        let _ = sync_once(&db, dir.path(), &server);
        assert_eq!(sound_puts.get(), 3, "until Sync Now");
    }

    #[test]
    fn a_follow_up_pass_is_the_same_sync() {
        let dir = tempfile::tempdir().unwrap();
        let db = with_audio(dir.path());
        let sound_puts = counter();
        let s = sound_puts.clone();
        let server = Scripted::puts(move |p| if p.contains("/sounds/") { bump(&s); status(503) } else { None });
        assert_eq!(status_of(&sync_once(&db, dir.path(), &server)), Some(503));
        let follow_up = pass(&db, dir.path(), &mut false, Ok(Some("pw".into())), &server);
        assert_eq!(status_of(&follow_up), Some(503), "{follow_up:?}");
        assert_eq!(sound_puts.get(), 1, "not sent again");
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap(), []);
    }

    #[test]
    fn a_first_pass_that_stops_early_still_starts_a_sync() {
        let dir = tempfile::tempdir().unwrap();
        let db = with_audio(dir.path());
        let sound_puts = counter();
        let s = sound_puts.clone();
        let server = Scripted::puts(move |p| if p.contains("/sounds/") { bump(&s); status(503) } else { None });
        assert_eq!(status_of(&sync_once(&db, dir.path(), &server)), Some(503));
        let mut new_sync = true;
        assert!(matches!(pass(&db, dir.path(), &mut new_sync, Err(KeyringError::Failed("locked".into())), &server), Err(RunError::Keyring(_))));
        pass(&db, dir.path(), &mut new_sync, Ok(Some("pw".into())), &server).unwrap();
        assert_eq!(sound_puts.get(), 2, "the follow-up belongs to the new sync and sends the sound");
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap().len(), 1, "its second failing sync");
    }

    #[test]
    fn a_pass_that_cant_open_the_database_starts_no_sync() {
        let dir = tempfile::tempdir().unwrap();
        let mut new_sync = true;
        let result = run_attempt(dir.path(), dir.path().join("s"), dir.path().join("g"), &mut new_sync, |_, _| Ok(Some("pw".into())), |_| {});
        assert!(matches!(result, Err(RunError::OpenDb(_))), "{result:?}");
        assert!(new_sync, "the drain's next pass starts the sync");
        let db = configured_db();
        let before = crate::sync::uploads::current_sync(&db).unwrap();
        pass(&db, dir.path(), &mut new_sync, Ok(Some("pw".into())), &FakeWebDav::new()).unwrap();
        assert_eq!(crate::sync::uploads::current_sync(&db).unwrap(), before + 1);
    }
}
