//! Which guided file Setup shows after the library changed.

/// What Setup does with its guided file after a rename, a delete, an
/// Undo or a sync.
#[derive(Debug, PartialEq, Eq)]
enum Follow {
    /// Nothing to do, or the library can't be read right now.
    Keep,
    /// Show library file `uuid` (again): the selected file is still
    /// there (a rename), or the one a delete cleared is back (Undo).
    Show(String),
    /// The selected file is gone: clear the selection and remember it.
    Clear,
}

/// `selected`: the library file selected, if any. `other_pick`: an
/// Open File or Local Folder file is the current pick. `cleared`: the
/// file a delete cleared. `exists` looks a file up; `None` when the
/// library can't be read, which never clears anything.
fn follow_selection(
    selected: Option<&str>,
    other_pick: bool,
    cleared: Option<&str>,
    exists: impl Fn(&str) -> Option<bool>,
) -> Follow {
    match selected {
        Some(uuid) => match exists(uuid) {
            Some(true) => Follow::Show(uuid.to_string()),
            Some(false) => Follow::Clear,
            None => Follow::Keep,
        },
        None if other_pick => Follow::Keep,
        None => match cleared {
            Some(uuid) if exists(uuid) == Some(true) => Follow::Show(uuid.to_string()),
            _ => Follow::Keep,
        },
    }
}

/// The Guided file chosen last, per device (`sync_state`, never
/// synced: a local file only exists here). Holds the Starred Files key.
const REMEMBERED_KEY: &str = "guided_chosen";

/// Remember the chosen file, or forget it (`None`: nothing chosen or a
/// one-off Open File pick).
pub fn remember_guided(db: &crate::db::Database, chosen: Option<&crate::local_folder::StarredGuidedId>) -> crate::db::Result<()> {
    let key = chosen.map(|c| c.key()).unwrap_or_default();
    // Nothing chosen and nothing stored: no write (a missing key is "").
    if key.is_empty() && db.get_sync_state(REMEMBERED_KEY, "")?.is_empty() {
        return Ok(());
    }
    db.set_sync_state(REMEMBERED_KEY, &key)
}

/// The remembered file to choose at start: a library file that still
/// exists, or a local file found in the current folder with its length
/// read. Anything else chooses nothing.
pub fn remembered_guided_from_db(db: &crate::db::Database) -> crate::db::Result<Option<crate::local_folder::StarredGuidedId>> {
    use crate::local_folder::StarredGuidedId;
    let key = db.get_sync_state(REMEMBERED_KEY, "")?;
    if key.is_empty() {
        return Ok(None);
    }
    let id = StarredGuidedId::from_key(&key);
    let usable = match &id {
        StarredGuidedId::Library(uuid) => crate::db::find_guided_file_by_uuid_from_db(db, uuid)?.is_some(),
        StarredGuidedId::Local(local) => {
            let (Some(file), Some(root)) = (crate::db::find_local_file_from_db(db, *local)?, crate::db::local_folder_from_db(db)?) else {
                return Ok(None);
            };
            !file.missing && file.root == root && file.duration_secs.is_some()
        }
    };
    Ok(usable.then_some(id))
}

/// The Guided file Setup shows: a library file, a Local Folder file or
/// a one-off Open File pick, always with its length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidedPick {
    pub name: String,
    /// A library file: this device's copy. Open File: the picked file.
    /// A Local Folder file: its path under `local.root`.
    pub path: String,
    pub duration_secs: u32,
    /// A library file's uuid, which a saved session records.
    pub uuid: Option<String>,
    pub local: Option<LocalRef>,
}

/// A Local Folder pick's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRef {
    /// The row, whose play a saved session counts.
    pub id: i64,
    /// Its folder, as the current file shows it.
    pub folder: String,
    /// The chosen folder it belongs to, so a later folder change can't
    /// make Start play another folder's file.
    pub root: String,
}

/// An Open File pick whose length is being read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reading {
    pub name: String,
    pub path: String,
}

