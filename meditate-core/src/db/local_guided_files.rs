//! `local_guided_files` — guided audio in a folder the user manages
//! outside the app (GitHub #4). Device-local: no event is written and
//! Wipe Local leaves the table alone, because another device has no
//! such files and nothing could pull the rows back. Rows are never
//! deleted, so a star or a play count survives a file or a whole
//! folder going away for a while.

use super::{Database, Result};

/// One audio file under a chosen local folder, keyed by the folder
/// (`root`, as the platform names it) and its `/`-separated path
/// inside it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalGuidedFile {
    pub id: i64,
    pub root: String,
    pub rel_path: String,
    pub size: u64,
    pub mtime: i64,
    /// None until the app has read the file's length.
    pub duration_secs: Option<u32>,
    pub is_starred: bool,
    pub play_count: u32,
    /// The last scan of its folder did not find it.
    pub missing: bool,
    /// Its place in Starred Files (an order key); None until it is
    /// moved or starred anew.
    pub star_key: Option<String>,
    /// Where the phone opens it (an Android document id), from the
    /// last walk that found it; None on Linux, whose path is its place.
    pub doc_id: Option<String>,
}

/// `sync_state` key: local-only, and kept by Wipe Local.
const LOCAL_FOLDER_KEY: &str = "local_guided_folder";
/// `sync_state` key: the folder whose refresh didn't end (set when a
/// folder is chosen and before each walk, cleared when the refresh
/// really ended); the next start walks it once. Empty when none.
const LOCAL_REFRESH_KEY: &str = "local_guided_refresh_open";

const COLUMNS: &str =
    "id, root, rel_path, size, mtime, duration_secs, is_starred, play_count, missing, star_key, doc_id";

fn from_row(row: &rusqlite::Row) -> rusqlite::Result<LocalGuidedFile> {
    Ok(LocalGuidedFile {
        id: row.get(0)?,
        root: row.get(1)?,
        rel_path: row.get(2)?,
        size: row.get::<_, i64>(3)? as u64,
        mtime: row.get(4)?,
        duration_secs: row.get::<_, Option<i64>>(5)?.map(|s| s as u32),
        is_starred: row.get::<_, i64>(6)? != 0,
        play_count: row.get::<_, i64>(7)? as u32,
        missing: row.get::<_, i64>(8)? != 0,
        star_key: row.get(9)?,
        doc_id: row.get(10)?,
    })
}

/// One file a folder walk found: its `/`-separated path under the
/// folder, its size in bytes and its modification time (seconds).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScannedFile {
    pub rel_path: String,
    pub size: u64,
    pub mtime: i64,
    /// The phone's document id; None from a Linux walk.
    pub doc_id: Option<String>,
}

/// A present file whose length is still to be read, with the size
/// and date its read must still find for the length to be stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    pub id: i64,
    pub root: String,
    pub rel_path: String,
    pub size: u64,
    pub mtime: i64,
    pub doc_id: Option<String>,
}

impl From<LocalGuidedFile> for Unread {
    fn from(f: LocalGuidedFile) -> Self {
        Unread { id: f.id, root: f.root, rel_path: f.rel_path, size: f.size, mtime: f.mtime, doc_id: f.doc_id }
    }
}

/// What a walk of the chosen folder gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderScan {
    /// The files; the subfolders (`/`-ended paths) that couldn't be
    /// read; the files that couldn't be looked at. Those files, and the
    /// files under those folders, are kept as they were.
    Found(Vec<ScannedFile>, Vec<String>, Vec<String>),
    /// Moved, access lost, card removed: nothing is known about the files.
    Unreachable,
}