impl GuidedPick {
    pub fn from_library(f: &crate::db::GuidedFile, guided_dir: &std::path::Path) -> Self {
        Self {
            name: f.name.clone(),
            path: crate::audio_files::guided_file_path(guided_dir, f.uuid.as_str()).to_string_lossy().into_owned(),
            duration_secs: f.duration_secs,
            uuid: Some(f.uuid.to_string()),
            local: None,
        }
    }

    /// `None` for a file the last scan didn't find, whose length isn't
    /// read, or of another folder than `current_root`.
    pub fn from_local(f: &crate::db::LocalGuidedFile, current_root: Option<&str>) -> Option<Self> {
        use crate::local_folder::{file_name, folder_label};
        let secs = f.duration_secs.filter(|_| !f.missing && current_root == Some(f.root.as_str()))?;
        Some(Self {
            name: file_name(&f.rel_path).to_string(),
            path: f.rel_path.clone(),
            duration_secs: secs,
            uuid: None,
            local: Some(LocalRef { id: f.id, folder: folder_label(&f.rel_path), root: f.root.clone() }),
        })
    }

    pub fn from_open_file(name: String, path: String, duration_secs: u32) -> Self {
        Self { name, path, duration_secs, uuid: None, local: None }
    }

    /// The Starred Files key; `None` for an Open File pick.
    pub fn key(&self) -> Option<crate::local_folder::StarredGuidedId> {
        use crate::local_folder::StarredGuidedId;
        self.uuid.clone().map(StarredGuidedId::Library).or(self.local.as_ref().map(|l| StarredGuidedId::Local(l.id)))
    }
}

/// The Guided choice on Setup: the pick, the library file a delete
/// cleared so its Undo can select it again, and an Open File pick
/// whose length is being read.
#[derive(Debug, Default)]
pub struct GuidedChoice {
    pick: Option<GuidedPick>,
    cleared: Option<String>,
    /// Shown, and Start and Import wait, while its length is read; the
    /// choice under it stays as it was (followed, remembered).
    reading: Option<Reading>,
    /// The Duration set for the chosen file; any new choice drops it.
    session_secs: u32,
}

impl GuidedChoice {
    /// The session's length: the Duration set for this file, never below
    /// its length; the file's length until one is set. None without a
    /// file to play (none, still read, or 0 s): nothing to set then.
    pub fn session_secs(&self) -> Option<u32> {
        self.pick().filter(|p| p.duration_secs > 0).map(|p| self.session_secs.max(p.duration_secs))
    }

    /// Set the Duration for the chosen file.
    pub fn set_session_secs(&mut self, secs: u32) {
        self.session_secs = secs;
    }

    /// The Open File pick, now imported into the library as `pick`: the
    /// same file, so it keeps its Duration.
    pub fn imported(&mut self, pick: GuidedPick) {
        let secs = self.session_secs;
        self.select(Some(pick));
        self.session_secs = secs;
    }

    /// The file Start plays; none while an Open File pick is read.
    pub fn pick(&self) -> Option<&GuidedPick> {
        self.pick.as_ref().filter(|_| self.reading.is_none())
    }

    /// The Open File pick being read, which Setup shows instead.
    pub fn reading(&self) -> Option<&Reading> {
        self.reading.as_ref()
    }

    /// Show `pick` (or nothing).
    pub fn select(&mut self, pick: Option<GuidedPick>) {
        // A new choice: an Undo of an older delete no longer selects that file.
        self.cleared = None;
        self.reading = None;
        // Every choice starts at the file's length; nothing is remembered.
        self.session_secs = 0;
        self.pick = pick;
    }

    /// Show an Open File pick while its length is read; the choice
    /// under it shows again if it can't be.
    pub fn open_file(&mut self, name: String, path: String) {
        self.reading = Some(Reading { name, path });
    }

    /// The length of Open File pick `path` was read (`Some`) or
    /// couldn't be. True when that pick was the one waiting.
    pub fn open_file_read(&mut self, path: &str, secs: Option<u32>) -> bool {
        if self.reading.as_ref().is_none_or(|r| r.path != path) {
            return false;
        }
        let Some(read) = self.reading.take() else { return false };
        if let Some(secs) = secs {
            self.select(Some(GuidedPick::from_open_file(read.name, read.path, secs)));
        }
        true
    }

    /// Follow a rename, delete, Undo or sync of the library. True when
    /// the pick changed and Setup must show it again.
    pub fn follow(&mut self, db: &crate::db::Database, guided_dir: &std::path::Path) -> bool {
        // The row the rule looked up last: `Show` names that one.
        let found = std::cell::RefCell::new(None);
        let exists = |uuid: &str| {
            let row = crate::db::find_guided_file_by_uuid_from_db(db, uuid).ok()?;
            let there = row.is_some();
            *found.borrow_mut() = row;
            Some(there)
        };
        let selected = self.pick.as_ref().and_then(|p| p.uuid.clone());
        let other_pick = selected.is_none() && self.pick.is_some();
        match follow_selection(selected.as_deref(), other_pick, self.cleared.as_deref(), exists) {
            Follow::Keep => false,
            Follow::Show(_) => {
                let Some(f) = found.take() else { return false };
                let shown = Some(GuidedPick::from_library(&f, guided_dir));
                self.cleared = None;
                std::mem::replace(&mut self.pick, shown) != self.pick
            }
            Follow::Clear => {
                self.pick = None;
                self.session_secs = 0;
                self.cleared = selected;
                true
            }
        }
    }

    /// The file chosen last on this device, for the start.
    pub fn restore(&mut self, db: &crate::db::Database, guided_dir: &std::path::Path) -> crate::db::Result<()> {
        use crate::local_folder::StarredGuidedId;
        let pick = match remembered_guided_from_db(db)? {
            Some(StarredGuidedId::Library(uuid)) => crate::db::find_guided_file_by_uuid_from_db(db, &uuid)?
                .map(|f| GuidedPick::from_library(&f, guided_dir)),
            Some(StarredGuidedId::Local(id)) => {
                let root = crate::db::local_folder_from_db(db)?;
                crate::db::find_local_file_from_db(db, id)?.and_then(|f| GuidedPick::from_local(&f, root.as_deref()))
            }
            None => None,
        };
        self.select(pick);
        Ok(())
    }

    /// The mode and file this device had last, read back at start: the
    /// mode, and whether the stored choice was read whole. Only then may
    /// a shown mode or file write over it (a failed read writes nothing).
    /// No `guided_dir`: the file isn't read back, so not whole.
    pub fn restore_last(&mut self, db: &crate::db::Database, guided_dir: Option<&std::path::Path>) -> crate::db::Result<(crate::db::SessionMode, bool)> {
        // The mode first: a file is chosen only once both read.
        let mode = crate::settings_keys::last_mode_from_db(db)?;
        let Some(dir) = guided_dir else { return Ok((mode, false)) };
        self.restore(db, dir)?;
        Ok((mode, true))
    }

    /// Remember what is shown, for the next start (`remember_guided`).
    pub fn remember(&self, db: &crate::db::Database) -> crate::db::Result<()> {
        remember_guided(db, self.pick.as_ref().and_then(GuidedPick::key).as_ref())
    }
}

/// Delete guided file `uuid` with Undo: its row goes, its audio stays
/// for the Undo offer. The row to restore, pointing at this device's
/// copy; `None` when it was already gone.
pub fn delete_for_undo(db: &crate::db::Database, uuid: &str, guided_dir: &std::path::Path) -> crate::db::Result<Option<crate::db::GuidedFile>> {
    let Some(file) = crate::db::find_guided_file_by_uuid_from_db(db, uuid)? else {
        return Ok(None);
    };
    db.delete_guided_file(uuid)?;
    // The local copy, not the stored path (another device's after a sync).
    let file_path = crate::audio_files::guided_file_path(guided_dir, uuid).to_string_lossy().into_owned();
    Ok(Some(crate::db::GuidedFile { file_path, ..file }))
}

/// Undo of `delete_for_undo`. A name taken meanwhile ends it: the
/// delete stands and the kept audio goes. Any other error keeps the
/// audio for another offer.
pub fn undo_delete(db: &crate::db::Database, file: &crate::db::GuidedFile) -> crate::db::Result<()> {
    let restored = db.restore_guided_file(file).map(drop);
    if let Err(crate::db::DbError::DuplicateGuidedFile(_)) = restored {
        drop_deleted(file);
    }
    restored
}