/// Walk `root` and every folder below it. Folder links are not
/// followed, so a link loop can't make the walk endless. Only the
/// root failing to open is an error; an unreadable subfolder, or a
/// file it can't look at, is skipped and named; one that
/// vanished meanwhile is just gone.
pub fn walk_folder(root: &std::path::Path) -> std::io::Result<FolderScan> {
    let mut found = Vec::new();
    let mut skipped = Vec::new();
    let mut unseen = Vec::new();
    let mut pending = vec![(root.to_path_buf(), String::new())];
    let mut first = true;
    while let Some((dir, prefix)) = pending.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(e) if first => return Err(e),
            Err(_) => {
                // Still a folder: it couldn't be read. Gone, or a file
                // now: its files are gone too.
                if std::fs::symlink_metadata(&dir).is_ok_and(|m| m.is_dir()) {
                    skipped.push(prefix);
                }
                continue;
            }
        };
        first = false;
        for entry in entries.flatten() {
            // A name that isn't UTF-8 was never stored: nothing to keep.
            let Ok(name) = entry.file_name().into_string() else { continue };
            let rel_path = format!("{prefix}{name}");
            // file_type() does not follow links, so a link to a folder
            // is never walked into; a link to a file counts as the file.
            // A file it can't look at is named, so it is kept as it was.
            let Ok(kind) = entry.file_type() else {
                unseen.push(rel_path);
                continue;
            };
            if kind.is_dir() {
                pending.push((entry.path(), format!("{rel_path}/")));
            } else if is_guided_audio(&rel_path) {
                let meta = match std::fs::metadata(entry.path()) {
                    Ok(meta) => meta,
                    // A link to a deleted file: gone.
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(_) => {
                        unseen.push(rel_path);
                        continue;
                    }
                };
                if !meta.is_file() {
                    continue;
                }
                let mtime = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64);
                found.push(ScannedFile { rel_path, size: meta.len(), mtime, doc_id: None });
            }
        }
    }
    Ok(FolderScan::Found(found, skipped, unseen))
}

/// True for a file name the Guided picker accepts.
pub(crate) fn is_guided_audio(rel_path: &str) -> bool {
    rel_path.rsplit_once('.').is_some_and(|(_, ext)| {
        crate::sound::IMPORTABLE_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str())
    })
}