/// The Undo offer ended untaken: the kept audio goes.
pub fn drop_deleted(file: &crate::db::GuidedFile) {
    let _ = std::fs::remove_file(&file.file_path);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_helpers::unsent;
    use crate::db::Database;
    use crate::local_folder::StarredGuidedId;

    #[test]
    fn the_guided_duration_starts_at_the_file_and_never_goes_below() {
        let mut choice = GuidedChoice::default();
        assert_eq!(choice.session_secs(), None, "no file");
        choice.select(Some(GuidedPick::from_open_file("a".into(), "/a.ogg".into(), 900)));
        assert_eq!(choice.session_secs(), Some(900), "the file's length");
        choice.set_session_secs(600);
        assert_eq!(choice.session_secs(), Some(900), "never below the file");
        choice.set_session_secs(1500);
        assert_eq!(choice.session_secs(), Some(1500));
        choice.select(Some(GuidedPick::from_open_file("empty".into(), "/e.ogg".into(), 0)));
        choice.set_session_secs(600);
        assert_eq!(choice.session_secs(), None, "a 0 s file has nothing to set");
    }

    #[test]
    fn another_file_starts_at_its_own_length_and_a_rename_keeps_it() {
        let dir = std::path::Path::new("/data/guided");
        let db = Database::open_in_memory().unwrap();
        db.insert_guided_file_with_uuid("gf-1", "Body Scan", "guided/gf-1.ogg", 900, true).unwrap();
        let file = |db: &Database, uuid| GuidedPick::from_library(&crate::db::find_guided_file_by_uuid_from_db(db, uuid).unwrap().unwrap(), dir);
        let mut choice = GuidedChoice::default();
        choice.select(Some(file(&db, "gf-1")));
        choice.set_session_secs(1500);
        db.rename_guided_file("gf-1", "Long Body Scan").unwrap();
        assert!(choice.follow(&db, dir), "the new name shows");
        assert_eq!(choice.session_secs(), Some(1500), "a rename keeps it");
        choice.select(Some(file(&db, "gf-1")));
        assert_eq!(choice.session_secs(), Some(900), "chosen again (the widget too): nothing remembered");
        choice.set_session_secs(1500);
        let deleted = delete_for_undo(&db, "gf-1", dir).unwrap().unwrap();
        assert!(choice.follow(&db, dir), "the delete clears it");
        undo_delete(&db, &deleted).unwrap();
        assert!(choice.follow(&db, dir), "Undo selects it again");
        assert_eq!(choice.session_secs(), Some(900), "at its own length");
        let ids = with_local(&db, &["a.ogg"]);
        db.set_local_file_duration(ids[0], 1200).unwrap();
        let local = crate::db::find_local_file_from_db(&db, ids[0]).unwrap().unwrap();
        choice.select(GuidedPick::from_local(&local, Some("/music")));
        assert_eq!(choice.session_secs(), Some(1200), "another file: its own length");
        choice.set_session_secs(1800);
        choice.select(Some(GuidedPick::from_open_file("b".into(), "/b.ogg".into(), 600)));
        assert_eq!(choice.session_secs(), Some(600), "an Open File pick: its own length");
        choice.set_session_secs(1200);
        choice.imported(GuidedPick { uuid: Some("gf-2".into()), ..GuidedPick::from_open_file("b".into(), "/data/guided/gf-2.ogg".into(), 600) });
        assert_eq!(choice.session_secs(), Some(1200), "imported, it is the same file");
    }

    #[test]
    fn a_choice_read_back_whole_may_be_remembered() {
        let dir = std::path::Path::new("/nonexistent");
        let db = Database::open_in_memory().unwrap();
        crate::settings_keys::set_last_mode(&db, crate::db::SessionMode::BoxBreath).unwrap();
        let mut choice = GuidedChoice::default();
        assert_eq!(choice.restore_last(&db, Some(dir)).unwrap(), (crate::db::SessionMode::BoxBreath, true));
        assert_eq!(choice.restore_last(&db, None).unwrap(), (crate::db::SessionMode::BoxBreath, false), "no folder: not whole");
        crate::db::test_helpers::sql(&db, "ALTER TABLE sync_state RENAME TO gone");
        assert!(choice.restore_last(&db, Some(dir)).is_err());
        assert!(choice.pick().is_none(), "nothing chosen");
    }

    #[test]
    fn forgetting_nothing_takes_no_lock() {
        // Every refresh of an empty Guided row forgets "nothing": while
        // a sync writes, that must not wait for its lock.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("g.db");
        let app = Database::open(&path).unwrap();
        let sync = Database::open(&path).unwrap();
        crate::db::test_helpers::sql(&sync, "BEGIN IMMEDIATE; INSERT INTO sync_state (key, value) VALUES ('busy', '1');");
        app.set_busy_timeout(std::time::Duration::ZERO).unwrap();
        remember_guided(&app, None).expect("nothing to forget");
        crate::db::test_helpers::sql(&sync, "COMMIT;");
    }

    fn with_local(db: &Database, files: &[&str]) -> Vec<i64> {
        db.set_local_folder("/music").unwrap();
        db.apply_local_scan("/music", &crate::db::test_helpers::found(files)).unwrap();
        let all = crate::db::list_local_files_from_db(db, "/music").unwrap();
        files.iter().map(|f| all.iter().find(|x| x.rel_path == *f).unwrap().id).collect()
    }

    #[test]
    fn the_chosen_file_comes_back_after_a_restart() {
        let db = Database::open_in_memory().unwrap();
        db.insert_guided_file_with_uuid("gf-1", "Body Scan", "guided/gf-1.ogg", 1200, true).unwrap();
        db.insert_guided_file_with_uuid("gf-2", "Metta", "guided/gf-2.ogg", 900, false).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), None);
        remember_guided(&db, Some(&StarredGuidedId::Library("gf-2".into()))).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), Some(StarredGuidedId::Library("gf-2".into())));
    }

    #[test]
    fn a_chosen_local_file_comes_back_after_a_restart() {
        let db = Database::open_in_memory().unwrap();
        let ids = with_local(&db, &["a.ogg", "b.ogg"]);
        db.set_local_file_duration(ids[1], 600).unwrap();
        remember_guided(&db, Some(&StarredGuidedId::Local(ids[1]))).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), Some(StarredGuidedId::Local(ids[1])));
    }

    #[test]
    fn a_remembered_file_that_is_gone_stays_unchosen() {
        let db = Database::open_in_memory().unwrap();
        db.insert_guided_file_with_uuid("gf-1", "Body Scan", "guided/gf-1.ogg", 1200, true).unwrap();
        remember_guided(&db, Some(&StarredGuidedId::Library("gf-1".into()))).unwrap();
        db.delete_guided_file("gf-1").unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), None);
        remember_guided(&db, Some(&StarredGuidedId::Local(4711))).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), None, "a local row that never existed");
    }

    #[test]
    fn a_remembered_local_file_that_is_not_found_stays_unchosen() {
        let db = Database::open_in_memory().unwrap();
        let ids = with_local(&db, &["a.ogg", "b.ogg"]);
        db.set_local_file_duration(ids[0], 600).unwrap();
        remember_guided(&db, Some(&StarredGuidedId::Local(ids[0]))).unwrap();
        // The next scan no longer finds a.ogg.
        db.apply_local_scan("/music", &crate::db::test_helpers::found(&["b.ogg"])).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), None, "missing");
        let db = Database::open_in_memory().unwrap();
        let ids = with_local(&db, &["a.ogg"]);
        db.set_local_file_duration(ids[0], 600).unwrap();
        remember_guided(&db, Some(&StarredGuidedId::Local(ids[0]))).unwrap();
        db.set_local_folder("/other").unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), None, "another folder");
    }

    #[test]
    fn a_remembered_local_file_without_a_length_stays_unchosen() {
        let db = Database::open_in_memory().unwrap();
        let ids = with_local(&db, &["a.ogg"]);
        remember_guided(&db, Some(&StarredGuidedId::Local(ids[0]))).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), None);
    }

    #[test]
    fn a_one_off_pick_forgets_the_chosen_file() {
        let db = Database::open_in_memory().unwrap();
        db.insert_guided_file_with_uuid("gf-1", "Body Scan", "guided/gf-1.ogg", 1200, true).unwrap();
        remember_guided(&db, Some(&StarredGuidedId::Library("gf-1".into()))).unwrap();
        remember_guided(&db, None).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), None);
    }

    #[test]
    fn the_chosen_file_stays_on_its_device() {
        let db = Database::open_in_memory().unwrap();
        db.insert_guided_file_with_uuid("gf-1", "Body Scan", "guided/gf-1.ogg", 1200, true).unwrap();
        let before = unsent(&db);
        remember_guided(&db, Some(&StarredGuidedId::Library("gf-1".into()))).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), Some(StarredGuidedId::Library("gf-1".into())));
        assert_eq!(unsent(&db), before, "nothing to sync");
    }

    #[test]
    fn the_selected_file_follows_renames_and_deletes() {
        assert_eq!(follow_selection(Some("a"), false, None, |_| Some(true)), Follow::Show("a".into()));
        assert_eq!(follow_selection(Some("a"), false, None, |_| Some(false)), Follow::Clear);
        // A busy or missing database is not a delete.
        assert_eq!(follow_selection(Some("a"), false, None, |_| None), Follow::Keep);
    }

    #[test]
    fn undo_of_a_delete_selects_the_file_again() {
        assert_eq!(follow_selection(None, false, Some("a"), |_| Some(true)), Follow::Show("a".into()));
        // Still deleted, or the user picked something else meanwhile.
        assert_eq!(follow_selection(None, false, Some("a"), |_| Some(false)), Follow::Keep);
        assert_eq!(follow_selection(None, true, Some("a"), |_| Some(true)), Follow::Keep);
        assert_eq!(follow_selection(None, false, None, |_| Some(true)), Follow::Keep);
    }
    fn local_row(db: &Database, rel: &str) -> crate::db::LocalGuidedFile {
        let ids = with_local(db, &[rel]);
        crate::db::find_local_file_from_db(db, ids[0]).unwrap().unwrap()
    }

    #[test]
    fn a_pick_waits_only_for_an_unread_length() {
        let db = Database::open_in_memory().unwrap();
        let mut choice = GuidedChoice::default();
        db.insert_guided_file_with_uuid("gf-1", "Body Scan", "x", 1200, true).unwrap();
        let f = crate::db::find_guided_file_by_uuid_from_db(&db, "gf-1").unwrap().unwrap();
        let library = GuidedPick::from_library(&f, std::path::Path::new("/data/guided"));
        assert_eq!((library.path.as_str(), library.duration_secs), ("/data/guided/gf-1.ogg", 1200));
        assert_eq!(library.key(), Some(StarredGuidedId::Library("gf-1".into())));
        choice.select(Some(library.clone()));
        choice.open_file("Talk".into(), "/tmp/t.mp3".into());
        assert_eq!(choice.reading().map(|r| r.name.as_str()), Some("Talk"), "shown while read");
        assert_eq!(choice.pick(), None, "nothing to start meanwhile");
        choice.remember(&db).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), Some(StarredGuidedId::Library("gf-1".into())), "the choice under it stays");
        assert!(!choice.open_file_read("/tmp/other.mp3", Some(5)), "another file's result");
        assert!(choice.open_file_read("/tmp/t.mp3", Some(0)), "a file under a second is read");
        assert_eq!(choice.reading(), None);
        let talk = choice.pick().unwrap();
        assert_eq!((talk.name.as_str(), talk.duration_secs, talk.key()), ("Talk", 0, None));
        let ids = with_local(&db, &["a.ogg"]);
        db.set_local_file_duration(ids[0], 60).unwrap();
        let local = GuidedPick::from_local(&crate::db::find_local_file_from_db(&db, ids[0]).unwrap().unwrap(), Some("/music")).unwrap();
        assert_eq!((local.duration_secs, local.key()), (60, Some(StarredGuidedId::Local(ids[0]))));
    }

    #[test]
    fn a_local_file_that_isnt_found_is_not_picked() {
        let db = Database::open_in_memory().unwrap();
        let unread = local_row(&db, "Morning/a.ogg");
        assert_eq!(GuidedPick::from_local(&unread, Some("/music")), None, "no length yet");
        let file = crate::db::LocalGuidedFile { duration_secs: Some(60), ..unread };
        let pick = GuidedPick::from_local(&file, Some("/music")).expect("a read file of this folder");
        assert_eq!(pick.name, "a");
        assert_eq!(pick.path, "Morning/a.ogg");
        assert_eq!(pick.local, Some(LocalRef { id: file.id, folder: "Morning".into(), root: "/music".into() }));
        assert_eq!(GuidedPick::from_local(&file, Some("/other")), None, "another folder");
        assert_eq!(GuidedPick::from_local(&file, None), None, "no folder");
        let missing = crate::db::LocalGuidedFile { missing: true, ..file };
        assert_eq!(GuidedPick::from_local(&missing, Some("/music")), None, "missing");
    }

    #[test]
    fn the_choice_follows_rename_delete_and_undo() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::path::Path::new("/data/guided");
        db.insert_guided_file_with_uuid("gf-1", "Body Scan", "x", 1200, true).unwrap();
        remember_guided(&db, Some(&StarredGuidedId::Library("gf-1".into()))).unwrap();
        let mut choice = GuidedChoice::default();
        choice.restore(&db, dir).unwrap();
        assert_eq!(choice.pick().map(|p| p.name.as_str()), Some("Body Scan"));
        db.rename_guided_file("gf-1", "Long Body Scan").unwrap();
        assert!(choice.follow(&db, dir));
        assert_eq!(choice.pick().map(|p| p.name.as_str()), Some("Long Body Scan"));
        let file = delete_for_undo(&db, "gf-1", dir).unwrap().unwrap();
        assert!(choice.follow(&db, dir));
        assert_eq!(choice.pick(), None);
        choice.remember(&db).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), None, "forgotten");
        undo_delete(&db, &file).unwrap();
        assert!(choice.follow(&db, dir));
        assert_eq!(choice.pick().and_then(|p| p.uuid.as_deref()), Some("gf-1"), "selected again");
        assert!(!choice.follow(&db, dir), "nothing more to do");
        // An Open File pick isn't touched by the library.
        choice.select(Some(GuidedPick::from_open_file("Talk".into(), "/tmp/t.mp3".into(), 3)));
        assert!(!choice.follow(&db, dir));
    }

    fn guided_with_audio(db: &Database, dir: &std::path::Path, uuid: &str, name: &str) -> std::path::PathBuf {
        let audio = crate::audio_files::guided_file_path(dir, uuid);
        std::fs::write(&audio, b"ogg").unwrap();
        db.insert_guided_file_with_uuid(uuid, name, "elsewhere/x.ogg", 60, true).unwrap();
        audio
    }

    #[test]
    fn undo_brings_a_deleted_guided_file_back() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        let audio = guided_with_audio(&db, tmp.path(), "gf-1", "Metta");
        let file = delete_for_undo(&db, "gf-1", tmp.path()).unwrap().expect("the row to restore");
        assert_eq!(crate::db::find_guided_file_by_uuid_from_db(&db, "gf-1").unwrap(), None);
        assert!(audio.exists(), "kept for Undo");
        assert_eq!(file.file_path, audio.to_string_lossy(), "this device's copy");
        undo_delete(&db, &file).unwrap();
        let back = crate::db::find_guided_file_by_uuid_from_db(&db, "gf-1").unwrap().unwrap();
        assert_eq!(back.name, "Metta");
        assert!(audio.exists());
        assert_eq!(delete_for_undo(&db, "gone", tmp.path()).unwrap(), None);
    }

    #[test]
    fn a_guided_delete_drops_its_audio_when_undo_ends() {
        let tmp = tempfile::tempdir().unwrap();
        let db = Database::open_in_memory().unwrap();
        // The offer ends untaken.
        let audio = guided_with_audio(&db, tmp.path(), "gf-1", "Metta");
        let file = delete_for_undo(&db, "gf-1", tmp.path()).unwrap().unwrap();
        drop_deleted(&file);
        assert!(!audio.exists());
        // Another file took the name meanwhile: the delete stands.
        let audio = guided_with_audio(&db, tmp.path(), "gf-2", "Body Scan");
        let file = delete_for_undo(&db, "gf-2", tmp.path()).unwrap().unwrap();
        db.insert_guided_file_with_uuid("gf-3", "Body Scan", "x", 60, true).unwrap();
        assert!(matches!(undo_delete(&db, &file), Err(crate::db::DbError::DuplicateGuidedFile(_))));
        assert!(!audio.exists());
        assert_eq!(crate::db::find_guided_file_by_uuid_from_db(&db, "gf-2").unwrap(), None);
    }
    #[test]
    fn a_failed_open_file_keeps_the_choice_before() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::path::Path::new("/data/guided");
        db.insert_guided_file_with_uuid("gf-1", "Body Scan", "x", 1200, true).unwrap();
        let f = crate::db::find_guided_file_by_uuid_from_db(&db, "gf-1").unwrap().unwrap();
        let mut choice = GuidedChoice::default();
        choice.select(Some(GuidedPick::from_library(&f, dir)));
        choice.remember(&db).unwrap();
        choice.open_file("Clip".into(), "/tmp/clip.mp4".into());
        assert_eq!(choice.reading().map(|r| r.name.as_str()), Some("Clip"), "shown while it is read");
        choice.remember(&db).unwrap();
        assert_eq!(remembered_guided_from_db(&db).unwrap(), Some(StarredGuidedId::Library("gf-1".into())), "not forgotten while it is read");
        assert!(!choice.open_file_read("/tmp/other.mp3", Some(60)), "a late result for another file");
        assert!(choice.open_file_read("/tmp/clip.mp4", None));
        assert_eq!((choice.reading(), choice.pick().map(|p| p.name.as_str())), (None, Some("Body Scan")), "the choice before comes back");
        // A file that can be read takes the place.
        choice.open_file("Talk".into(), "/tmp/talk.mp3".into());
        assert!(choice.open_file_read("/tmp/talk.mp3", Some(90)));
        assert_eq!(choice.pick().map(|p| p.duration_secs), Some(90));
        assert!(!choice.open_file_read("/tmp/talk.mp3", None), "already read");
    }

    #[test]
    fn the_choice_under_an_open_file_read_stays_followed() {
        let db = Database::open_in_memory().unwrap();
        let dir = std::path::Path::new("/data/guided");
        db.insert_guided_file_with_uuid("gf-1", "Body Scan", "x", 1200, true).unwrap();
        let f = crate::db::find_guided_file_by_uuid_from_db(&db, "gf-1").unwrap().unwrap();
        let open = |choice: &mut GuidedChoice, path: &str| choice.open_file("Clip".into(), path.into());
        let mut choice = GuidedChoice::default();
        choice.select(Some(GuidedPick::from_library(&f, dir)));
        // A second file opened while the first is read, and it fails: the choice before both.
        open(&mut choice, "/tmp/a.mp3");
        open(&mut choice, "/tmp/b.mp3");
        assert!(!choice.open_file_read("/tmp/a.mp3", Some(60)), "a replaced read");
        assert!(choice.open_file_read("/tmp/b.mp3", None));
        assert_eq!(choice.pick().and_then(|p| p.uuid.as_deref()), Some("gf-1"));
        // The choice under a read is deleted meanwhile: the failed read shows nothing, and Undo selects it again.
        open(&mut choice, "/tmp/c.mp3");
        let file = delete_for_undo(&db, "gf-1", dir).unwrap().unwrap();
        assert!(choice.follow(&db, dir));
        assert_eq!(choice.reading().map(|r| r.path.as_str()), Some("/tmp/c.mp3"), "the read still shows");
        assert!(choice.open_file_read("/tmp/c.mp3", None));
        assert_eq!(choice.pick(), None);
        undo_delete(&db, &file).unwrap();
        assert!(choice.follow(&db, dir));
        assert_eq!(choice.pick().and_then(|p| p.uuid.as_deref()), Some("gf-1"), "Undo selects it again");
        // A file chosen while one is read: the read's result no longer takes its place.
        open(&mut choice, "/tmp/d.mp3");
        choice.select(None);
        assert_eq!(choice.pick(), None);
        assert!(!choice.open_file_read("/tmp/d.mp3", Some(60)));
    }
}