impl Database {
    /// Bring the rows of `root` in line with a walk of it, in one
    /// transaction. Returns the present files still without a length,
    /// or None when the folder was unreachable and nothing changed.
    pub fn apply_local_scan(&self, root: &str, scan: &FolderScan) -> Result<Option<Vec<Unread>>> {
        let FolderScan::Found(files, skipped, unseen) = scan else { return Ok(None) };
        let tx = self.tx()?;
        // Files under a folder the walk couldn't read, or that it couldn't
        // look at, stay as they were, and no length is read for them: that
        // read would fail too.
        const OUTSIDE_SKIPPED: &str = "NOT EXISTS (SELECT 1 FROM json_each(?2) WHERE substr(rel_path, 1, length(value)) = value)
            AND rel_path NOT IN (SELECT value FROM json_each(?3))";
        let skipped = serde_json::to_string(skipped).expect("a list of strings");
        let unseen = serde_json::to_string(unseen).expect("a list of strings");
        self.conn.execute(
            &format!("UPDATE local_guided_files SET missing = 1 WHERE root = ?1 AND {OUTSIDE_SKIPPED}"),
            rusqlite::params![root, skipped, unseen],
        )?;
        let mut upsert = self.conn.prepare_cached(
            "INSERT INTO local_guided_files (root, rel_path, size, mtime, doc_id) VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (root, rel_path) DO UPDATE SET
                 missing = 0,
                 doc_id = excluded.doc_id,
                 duration_secs = CASE WHEN size = excluded.size AND mtime = excluded.mtime
                                      THEN duration_secs END,
                 size = excluded.size,
                 mtime = excluded.mtime",
        )?;
        for f in files.iter().filter(|f| is_guided_audio(&f.rel_path)) {
            upsert.execute(rusqlite::params![root, f.rel_path, f.size as i64, f.mtime, f.doc_id])?;
        }
        drop(upsert);
        let mut stmt = self.conn.prepare_cached(&format!(
            "SELECT {COLUMNS} FROM local_guided_files
             WHERE root = ?1 AND missing = 0 AND duration_secs IS NULL AND {OUTSIDE_SKIPPED} ORDER BY rel_path"
        ))?;
        let unread = stmt.query_map(rusqlite::params![root, skipped, unseen], from_row)?.map(|f| f.map(Unread::from)).collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);
        tx.commit()?;
        Ok(Some(unread))
    }

    /// Store `file`'s length; false (nothing stored) when the file has
    /// changed or gone since its read began.
    pub fn set_local_file_length(&self, file: &Unread, secs: u32) -> Result<bool> {
        let changed = self.conn.execute(
            "UPDATE local_guided_files SET duration_secs = ?2 WHERE id = ?1 AND size = ?3 AND mtime = ?4",
            rusqlite::params![file.id, secs, file.size as i64, file.mtime],
        )?;
        Ok(changed == 1)
    }

    /// Tests set a length without a read.
    #[cfg(test)]
    pub fn set_local_file_duration(&self, id: i64, secs: u32) -> Result<()> {
        self.conn.execute(
            "UPDATE local_guided_files SET duration_secs = ?2 WHERE id = ?1",
            rusqlite::params![id, secs],
        )?;
        Ok(())
    }

    /// Mark `root`'s refresh as unfinished, or none (`""`) as such.
    pub fn set_local_refresh_open(&self, root: &str) -> Result<()> {
        self.set_sync_state(LOCAL_REFRESH_KEY, root)
    }

    /// Remember the chosen folder on this device only. Its first
    /// refresh is open until its walk ends.
    pub fn set_local_folder(&self, root: &str) -> Result<()> {
        let tx = self.tx()?;
        self.set_sync_state(LOCAL_FOLDER_KEY, root)?;
        self.set_local_refresh_open(root)?;
        tx.commit()?;
        Ok(())
    }

    /// A newly starred file comes last in Starred Files; unstarring
    /// forgets its place. Starring a starred file keeps it.
    pub fn set_local_file_starred(&self, id: i64, starred: bool) -> Result<()> {
        let tx = self.tx()?;
        let Some(file) = find_local_file_from_db(self, id)? else { return Ok(()); };
        if file.is_starred == starred { return Ok(()); }
        let key = if starred {
            let mut rows = crate::local_folder::starred_guided_from_db(self)?;
            self.key_unkeyed_locals(&mut rows)?;
            let highest = rows.iter().filter_map(crate::local_folder::StarredGuided::key).max();
            super::order_key::key_between(highest, None, &super::starred_order::local_tail(id))
        } else {
            None
        };
        self.conn.execute(
            "UPDATE local_guided_files SET is_starred = ?2, star_key = ?3 WHERE id = ?1",
            rusqlite::params![id, starred as i64, key],
        )?;
        tx.commit()?;
        Ok(())
    }
}

/// The folder whose refresh didn't end (empty: none); None when no
/// version since the last release has written it.
pub fn local_refresh_open_from_db(db: &Database) -> Result<Option<String>> {
    db.read_kv_opt("sync_state", LOCAL_REFRESH_KEY)
}

/// The chosen folder, if any.
pub fn local_folder_from_db(db: &Database) -> Result<Option<String>> {
    let root = db.get_sync_state(LOCAL_FOLDER_KEY, "")?;
    Ok((!root.is_empty()).then_some(root))
}

/// One file by its row id, whichever folder it belongs to.
pub fn find_local_file_from_db(db: &Database, id: i64) -> Result<Option<LocalGuidedFile>> {
    use rusqlite::OptionalExtension;
    Ok(db
        .conn
        .query_row(&format!("SELECT {COLUMNS} FROM local_guided_files WHERE id = ?1"), [id], from_row)
        .optional()?)
}

/// Every starred file of every folder ever chosen.
pub fn list_starred_local_files_from_db(db: &Database) -> Result<Vec<LocalGuidedFile>> {
    let mut stmt = db.conn.prepare(&format!(
        "SELECT {COLUMNS} FROM local_guided_files WHERE is_starred = 1 ORDER BY rel_path"
    ))?;
    let rows = stmt.query_map([], from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

/// Every file ever seen under `root`, missing ones included.
pub fn list_local_files_from_db(db: &Database, root: &str) -> Result<Vec<LocalGuidedFile>> {
    let mut stmt = db.conn.prepare(&format!(
        "SELECT {COLUMNS} FROM local_guided_files WHERE root = ?1 ORDER BY rel_path"
    ))?;
    let rows = stmt.query_map([root], from_row)?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::test_helpers::release_v26_10_1_database;

    #[test]
    fn a_database_from_the_last_release_gains_the_local_folder_table() {
        let db = Database::init(release_v26_10_1_database()).unwrap();
        let has_table: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'local_guided_files'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(has_table, 1);
        assert!(list_local_files_from_db(&db, "/music").unwrap().is_empty());
        let sessions: i64 = db.conn.query_row("SELECT COUNT(*) FROM sessions", [], |r| r.get(0)).unwrap();
        assert_eq!(sessions, 1);
        let files = super::super::list_guided_files_from_db(&db).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "Body scan");
        assert_eq!(files[0].duration_secs, 1380);
        let v: u32 = db.conn.query_row("PRAGMA user_version", [], |r| r.get(0)).unwrap();
        assert_eq!(v, 1);
    }

    #[test]
    fn a_database_from_the_last_release_gains_the_document_id() {
        // As v26.11.1 leaves it: the v26.11.0 table plus `star_key`.
        let conn = rusqlite::Connection::open_in_memory().unwrap();
        conn.execute_batch(include_str!("fixtures/schema_v26_11_0.sql")).unwrap();
        conn.execute_batch(
            "PRAGMA user_version = 1;
             INSERT INTO sync_state (key, value) VALUES ('cache_schema_version', '2');
             ALTER TABLE local_guided_files ADD COLUMN star_key TEXT;
             INSERT INTO local_guided_files (root, rel_path, size, mtime, duration_secs, is_starred, play_count, star_key)
                 VALUES ('/m', 'b.ogg', 1, 1, 600, 1, 4, 'k');",
        )
        .unwrap();
        let db = Database::init(conn).unwrap();
        let files = list_local_files_from_db(&db, "/m").unwrap();
        assert_eq!(files.len(), 1);
        let f = &files[0];
        assert_eq!((f.doc_id.as_deref(), f.duration_secs, f.play_count, f.is_starred), (None, Some(600), 4, true));
        assert_eq!(f.star_key.as_deref(), Some("k"));
    }

    #[test]
    fn a_scan_stores_each_files_document_id() {
        let db = Database::open_in_memory().unwrap();
        let at = |doc: &str| ScannedFile { doc_id: Some(doc.into()), ..crate::db::test_helpers::scanned("a.ogg") };
        let unread = db.apply_local_scan(ROOT, &walk(&[at("doc:1")])).unwrap().unwrap();
        assert_eq!(file(&db, "a.ogg").doc_id.as_deref(), Some("doc:1"));
        assert_eq!(unread[0].doc_id.as_deref(), Some("doc:1"), "a length read opens it there");
        db.apply_local_scan(ROOT, &walk(&[at("doc:2")])).unwrap();
        assert_eq!(file(&db, "a.ogg").doc_id.as_deref(), Some("doc:2"), "the last walk's id counts");
    }

    const ROOT: &str = "/music";

    /// A walked file of this size and date (`test_helpers::scanned`).
    fn sized(rel_path: &str, size: u64, mtime: i64) -> ScannedFile {
        ScannedFile { size, mtime, ..crate::db::test_helpers::scanned(rel_path) }
    }

    fn walk(files: &[ScannedFile]) -> FolderScan {
        FolderScan::Found(files.to_vec(), vec![], vec![])
    }

    fn file(db: &Database, rel_path: &str) -> LocalGuidedFile {
        list_local_files_from_db(db, ROOT)
            .unwrap()
            .into_iter()
            .find(|f| f.rel_path == rel_path)
            .unwrap_or_else(|| panic!("{rel_path} not in the table"))
    }

    #[test]
    fn a_scan_keeps_audio_files_at_every_depth() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.mp3"), b"x").unwrap();
        std::fs::write(dir.path().join("notes.txt"), b"x").unwrap();
        std::fs::create_dir_all(dir.path().join("Sleep/Short")).unwrap();
        std::fs::write(dir.path().join("Sleep/Short/b.OGG"), b"xy").unwrap();
        let db = Database::open_in_memory().unwrap();
        let root = dir.path().to_str().unwrap();
        assert!(db.apply_local_scan(root, &walk_folder(dir.path()).unwrap()).unwrap().is_some());
        let paths: Vec<String> =
            list_local_files_from_db(&db, root).unwrap().into_iter().map(|f| f.rel_path).collect();
        assert_eq!(paths, vec!["Sleep/Short/b.OGG".to_string(), "a.mp3".to_string()]);
    }

    #[cfg(unix)]
    #[test]
    fn the_walk_does_not_follow_folder_links() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("Sleep")).unwrap();
        std::fs::write(dir.path().join("Sleep/b.ogg"), b"x").unwrap();
        std::os::unix::fs::symlink(dir.path(), dir.path().join("Sleep/loop")).unwrap();
        let FolderScan::Found(files, ..) = walk_folder(dir.path()).unwrap() else { panic!("found") };
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].rel_path, "Sleep/b.ogg");
    }

    #[cfg(unix)]
    #[test]
    fn the_walk_keeps_links_to_files() {
        let dir = tempfile::tempdir().unwrap();
        let talks = tempfile::tempdir().unwrap();
        std::fs::write(talks.path().join("talk.ogg"), b"xyz").unwrap();
        std::os::unix::fs::symlink(talks.path().join("talk.ogg"), dir.path().join("talk.ogg")).unwrap();
        let FolderScan::Found(files, ..) = walk_folder(dir.path()).unwrap() else { panic!("found") };
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].rel_path, "talk.ogg");
        assert_eq!(files[0].size, 3);
    }

    #[test]
    fn a_file_is_found_by_its_id_in_any_folder() {
        let db = Database::open_in_memory().unwrap();
        db.apply_local_scan("/a", &crate::db::test_helpers::found(&["x.ogg"])).unwrap();
        let id = list_local_files_from_db(&db, "/a").unwrap()[0].id;
        db.set_local_folder("/b").unwrap();
        assert_eq!(find_local_file_from_db(&db, id).unwrap().map(|f| f.root), Some("/a".to_string()));
        assert_eq!(find_local_file_from_db(&db, id + 99).unwrap(), None);
    }

    #[test]
    fn a_walk_of_a_missing_folder_fails() {
        assert!(walk_folder(std::path::Path::new("/no/such/meditate/folder")).is_err());
    }

    #[test]
    fn a_length_read_for_a_replaced_file_is_not_stored() {
        let db = Database::open_in_memory().unwrap();
        let first = db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 10, 100)])).unwrap().unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!((first[0].rel_path.as_str(), first[0].size, first[0].mtime), ("a.ogg", 10, 100));
        // Replaced while its old version is read.
        let again = db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 11, 100)])).unwrap().unwrap();
        assert!(!db.set_local_file_length(&first[0], 600).unwrap());
        assert_eq!(file(&db, "a.ogg").duration_secs, None);
        assert!(db.set_local_file_length(&again[0], 650).unwrap());
        assert_eq!(file(&db, "a.ogg").duration_secs, Some(650));
        // Read now: nothing left to read.
        assert_eq!(db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 11, 100)])).unwrap(), Some(vec![]));
    }

    #[test]
    fn a_rescan_keeps_the_length_of_an_unchanged_file() {
        let db = Database::open_in_memory().unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 10, 100)])).unwrap();
        db.set_local_file_duration(file(&db, "a.ogg").id, 600).unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 10, 100)])).unwrap();
        assert_eq!(file(&db, "a.ogg").duration_secs, Some(600));
    }

    #[test]
    fn a_changed_file_needs_its_length_read_again() {
        let db = Database::open_in_memory().unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 10, 100), sized("b.ogg", 10, 100)])).unwrap();
        db.set_local_file_duration(file(&db, "a.ogg").id, 600).unwrap();
        db.set_local_file_duration(file(&db, "b.ogg").id, 700).unwrap();
        // a.ogg replaced by a bigger file, b.ogg touched.
        db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 11, 100), sized("b.ogg", 10, 101)])).unwrap();
        assert_eq!(file(&db, "a.ogg").duration_secs, None);
        assert_eq!(file(&db, "b.ogg").duration_secs, None);
    }

    #[test]
    fn a_starred_file_gone_from_the_folder_stays_marked_missing() {
        let db = Database::open_in_memory().unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 10, 100), sized("b.ogg", 10, 100)])).unwrap();
        db.set_local_file_starred(file(&db, "a.ogg").id, true).unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("b.ogg", 10, 100)])).unwrap();
        let a = file(&db, "a.ogg");
        assert!(a.missing);
        assert!(a.is_starred);
        assert!(!file(&db, "b.ogg").missing);
    }

    #[test]
    fn an_unreadable_subfolder_keeps_its_files() {
        let db = Database::open_in_memory().unwrap();
        let all = [sized("Sleep/Body scan.ogg", 10, 100), sized("Sleepy.ogg", 10, 100), sized("Walking.ogg", 10, 100)];
        db.apply_local_scan(ROOT, &walk(&all)).unwrap();
        db.set_local_file_starred(file(&db, "Sleep/Body scan.ogg").id, true).unwrap();
        // "Sleep/" couldn't be read; "Sleepy.ogg" shares its first letters but is gone.
        let unread = db
            .apply_local_scan(ROOT, &FolderScan::Found(vec![sized("Walking.ogg", 10, 100)], vec!["Sleep/".into()], vec![]))
            .unwrap()
            .unwrap();
        // Its length can't be read either: no read is asked for it.
        assert_eq!(unread.iter().map(|u| u.rel_path.as_str()).collect::<Vec<_>>(), vec!["Walking.ogg"]);
        let body = file(&db, "Sleep/Body scan.ogg");
        assert!(!body.missing, "kept as it was");
        assert!(body.is_starred);
        assert!(file(&db, "Sleepy.ogg").missing);
        assert!(!file(&db, "Walking.ogg").missing);
    }

    #[cfg(unix)]
    #[test]
    fn the_walk_names_a_subfolder_it_cannot_read() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("a.ogg"), b"x").unwrap();
        std::fs::create_dir_all(dir.path().join("Talks/Locked")).unwrap();
        std::fs::write(dir.path().join("Talks/Locked/b.ogg"), b"x").unwrap();
        let locked = dir.path().join("Talks/Locked");
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read_dir(&locked).is_ok() {
            // Root reads it anyway: nothing to test here.
            std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
            return;
        }
        let walked = walk_folder(dir.path());
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755)).unwrap();
        let FolderScan::Found(files, skipped, _) = walked.unwrap() else { panic!("found") };
        let paths: Vec<&str> = files.iter().map(|f| f.rel_path.as_str()).collect();
        assert_eq!(paths, vec!["a.ogg"]);
        assert_eq!(skipped, vec!["Talks/Locked/".to_string()]);
    }

    #[test]
    fn a_file_the_walk_cannot_look_at_keeps_its_place() {
        let db = Database::open_in_memory().unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("Body scan.ogg", 10, 100), sized("Body scan.ogg.bak.ogg", 10, 100)])).unwrap();
        let body = file(&db, "Body scan.ogg").id;
        db.set_local_file_starred(body, true).unwrap();
        db.set_local_file_duration(body, 1200).unwrap();
        // The walk couldn't look at "Body scan.ogg" and didn't find the other.
        let unread = db.apply_local_scan(ROOT, &FolderScan::Found(vec![], vec![], vec!["Body scan.ogg".into()])).unwrap().unwrap();
        assert!(unread.is_empty(), "no read is asked for it");
        let kept = file(&db, "Body scan.ogg");
        assert!(!kept.missing && kept.is_starred);
        assert_eq!(kept.duration_secs, Some(1200));
        assert!(file(&db, "Body scan.ogg.bak.ogg").missing, "a skipped file is kept by its own name only");
    }

    #[cfg(unix)]
    #[test]
    fn the_walk_names_a_file_it_cannot_look_at() {
        let dir = tempfile::tempdir().unwrap();
        let sleep = dir.path().join("Sleep");
        std::fs::create_dir(&sleep).unwrap();
        // A link to itself can't be looked at, even by root (ELOOP).
        std::os::unix::fs::symlink(sleep.join("Body scan.ogg"), sleep.join("Body scan.ogg")).unwrap();
        // A link to a deleted file is gone.
        std::os::unix::fs::symlink(dir.path().join("deleted.ogg"), dir.path().join("Old.ogg")).unwrap();
        let FolderScan::Found(files, skipped, unseen) = walk_folder(dir.path()).unwrap() else { panic!("found") };
        assert!(files.is_empty() && skipped.is_empty(), "{files:?} {skipped:?}");
        assert_eq!(unseen, vec!["Sleep/Body scan.ogg".to_string()]);
    }

    #[test]
    fn a_file_back_in_the_folder_keeps_its_star_and_plays() {
        let db = Database::open_in_memory().unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 10, 100)])).unwrap();
        let id = file(&db, "a.ogg").id;
        db.set_local_file_starred(id, true).unwrap();
        db.conn.execute("UPDATE local_guided_files SET play_count = 4 WHERE id = ?1", [id]).unwrap();
        db.apply_local_scan(ROOT, &walk(&[])).unwrap();
        assert!(file(&db, "a.ogg").missing);
        db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 10, 100)])).unwrap();
        let a = file(&db, "a.ogg");
        assert!(!a.missing);
        assert!(a.is_starred);
        assert_eq!(a.play_count, 4);
    }

    fn event_count(db: &Database) -> i64 {
        db.conn.query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0)).unwrap()
    }

    #[test]
    fn changing_the_folder_keeps_the_old_folders_stars_and_plays() {
        let db = Database::open_in_memory().unwrap();
        db.set_local_folder("/a").unwrap();
        db.apply_local_scan("/a", &crate::db::test_helpers::found(&["x.ogg"])).unwrap();
        let x = list_local_files_from_db(&db, "/a").unwrap()[0].id;
        db.set_local_file_starred(x, true).unwrap();
        db.insert_session_counting_local_play(&crate::db::test_helpers::guided_session(), Some(x)).unwrap();
        db.set_local_folder("/b").unwrap();
        db.apply_local_scan("/b", &crate::db::test_helpers::found(&["x.ogg"])).unwrap();
        assert_eq!(local_folder_from_db(&db).unwrap().as_deref(), Some("/b"));
        assert!(!list_local_files_from_db(&db, "/b").unwrap()[0].is_starred);
        db.set_local_folder("/a").unwrap();
        db.apply_local_scan("/a", &crate::db::test_helpers::found(&["x.ogg"])).unwrap();
        assert_eq!(local_folder_from_db(&db).unwrap().as_deref(), Some("/a"));
        let back = &list_local_files_from_db(&db, "/a").unwrap()[0];
        assert!(back.is_starred);
        assert_eq!(back.play_count, 1);
    }

    #[test]
    fn local_folder_changes_write_no_sync_event() {
        let db = Database::open_in_memory().unwrap();
        let before = event_count(&db);
        db.set_local_folder(ROOT).unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 10, 100)])).unwrap();
        let id = file(&db, "a.ogg").id;
        db.set_local_file_starred(id, true).unwrap();
        db.set_local_file_duration(id, 600).unwrap();
        assert_eq!(event_count(&db), before);
        db.insert_session_counting_local_play(&crate::db::test_helpers::guided_session(), Some(id)).unwrap();
        assert_eq!(event_count(&db), before + 1, "only the session's own event");
        assert_eq!(local_folder_from_db(&db).unwrap().as_deref(), Some(ROOT));
        let setting: i64 = db
            .conn
            .query_row("SELECT COUNT(*) FROM settings WHERE value = ?1", [ROOT], |r| r.get(0))
            .unwrap();
        assert_eq!(setting, 0, "the folder is not a synced setting");
    }

    #[test]
    fn saving_a_session_counts_one_play_of_its_local_file() {
        let db = Database::open_in_memory().unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("Sleep/b.ogg", 10, 100)])).unwrap();
        let id = file(&db, "Sleep/b.ogg").id;
        db.conn.execute("UPDATE local_guided_files SET play_count = 2 WHERE id = ?1", [id]).unwrap();
        db.insert_session_counting_local_play(&crate::db::test_helpers::guided_session(), Some(id)).unwrap();
        assert_eq!(file(&db, "Sleep/b.ogg").play_count, 3);
        assert_eq!(crate::db::list_sessions_from_db(&db).unwrap().len(), 1);
    }

    fn saved_with_plays(db: &Database, plays: u32) -> (i64, String) {
        db.apply_local_scan(ROOT, &walk(&[sized("Sleep/b.ogg", 10, 100)])).unwrap();
        let id = file(db, "Sleep/b.ogg").id;
        db.conn.execute("UPDATE local_guided_files SET play_count = ?1 WHERE id = ?2", [i64::from(plays), id]).unwrap();
        let (_, saved) = db.insert_session_counting_local_play(&crate::db::test_helpers::guided_session(), Some(id)).unwrap();
        (id, saved.uuid.to_string())
    }

    #[test]
    fn undoing_a_saved_session_takes_its_local_play_back() {
        let db = Database::open_in_memory().unwrap();
        let (id, uuid) = saved_with_plays(&db, 2);
        assert_eq!(file(&db, "Sleep/b.ogg").play_count, 3);
        db.undo_session_save(&uuid, Some(id)).unwrap();
        assert_eq!(file(&db, "Sleep/b.ogg").play_count, 2);
        assert!(crate::db::list_sessions_from_db(&db).unwrap().is_empty());
    }

    #[test]
    fn undoing_a_save_never_counts_below_zero() {
        let db = Database::open_in_memory().unwrap();
        let (id, uuid) = saved_with_plays(&db, 0);
        db.conn.execute("UPDATE local_guided_files SET play_count = 0 WHERE id = ?1", [id]).unwrap();
        db.undo_session_save(&uuid, Some(id)).unwrap();
        assert_eq!(file(&db, "Sleep/b.ogg").play_count, 0);
        assert!(crate::db::list_sessions_from_db(&db).unwrap().is_empty());
    }

    #[test]
    fn undo_after_the_session_is_gone_takes_no_play_back() {
        let db = Database::open_in_memory().unwrap();
        let (id, uuid) = saved_with_plays(&db, 2);
        db.delete_session_by_uuid(&uuid).unwrap();
        db.undo_session_save(&uuid, Some(id)).unwrap();
        assert_eq!(file(&db, "Sleep/b.ogg").play_count, 3);
    }

    #[test]
    fn a_session_that_fails_to_save_counts_no_play() {
        let db = Database::open_in_memory().unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("b.ogg", 10, 100)])).unwrap();
        let id = file(&db, "b.ogg").id;
        db.conn
            .execute_batch(
                "CREATE TRIGGER no_sessions BEFORE INSERT ON sessions BEGIN SELECT RAISE(ABORT, 'full'); END;",
            )
            .unwrap();
        assert!(db.insert_session_counting_local_play(&crate::db::test_helpers::guided_session(), Some(id)).is_err());
        assert_eq!(file(&db, "b.ogg").play_count, 0);
    }

    #[test]
    fn a_failed_scan_changes_no_file() {
        let db = Database::open_in_memory().unwrap();
        db.apply_local_scan(ROOT, &walk(&[sized("a.ogg", 10, 100)])).unwrap();
        assert!(db.apply_local_scan(ROOT, &FolderScan::Unreachable).unwrap().is_none());
        let a = file(&db, "a.ogg");
        assert!(!a.missing);
    }
}
