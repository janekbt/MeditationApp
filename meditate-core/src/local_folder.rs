//! What the Guided Local Folder page shows (GitHub #4): the Folders
//! view one level at a time, the List view in the chosen order, the
//! folder line with the reading progress, and Starred Files with the
//! library and the local files together. The apps draw these rows
//! and translate their own text.

use crate::db::{Database, GuidedFile, LocalGuidedFile, Result};

/// One row of the Folders view.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FolderRow<'a> {
    /// A subfolder with what is directly inside it.
    Folder { name: String, path: String, folders: u32, files: u32 },
    File(&'a LocalGuidedFile),
}

/// A file the views offer: found by the last scan, its length read.
fn shown(f: &LocalGuidedFile) -> bool {
    !f.missing && f.duration_secs.is_some()
}

/// The rows of folder `dir` (`""` is the chosen folder itself, else a
/// `/`-separated path under it): subfolders first, then files, each
/// by name. Only files `shown` count.
pub fn folder_view<'a>(files: &'a [LocalGuidedFile], dir: &str) -> Vec<FolderRow<'a>> {
    use std::collections::{BTreeSet, HashMap};
    let prefix = if dir.is_empty() { String::new() } else { format!("{dir}/") };
    // Subfolder name -> (its direct subfolders, its direct file count).
    let mut folders: HashMap<&str, (BTreeSet<&str>, u32)> = HashMap::new();
    let mut here = Vec::new();
    for file in files.iter().filter(|f| shown(f)) {
        let Some(rest) = file.rel_path.strip_prefix(&prefix) else { continue };
        match rest.split_once('/') {
            None => here.push(file),
            Some((sub, below)) => {
                let entry = folders.entry(sub).or_default();
                match below.split_once('/') {
                    None => entry.1 += 1,
                    Some((deeper, _)) => {
                        entry.0.insert(deeper);
                    }
                }
            }
        }
    }
    let mut folders: Vec<_> = folders.into_iter().collect();
    folders.sort_by(|(a, _), (b, _)| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    here.sort_by(|a, b| by_name(a, b));
    folders
        .into_iter()
        .map(|(name, (subs, count))| FolderRow::Folder {
            name: name.to_string(),
            path: format!("{prefix}{name}"),
            folders: subs.len() as u32,
            files: count,
        })
        .chain(here.into_iter().map(FolderRow::File))
        .collect()
}

fn by_name(a: &LocalGuidedFile, b: &LocalGuidedFile) -> std::cmp::Ordering {
    file_name(&a.rel_path)
        .to_lowercase()
        .cmp(&file_name(&b.rel_path).to_lowercase())
        .then_with(|| a.rel_path.cmp(&b.rel_path))
}

/// Page title and the path above it for folder `dir`:
/// `"Retreats/Autumn 2025/Day 3"` gives `("Day 3", Some("Retreats / Autumn 2025"))`.
pub fn folder_title(dir: &str) -> (String, Option<String>) {
    match dir.rsplit_once('/') {
        Some((parent, name)) => (name.to_string(), Some(parent.replace('/', " / "))),
        None => (dir.to_string(), None),
    }
}

/// A file's name without folder and extension.
pub fn file_name(rel_path: &str) -> &str {
    let name = rel_path.rsplit('/').next().unwrap_or(rel_path);
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem,
        _ => name,
    }
}

/// The folder a file is in, shown as `Retreats / Autumn 2025`; empty
/// for a file in the chosen folder itself.
pub fn folder_label(rel_path: &str) -> String {
    rel_path.rsplit_once('/').map(|(dir, _)| dir.replace('/', " / ")).unwrap_or_default()
}

/// The List view's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListSort {
    Name,
    Length,
    MostPlayed,
    LeastPlayed,
}

impl ListSort {
    /// The order the sort choices are offered in, in both apps.
    pub const ORDER: [ListSort; 4] = [ListSort::Name, ListSort::Length, ListSort::MostPlayed, ListSort::LeastPlayed];
}

/// What a file row's second line says; each app words it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileParts {
    /// Its folder, in the List view and only below the chosen folder.
    pub folder: Option<String>,
    pub secs: u32,
    pub plays: u32,
}

pub fn file_parts(file: &LocalGuidedFile, with_folder: bool) -> FileParts {
    FileParts {
        folder: with_folder.then(|| folder_label(&file.rel_path)).filter(|f| !f.is_empty()),
        // The views show only files with a length.
        secs: file.duration_secs.unwrap_or_default(),
        plays: file.play_count,
    }
}

/// A folder row's counts: (folders, files), each only when not zero;
/// the files when both are.
pub fn counts(folders: u32, files: u32) -> (Option<u32>, Option<u32>) {
    match (folders, files) {
        (0, n) => (None, Some(n)),
        (n, 0) => (Some(n), None),
        (d, f) => (Some(d), Some(f)),
    }
}

/// Every file `shown` once, in `sort` order, ties by name.
pub fn list_view(files: &[LocalGuidedFile], sort: ListSort) -> Vec<&LocalGuidedFile> {
    let mut rows: Vec<&LocalGuidedFile> = files.iter().filter(|f| shown(f)).collect();
    rows.sort_by(|a, b| {
        let first = match sort {
            ListSort::Name => std::cmp::Ordering::Equal,
            ListSort::Length => a.duration_secs.cmp(&b.duration_secs),
            ListSort::MostPlayed => b.play_count.cmp(&a.play_count),
            ListSort::LeastPlayed => a.play_count.cmp(&b.play_count),
        };
        first.then_with(|| by_name(a, b))
    });
    rows
}

/// The folder line's count: the files the views offer.
pub fn folder_line(files: &[LocalGuidedFile]) -> u32 {
    files.iter().filter(|f| shown(f)).count() as u32
}

/// One refresh of the folder, as the refresh button shows it: the
/// lengths this run has to read and how many are done, and whether
/// the user tapped for it. Ids are kept, so a file queued twice
/// counts once.
#[derive(Debug, Default)]
pub struct RefreshProgress {
    tapped: bool,
    failed: bool,
    queued: std::collections::HashSet<i64>,
    done: std::collections::HashSet<i64>,
}

impl RefreshProgress {
    pub fn tap(&mut self) {
        self.tapped = true;
    }

    /// A file whose length this run will read.
    pub fn queued(&mut self, id: i64) {
        self.queued.insert(id);
    }

    /// A length read, or failed to read.
    pub fn finished(&mut self, id: i64) {
        self.done.insert(id);
    }

    /// Forget the queued files that are neither done nor `waiting`.
    fn keep(&mut self, waiting: impl Fn(i64) -> bool) {
        let done = &self.done;
        self.queued.retain(|id| done.contains(id) || waiting(*id));
    }

    /// A scan or length could not be saved or read; the app said so
    /// already. Counts only for a tapped refresh waiting for its
    /// message, so a failed pick can't silence a later refresh.
    pub fn write_failed(&mut self) {
        self.failed |= self.tapped;
    }

    /// Percent of this run's lengths done; None while there are none
    /// (the folder itself is still being walked).
    pub fn percent(&self) -> Option<u32> {
        let total = self.queued.len();
        let done = self.done.intersection(&self.queued).count();
        (total > 0).then(|| (done * 100 / total) as u32)
    }

    /// Call on every redraw. When nothing is read any more, starts the
    /// next run afresh and returns true once if the user tapped for
    /// this one, the folder could be read and everything was saved.
    pub fn settle(&mut self, busy: bool, unreachable: bool) -> bool {
        if busy {
            return false;
        }
        self.queued.clear();
        self.done.clear();
        let failed = std::mem::take(&mut self.failed);
        std::mem::take(&mut self.tapped) && !unreachable && !failed
    }
}

/// How a finished length read ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read {
    Stored,
    /// Not stored: the file changed meanwhile (a rescan queued it
    /// again), or the save failed and said so.
    Dropped,
    Failed,
}

/// What the end of a scan tells the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanReport {
    /// A tapped refresh read everything.
    Refreshed,
    /// This many files couldn't be read.
    Unreadable(u32),
}

/// The Local Folder refresh in both apps: the walk, the lengths still
/// to read, the files that failed in this run of the app, and what the
/// refresh button and the end of a scan show. The apps walk and probe.
/// One rule holds it together: only the result for the version of a
/// file the last scan asked for counts.
#[derive(Debug, Default)]
pub struct LocalFolderJob {
    /// The folder being walked.
    scanning: Option<String>,
    unreachable: bool,
    /// What the last scan asked to read, each file at its version.
    wanted: std::collections::HashMap<i64, crate::db::Unread>,
    /// The wanted files whose read hasn't started, in the scan's order.
    queue: std::collections::VecDeque<i64>,
    /// Each read running, with the version it reads.
    reading: std::collections::HashMap<i64, crate::db::Unread>,
    /// Files whose read failed in this run, with the size and date then:
    /// a changed file is tried again.
    failed: std::collections::HashMap<i64, (u64, i64)>,
    /// A tapped refresh: files that failed are tried again.
    retry: bool,
    /// Tapped while a walk ran: walk again once it ends.
    rewalk: bool,
    /// Files whose read failed since the last report.
    unreadable: std::collections::HashSet<i64>,
    progress: RefreshProgress,
}

fn same_version(a: &crate::db::Unread, b: &crate::db::Unread) -> bool {
    (a.size, a.mtime) == (b.size, b.mtime)
}

impl LocalFolderJob {
    /// Start walking `root`; false while a walk runs (its end walks the
    /// folder chosen by then, or again after a tap). `tapped`: the user
    /// asked for it, so its end reports and files that failed before
    /// are tried again.
    pub fn begin_scan(&mut self, root: &str, tapped: bool) -> bool {
        if tapped {
            self.progress.tap();
            self.retry = true;
            self.rewalk = self.scanning.is_some();
        }
        if self.scanning.is_some() {
            return false;
        }
        self.scanning = Some(root.to_string());
        true
    }

    /// The walk ended, and `stored` is what saving it gave (`Err`: the
    /// save failed and said so; `Ok(None)`: unreachable). `chosen` is
    /// the folder chosen now. True when the folder must be walked
    /// (again) next; another folder's walk reads no lengths.
    pub fn scan_done(&mut self, stored: std::result::Result<Option<Vec<crate::db::Unread>>, ()>, chosen: Option<&str>) -> bool {
        let walked = self.scanning.take();
        if walked.is_none() || walked.as_deref() != chosen {
            // The chosen folder's walk comes next, after any tap.
            self.rewalk = false;
            if chosen.is_none() {
                // Its read failed, or no folder is chosen: no success.
                self.retry = false;
                self.progress.write_failed();
            }
            return chosen.is_some();
        }
        let again = std::mem::take(&mut self.rewalk);
        // A walk that began before the tap leaves its retry to the next.
        let retry = !again && std::mem::take(&mut self.retry);
        self.unreachable = matches!(stored, Ok(None));
        let Ok(unread) = stored else {
            self.progress.write_failed();
            return again;
        };
        // The scan says what still needs a length; nothing else is read.
        let old = std::mem::take(&mut self.wanted);
        let was_waiting: std::collections::HashSet<i64> = self.queue.drain(..).collect();
        for file in unread.unwrap_or_default() {
            let id = file.id;
            let read_now = self.reading.get(&id).is_some_and(|r| same_version(r, &file));
            let waiting = was_waiting.contains(&id) && old.get(&id).is_some_and(|w| same_version(w, &file));
            let failed = self.failed.get(&id) == Some(&(file.size, file.mtime));
            // A tapped retry already waiting or read keeps its place.
            if failed && !retry && !waiting && !read_now {
                continue;
            }
            self.progress.queued(id);
            if !read_now {
                self.queue.push_back(id);
                self.progress.done.remove(&id);
            }
            self.wanted.insert(id, file);
        }
        let wanted = &self.wanted;
        self.progress.keep(|id| wanted.contains_key(&id));
        again
    }

    /// The walk couldn't start: the folder shows as unreachable, a tap
    /// on it reports nothing later, and the reads running go on.
    pub fn walk_failed(&mut self) {
        self.scanning = None;
        self.unreachable = true;
        self.rewalk = false;
        // A tap for this walk (an earlier tapped walk took its retry).
        if std::mem::take(&mut self.retry) {
            self.progress.tapped = false;
        }
    }

    /// The next file to read, one at a time. A file whose older version
    /// is still read waits for that read to end.
    pub fn next_read(&mut self) -> Option<crate::db::Unread> {
        let at = self.queue.iter().position(|id| !self.reading.contains_key(id))?;
        let id = self.queue.remove(at)?;
        let file = self.wanted.get(&id)?.clone();
        self.reading.insert(id, file.clone());
        Some(file)
    }

    /// Every file waiting, to read as one batch.
    pub fn take_all(&mut self) -> Vec<crate::db::Unread> {
        std::iter::from_fn(|| self.next_read()).collect()
    }

    /// The result of a read of `file` counts: the last scan asks for
    /// that version.
    fn wants(&self, file: &crate::db::Unread) -> bool {
        self.wanted.get(&file.id).is_some_and(|w| same_version(w, file))
    }

    /// The folder being walked.
    pub fn walking(&self) -> Option<&str> {
        self.scanning.as_deref()
    }

    /// A read of `id` ended with its length (`None`: unreadable). The
    /// length is stored while the file is still that version; only a
    /// read the last scan asked for counts, and only its failed save is
    /// an error to show.
    pub fn finish_read(&mut self, db: &Database, id: i64, secs: Option<u32>) -> Result<()> {
        let Some(file) = self.reading.get(&id).cloned() else { return Ok(()) };
        let Some(secs) = secs else {
            self.length_done(id, Read::Failed);
            return Ok(());
        };
        let stored = db.set_local_file_length(&file, secs);
        if !self.wants(&file) {
            // Nobody waits for it: a failure means it is read again later.
            if let Err(e) = &stored {
                crate::log("guided.local", &format!("quiet length save FAILED: {e:?}"));
            }
            self.length_done(id, Read::Dropped);
            return Ok(());
        }
        let read = match &stored {
            Ok(true) => Read::Stored,
            _ => Read::Dropped,
        };
        self.length_done(id, read);
        stored.map(drop)
    }

    /// A read of `id` ended. Only a read of the version the last scan
    /// asked for counts; any other is ignored.
    pub fn length_done(&mut self, id: i64, read: Read) {
        let Some(file) = self.reading.remove(&id) else { return };
        if !self.wants(&file) {
            return;
        }
        self.wanted.remove(&id);
        self.progress.finished(id);
        match read {
            Read::Stored => {
                self.failed.remove(&id);
                self.unreadable.remove(&id);
            }
            Read::Dropped => {}
            Read::Failed => {
                self.failed.insert(id, (file.size, file.mtime));
                self.unreadable.insert(id);
            }
        }
    }

    /// The folder is walked or lengths are read whose results count.
    pub fn busy(&self) -> bool {
        self.scanning.is_some() || !self.queue.is_empty() || self.reading.values().any(|r| self.wants(r))
    }

    /// The last scan could not open the folder.
    pub fn unreachable(&self) -> bool {
        self.unreachable
    }

    /// Another folder was chosen: nothing is known about it yet, and
    /// the old folder's reads no longer count. Reads still running stay
    /// known, so a file isn't read twice when the folder comes back.
    pub fn folder_chosen(&mut self) {
        self.unreachable = false;
        self.retry = false;
        self.rewalk = false;
        self.wanted.clear();
        self.queue.clear();
        self.unreadable.clear();
        self.progress = RefreshProgress::default();
    }

    /// A save failed and said so: a tapped refresh doesn't say it worked.
    pub fn write_failed(&mut self) {
        self.progress.write_failed();
    }

    /// The refresh button's share of this run's lengths.
    pub fn percent(&self) -> Option<u32> {
        self.progress.percent().filter(|_| self.busy())
    }

    /// Call after every change. Once nothing runs: what to tell the
    /// user about the scan that ended, once.
    pub fn settle(&mut self) -> Option<ScanReport> {
        if self.busy() {
            return None;
        }
        let refreshed = self.progress.settle(false, self.unreachable);
        match std::mem::take(&mut self.unreadable).len() as u32 {
            0 => refreshed.then_some(ScanReport::Refreshed),
            n => Some(ScanReport::Unreadable(n)),
        }
    }
}

/// One row of Starred Files on the Guided screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StarredGuided {
    Library(GuidedFile),
    /// `found` is false when the file is missing, has no length read,
    /// or belongs to a folder that is no longer the chosen one.
    Local { file: LocalGuidedFile, found: bool },
}

/// A Starred Files row: a library file by uuid or a local file by id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StarredGuidedId {
    Library(String),
    Local(i64),
}

impl StarredGuidedId {
    /// The row's key in both apps: the uuid, or `local:<id>`.
    pub fn key(&self) -> String {
        match self {
            StarredGuidedId::Library(uuid) => uuid.clone(),
            StarredGuidedId::Local(id) => format!("local:{id}"),
        }
    }

    pub fn from_key(key: &str) -> Self {
        match key.strip_prefix("local:").map(str::parse::<i64>) {
            Some(Ok(id)) => StarredGuidedId::Local(id),
            _ => StarredGuidedId::Library(key.to_string()),
        }
    }
}

/// Starred library and local files in the user's order: by order key
/// (a library file's `created_iso`, a local file's `star_key`), library
/// first on a tie; local files without a key after them, by name.
pub fn starred_guided_from_db(db: &Database) -> Result<Vec<StarredGuided>> {
    let current = crate::db::local_folder_from_db(db)?;
    let local = |file: LocalGuidedFile| {
        let found = shown(&file) && current.as_deref() == Some(file.root.as_str());
        StarredGuided::Local { file, found }
    };
    let mut keyed: Vec<StarredGuided> = crate::db::list_guided_files_from_db(db)?
        .into_iter()
        .filter(|g| g.is_starred)
        .map(StarredGuided::Library)
        .collect();
    let (with_key, mut unkeyed): (Vec<_>, Vec<_>) =
        crate::db::list_starred_local_files_from_db(db)?.into_iter().partition(|f| f.star_key.is_some());
    keyed.extend(with_key.into_iter().map(local));
    keyed.sort_by(|a, b| a.key().cmp(&b.key()));
    unkeyed.sort_by(by_name);
    keyed.extend(unkeyed.into_iter().map(local));
    Ok(keyed)
}

/// Synced `settings` keys, like the rest of the UI state.
const LIST_VIEW_KEY: &str = "guided_local_list_view";
const LIST_SORT_KEY: &str = "guided_local_sort";

/// True when the page shows the List view instead of Folders.
pub fn list_view_on_from_db(db: &Database) -> bool {
    crate::settings_keys::read_bool(db, LIST_VIEW_KEY, false)
}

pub fn set_list_view_on(db: &Database, on: bool) -> Result<()> {
    db.set_setting(LIST_VIEW_KEY, crate::settings_keys::format_bool(on))
}

pub fn list_sort_from_db(db: &Database) -> ListSort {
    match crate::settings_keys::read_str(db, LIST_SORT_KEY, "name").as_str() {
        "length" => ListSort::Length,
        "most_played" => ListSort::MostPlayed,
        "least_played" => ListSort::LeastPlayed,
        _ => ListSort::Name,
    }
}

pub fn set_list_sort(db: &Database, sort: ListSort) -> Result<()> {
    let value = match sort {
        ListSort::Name => "name",
        ListSort::Length => "length",
        ListSort::MostPlayed => "most_played",
        ListSort::LeastPlayed => "least_played",
    };
    db.set_setting(LIST_SORT_KEY, value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{FolderScan, ScannedFile};

    fn f(rel_path: &str, secs: Option<u32>, plays: u32) -> LocalGuidedFile {
        LocalGuidedFile {
            id: 0,
            root: "/m".into(),
            rel_path: rel_path.into(),
            size: 1,
            mtime: 1,
            duration_secs: secs,
            is_starred: false,
            play_count: plays,
            missing: false,
            star_key: None,
        }
    }

    fn names(rows: &[FolderRow]) -> Vec<String> {
        rows.iter()
            .map(|r| match r {
                FolderRow::Folder { name, .. } => name.clone(),
                FolderRow::File(file) => file_name(&file.rel_path).to_string(),
            })
            .collect()
    }

    #[test]
    fn folders_view_lists_subfolders_then_files_by_name() {
        let files = [
            f("b.ogg", Some(60), 0),
            f("Sleep/x.ogg", Some(60), 0),
            f("a.ogg", Some(60), 0),
            f("Morning/y.ogg", Some(60), 0),
            f("gone.ogg", Some(60), 0),
        ];
        let mut files = files.to_vec();
        files[4].missing = true;
        assert_eq!(names(&folder_view(&files, "")), vec!["Morning", "Sleep", "a", "b"]);
    }

    #[test]
    fn folders_that_differ_only_in_case_keep_their_order() {
        let files: Vec<_> = ["sleep/1.ogg", "Sleep/1.ogg", "SLEEP/1.ogg", "sLeep/1.ogg", "SleeP/1.ogg"]
            .iter()
            .map(|p| f(p, Some(60), 0))
            .collect();
        assert_eq!(names(&folder_view(&files, "")), vec!["SLEEP", "SleeP", "Sleep", "sLeep", "sleep"]);
    }

    #[test]
    fn a_folder_row_counts_its_own_folders_and_files() {
        let files: Vec<_> = [
            "Sleep/A/1.ogg", "Sleep/A/2.ogg", "Sleep/B/C/3.ogg",
            "Sleep/1.ogg", "Sleep/2.ogg", "Sleep/3.ogg", "Sleep/4.ogg", "Sleep/5.ogg",
        ]
        .iter()
        .map(|p| f(p, Some(60), 0))
        .collect();
        let rows = folder_view(&files, "");
        assert_eq!(
            rows,
            vec![FolderRow::Folder { name: "Sleep".into(), path: "Sleep".into(), folders: 2, files: 5 }]
        );
    }

    #[test]
    fn folders_view_opens_any_depth() {
        let files = [
            f("Retreats/Autumn 2025/Day 3/Evening talks/t.ogg", Some(60), 0),
            f("Retreats/Autumn 2025/Day 3/Body scan, long.ogg", Some(60), 0),
            f("Retreats/Autumn 2025/Day 2/other.ogg", Some(60), 0),
            f("Day 3/elsewhere.ogg", Some(60), 0),
        ];
        let rows = folder_view(&files, "Retreats/Autumn 2025/Day 3");
        assert_eq!(names(&rows), vec!["Evening talks", "Body scan, long"]);
        assert_eq!(
            rows[0],
            FolderRow::Folder {
                name: "Evening talks".into(),
                path: "Retreats/Autumn 2025/Day 3/Evening talks".into(),
                folders: 0,
                files: 1,
            }
        );
        assert_eq!(
            folder_title("Retreats/Autumn 2025/Day 3"),
            ("Day 3".to_string(), Some("Retreats / Autumn 2025".to_string()))
        );
        assert_eq!(folder_title("Sleep"), ("Sleep".to_string(), None));
        assert_eq!(folder_label("Retreats/Autumn 2025/Day 3/x.ogg"), "Retreats / Autumn 2025 / Day 3");
        assert_eq!(folder_label("x.ogg"), "");
    }

    fn list_names(files: &[LocalGuidedFile], sort: ListSort) -> Vec<&str> {
        list_view(files, sort).into_iter().map(|f| file_name(&f.rel_path)).collect()
    }

    #[test]
    fn list_view_sorts_by_each_order_with_ties_by_name() {
        let mut files = vec![
            f("Sleep/c.ogg", Some(300), 0),
            f("b.ogg", Some(100), 3),
            f("Morning/a.ogg", Some(200), 0),
            f("d.ogg", Some(100), 9),
        ];
        files.push(LocalGuidedFile { missing: true, ..f("gone.ogg", Some(1), 0) });
        assert_eq!(list_names(&files, ListSort::Name), vec!["a", "b", "c", "d"]);
        assert_eq!(list_names(&files, ListSort::Length), vec!["b", "d", "a", "c"]);
        assert_eq!(list_names(&files, ListSort::MostPlayed), vec!["d", "b", "a", "c"]);
        assert_eq!(list_names(&files, ListSort::LeastPlayed), vec!["a", "c", "b", "d"]);
    }

    #[test]
    fn a_file_shows_once_its_length_is_read() {
        let files = vec![f("a.ogg", Some(60), 0), f("b.ogg", None, 0), f("Sub/c.ogg", None, 0)];
        assert_eq!(names(&folder_view(&files, "")), vec!["a"], "a folder of unread files doesn't show either");
        assert_eq!(list_names(&files, ListSort::Length), vec!["a"]);
        assert_eq!(folder_line(&files), 1);
        let file = LocalGuidedFile { root: "/m".into(), ..f("b.ogg", None, 0) };
        assert!(crate::guided::GuidedPick::from_local(&file, Some("/m")).is_none(), "nor can it be picked");
    }

    #[test]
    fn a_starred_file_being_read_again_is_not_offered() {
        let db = Database::open_in_memory().unwrap();
        db.set_local_folder("/m").unwrap();
        let one = |size| FolderScan::Found(vec![ScannedFile { rel_path: "a.ogg".into(), size, mtime: 1 }]);
        db.apply_local_scan("/m", &one(1)).unwrap();
        let id = crate::db::list_local_files_from_db(&db, "/m").unwrap()[0].id;
        db.set_local_file_starred(id, true).unwrap();
        db.set_local_file_duration(id, 60).unwrap();
        let found = |db: &Database| matches!(starred_guided_from_db(db).unwrap()[..], [StarredGuided::Local { found: true, .. }]);
        assert!(found(&db));
        db.apply_local_scan("/m", &one(2)).unwrap();
        assert!(!found(&db), "changed on disk: not offered until read again");
    }

    #[test]
    fn folder_line_counts_files_still_there() {
        let mut files: Vec<_> = (0..41).map(|i| f(&format!("{i}.ogg"), (i < 29).then_some(60), 0)).collect();
        files.push(LocalGuidedFile { missing: true, ..f("gone.ogg", Some(60), 0) });
        assert_eq!(folder_line(&files), 29);
    }

    #[test]
    fn a_tapped_refresh_reports_once_when_done() {
        let mut p = RefreshProgress::default();
        // A refresh the page started itself: no report.
        p.queued(1);
        p.finished(1);
        assert!(!p.settle(false, false));
        p.tap();
        assert!(!p.settle(true, false), "not while it runs");
        assert!(p.settle(false, false));
        assert!(!p.settle(false, false), "once");
    }

    #[test]
    fn an_unreachable_folder_reports_no_refresh() {
        let mut p = RefreshProgress::default();
        p.tap();
        assert!(!p.settle(false, true));
        assert!(!p.settle(false, false), "the tap was used up");
    }

    #[test]
    fn a_failed_write_reports_no_refresh() {
        let mut p = RefreshProgress::default();
        p.tap();
        p.write_failed();
        assert!(!p.settle(false, false));
        p.tap();
        assert!(p.settle(false, false), "the next run starts clean");
    }

    #[test]
    fn a_failure_with_no_tapped_refresh_is_forgotten() {
        let mut p = RefreshProgress::default();
        // A picked file's length couldn't be read: no refresh waits.
        p.queued(7);
        p.write_failed();
        p.tap();
        assert!(p.settle(false, false), "the later refresh still reports");
    }

    #[test]
    fn the_refresh_percentage_counts_this_runs_files() {
        let mut p = RefreshProgress::default();
        assert_eq!(p.percent(), None, "walking: no number");
        for id in 1..=4 {
            p.queued(id);
        }
        p.queued(2); // picked: read first, still one file
        assert_eq!(p.percent(), Some(0));
        p.finished(2);
        assert_eq!(p.percent(), Some(25));
        p.finished(1);
        p.finished(3);
        assert_eq!(p.percent(), Some(75));
        p.finished(4);
        p.settle(false, false);
        assert_eq!(p.percent(), None, "the next run starts afresh");
    }

    fn unread(id: i64, size: u64) -> crate::db::Unread {
        crate::db::Unread { id, root: "/m".into(), rel_path: format!("{id}.ogg"), size, mtime: 1 }
    }

    fn walked(job: &mut LocalFolderJob, ids: &[i64], tapped: bool) {
        assert!(job.begin_scan("/m", tapped));
        assert!(!job.scan_done(Ok(Some(ids.iter().map(|id| unread(*id, 1)).collect())), Some("/m")));
    }

    fn ids(items: Vec<crate::db::Unread>) -> Vec<i64> {
        items.into_iter().map(|u| u.id).collect()
    }

    #[test]
    fn a_scan_reads_each_unread_file_once() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[3], false);
        walked(&mut job, &[1, 2, 3], false);
        assert!(job.busy());
        assert_eq!(job.next_read().map(|u| u.id), Some(1), "in the scan's order");
        walked(&mut job, &[1, 2, 3], false);
        assert_eq!(job.queue.len(), 2, "1's read runs: not queued again");
        job.length_done(1, Read::Stored);
        assert_eq!(job.progress.percent(), Some(33), "three files this run");
        assert_eq!(ids(job.take_all()), vec![2, 3], "each once");
        job.length_done(2, Read::Stored);
        assert!(job.busy(), "3 still reads");
        job.length_done(3, Read::Stored);
        assert!(!job.busy());
        assert_eq!(job.settle(), None, "not tapped, nothing failed");
    }

    #[test]
    fn a_folder_chosen_during_the_walk_is_walked_next() {
        let mut job = LocalFolderJob::default();
        assert!(job.begin_scan("/a", false));
        assert!(!job.begin_scan("/b", false), "one walk at a time");
        assert!(job.scan_done(Ok(Some(vec![unread(1, 1)])), Some("/b")), "walk the new folder next");
        assert!(job.next_read().is_none(), "no length of the old walk");
        assert!(job.begin_scan("/b", false));
    }

    #[test]
    fn a_scan_that_cant_be_saved_reads_no_lengths() {
        let mut job = LocalFolderJob::default();
        assert!(job.begin_scan("/m", true));
        assert!(!job.scan_done(Err(()), Some("/m")));
        assert!(job.next_read().is_none());
        assert!(!job.unreachable());
        assert_eq!(job.settle(), None, "no Folder refreshed");
        assert!(job.begin_scan("/m", false));
        assert!(!job.scan_done(Ok(None), Some("/m")));
        assert!(job.unreachable());
    }

    #[test]
    fn a_failed_file_is_read_again_only_on_a_tapped_refresh() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        job.next_read();
        job.length_done(1, Read::Failed);
        assert_eq!(job.settle(), Some(ScanReport::Unreadable(1)));
        walked(&mut job, &[1], false);
        assert!(job.next_read().is_none(), "the page opened again");
        assert_eq!(job.settle(), None, "and says nothing again");
        walked(&mut job, &[1], true);
        assert_eq!(job.next_read().map(|u| u.id), Some(1), "a tapped refresh tries again");
        job.length_done(1, Read::Stored);
        assert_eq!(job.settle(), Some(ScanReport::Refreshed));
    }

    #[test]
    fn a_dropped_length_is_read_again() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        assert_eq!(job.next_read().map(|u| u.size), Some(1));
        // Replaced while read: the rescan queues the new version.
        assert!(job.begin_scan("/m", false));
        job.scan_done(Ok(Some(vec![unread(1, 2)])), Some("/m"));
        assert!(job.next_read().is_none(), "the new version waits for the old read");
        assert_eq!(job.reading.get(&1).map(|u| u.size), Some(1), "the old read keeps its size for the guard");
        job.length_done(1, Read::Dropped);
        assert_eq!(job.next_read().map(|u| u.size), Some(2));
        job.length_done(1, Read::Stored);
        assert!(!job.busy());
        // Replaced while it waits in the queue: the queue holds the new version.
        walked(&mut job, &[2], false);
        assert!(job.begin_scan("/m", false));
        job.scan_done(Ok(Some(vec![unread(2, 5)])), Some("/m"));
        assert_eq!(job.next_read().map(|u| u.size), Some(5));
        job.length_done(2, Read::Stored);
        job.length_done(1, Read::Failed);
        assert_eq!(job.settle(), None, "a result nobody waits for is ignored");
    }

    #[test]
    fn a_failed_file_that_changed_is_read_again() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        job.next_read();
        job.length_done(1, Read::Failed);
        job.settle();
        assert!(job.begin_scan("/m", false));
        job.scan_done(Ok(Some(vec![unread(1, 2)])), Some("/m"));
        assert_eq!(job.next_read().map(|u| u.size), Some(2), "a new version, read on the page's own scan");
    }

    #[test]
    fn another_folder_drops_the_old_folders_reads() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1, 2, 3], true);
        job.next_read();
        assert!(job.begin_scan("/m", true), "a tapped refresh of the old folder");
        job.folder_chosen();
        assert!(job.scan_done(Ok(Some(vec![])), Some("/n")), "walk the new folder");
        assert!(!job.retry, "the old tap doesn't retry the new folder's failures");
        job.length_done(1, Read::Failed);
        assert!(!job.busy(), "nothing of the old folder waits");
        assert_eq!(job.settle(), None, "and nothing of it is reported");
        assert_eq!(job.percent(), None);
    }

    #[test]
    fn the_job_reports_no_refresh_for_an_unreachable_folder_or_a_failed_write() {
        let mut job = LocalFolderJob::default();
        assert!(job.begin_scan("/m", true));
        job.scan_done(Ok(None), Some("/m"));
        assert_eq!(job.settle(), None, "unreachable");
        walked(&mut job, &[1], true);
        job.next_read();
        job.write_failed();
        job.length_done(1, Read::Dropped);
        assert_eq!(job.settle(), None, "a failed save");
        walked(&mut job, &[], true);
        assert_eq!(job.settle(), Some(ScanReport::Refreshed), "the next tapped refresh reports");
    }

    #[test]
    fn a_walk_that_cant_start_reports_nothing_later() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        job.next_read();
        assert!(job.begin_scan("/m", true), "tapped while a length is read");
        job.walk_failed();
        assert!(job.unreachable());
        walked(&mut job, &[], false);
        job.length_done(1, Read::Stored);
        assert_eq!(job.settle(), None, "the untapped scan after it says nothing");
    }

    #[test]
    fn a_file_back_to_the_version_being_read_drops_the_newer_one() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        job.next_read();
        assert!(job.begin_scan("/m", false));
        job.scan_done(Ok(Some(vec![unread(1, 2)])), Some("/m"));
        walked(&mut job, &[1], false);
        job.length_done(1, Read::Stored);
        assert!(job.next_read().is_none(), "no read of the version that's gone");
    }

    #[test]
    fn a_waiting_file_the_next_scan_no_longer_asks_for_is_not_read() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1, 2], false);
        walked(&mut job, &[2], false);
        assert_eq!(ids(job.take_all()), vec![2], "1 was deleted");
        job.length_done(2, Read::Stored);
        walked(&mut job, &[3, 4], false);
        assert_eq!(job.next_read().map(|u| u.id), Some(3));
        assert!(job.begin_scan("/m", false));
        job.scan_done(Ok(None), Some("/m"));
        assert!(job.next_read().is_none(), "nothing is read from a folder that can't be reached");
        job.length_done(3, Read::Failed);
        assert_eq!(job.settle(), None, "and a read running then reports nothing");
        assert_eq!(job.progress.percent(), None);
        // Android hands the whole queue over: a file deleted meanwhile.
        walked(&mut job, &[5, 6], false);
        job.take_all();
        walked(&mut job, &[6], false);
        job.length_done(5, Read::Failed);
        assert_eq!(job.percent(), Some(0), "5 is gone, 6 still reads");
        job.length_done(6, Read::Stored);
        assert_eq!(job.settle(), None, "5 is gone: not unreadable");
    }

    #[test]
    fn a_retry_waiting_in_the_queue_survives_an_untapped_scan() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        job.next_read();
        job.length_done(1, Read::Failed);
        job.settle();
        walked(&mut job, &[1, 2], true);
        assert!(job.begin_scan("/m", false), "the page opened again");
        job.scan_done(Ok(Some(vec![unread(1, 1), unread(2, 1)])), Some("/m"));
        assert_eq!(ids(job.take_all()), vec![1, 2], "the tapped retry still waits");
    }

    #[test]
    fn the_percentage_ends_at_the_files_still_read() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1, 2, 3], true);
        let first = job.next_read().unwrap().id;
        job.length_done(first, Read::Stored);
        walked(&mut job, &[2], false);
        assert_eq!(job.percent(), Some(50), "3 is gone");
    }

    #[test]
    fn only_the_version_asked_for_counts() {
        // Replaced while read: the old read fails, the new one works.
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        job.next_read();
        assert!(job.begin_scan("/m", false));
        job.scan_done(Ok(Some(vec![unread(1, 2)])), Some("/m"));
        job.length_done(1, Read::Failed);
        assert_eq!(job.percent(), Some(0), "the new version still waits");
        assert_eq!(job.next_read().map(|u| u.size), Some(2));
        job.length_done(1, Read::Stored);
        assert_eq!(job.settle(), None, "nothing couldn't be read");
        // One file failing twice in a run counts once.
        walked(&mut job, &[7, 8], false);
        job.next_read();
        job.length_done(7, Read::Failed);
        walked(&mut job, &[7, 8], true);
        assert_eq!(job.percent(), Some(0), "7 waits again");
        for u in job.take_all() {
            let read = if u.id == 7 { Read::Failed } else { Read::Stored };
            job.length_done(u.id, read);
        }
        assert_eq!(job.settle(), Some(ScanReport::Unreadable(1)));
    }

    #[test]
    fn a_tap_during_a_walk_walks_again() {
        let mut job = LocalFolderJob::default();
        assert!(job.begin_scan("/m", false), "the page opened");
        assert!(!job.begin_scan("/m", true), "tapped meanwhile");
        assert!(job.scan_done(Ok(Some(vec![])), Some("/m")), "a walk after the tap");
        // Both apps start it at once.
        assert!(job.begin_scan("/m", false));
        assert_eq!(job.settle(), None, "not yet");
        job.scan_done(Ok(Some(vec![])), Some("/m"));
        assert_eq!(job.settle(), Some(ScanReport::Refreshed));
    }

    #[test]
    fn a_walk_that_cant_start_keeps_the_reads_running() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        job.take_all();
        assert!(job.begin_scan("/m", true));
        job.walk_failed();
        job.length_done(1, Read::Failed);
        assert_eq!(job.settle(), Some(ScanReport::Unreadable(1)), "a real failure still says so");
    }

    #[test]
    fn a_retry_being_read_survives_an_untapped_scan() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        job.next_read();
        job.length_done(1, Read::Failed);
        job.settle();
        walked(&mut job, &[1], true);
        let file = job.next_read().unwrap();
        assert!(job.wants(&file));
        walked(&mut job, &[1], false);
        job.length_done(1, Read::Failed);
        assert_eq!(job.settle(), Some(ScanReport::Unreadable(1)), "not Folder refreshed");
    }

    #[test]
    fn a_tap_during_a_walk_retries_once() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        job.next_read();
        job.length_done(1, Read::Failed);
        job.settle();
        assert!(job.begin_scan("/m", false));
        assert!(!job.begin_scan("/m", true));
        assert!(job.scan_done(Ok(Some(vec![unread(1, 1)])), Some("/m")));
        assert!(job.next_read().is_none(), "the walk before the tap doesn't retry");
        assert!(job.begin_scan("/m", false));
        job.scan_done(Ok(Some(vec![unread(1, 1)])), Some("/m"));
        assert_eq!(job.next_read().map(|u| u.id), Some(1), "the walk after it does");
    }

    #[test]
    fn the_same_folder_again_reads_nothing_twice() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], false);
        let running = job.next_read().unwrap();
        job.folder_chosen();
        assert!(!job.wants(&running), "its result no longer counts");
        walked(&mut job, &[1], false);
        assert!(job.next_read().is_none(), "it waits for the read still running");
        assert_eq!(job.percent(), Some(0), "and counts in the share");
    }

    #[test]
    fn reads_that_no_longer_count_keep_nothing_busy() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1, 2, 3], false);
        job.take_all();
        job.folder_chosen();
        walked(&mut job, &[], true);
        assert!(!job.busy(), "the old folder's batch runs on unseen");
        assert_eq!(job.settle(), Some(ScanReport::Refreshed));
    }

    #[test]
    fn a_tap_during_the_old_folders_walk_walks_the_new_one_once() {
        let mut job = LocalFolderJob::default();
        assert!(job.begin_scan("/a", false));
        job.folder_chosen();
        assert!(!job.begin_scan("/b", true));
        assert!(job.scan_done(Ok(Some(vec![])), Some("/b")));
        assert!(job.begin_scan("/b", false));
        assert!(!job.scan_done(Ok(Some(vec![])), Some("/b")), "once");
        assert_eq!(job.settle(), Some(ScanReport::Refreshed));
    }

    #[test]
    fn an_untapped_walk_that_cant_start_keeps_a_tapped_refresh() {
        let mut job = LocalFolderJob::default();
        walked(&mut job, &[1], true);
        job.next_read();
        assert!(job.begin_scan("/m", false));
        job.walk_failed();
        job.length_done(1, Read::Stored);
        assert_eq!(job.settle(), None, "unreachable now: no success");
        // The tap was this walk's: it is gone.
        assert!(job.begin_scan("/m", true));
        job.walk_failed();
        assert!(!job.progress.tapped);
        // A tapped walk that worked, then an untapped one that can't start, then one that works.
        walked(&mut job, &[2], true);
        job.next_read();
        assert!(job.begin_scan("/m", false));
        job.walk_failed();
        walked(&mut job, &[], false);
        job.length_done(2, Read::Stored);
        assert_eq!(job.settle(), Some(ScanReport::Refreshed), "the tap still reports");
    }

    #[test]
    fn a_walk_whose_folder_cant_be_read_back_reports_no_success() {
        let mut job = LocalFolderJob::default();
        assert!(job.begin_scan("/m", true));
        assert!(!job.scan_done(Ok(Some(vec![unread(1, 1)])), None), "the chosen folder couldn't be read");
        assert_eq!(job.settle(), None, "no Folder refreshed");
        assert!(!job.retry);
    }

    #[test]
    fn a_finished_read_is_stored_by_the_rule() {
        let db = Database::open_in_memory().unwrap();
        let unread = db.apply_local_scan("/m", &FolderScan::Found(vec![
            ScannedFile { rel_path: "a.ogg".into(), size: 1, mtime: 1 },
            ScannedFile { rel_path: "b.ogg".into(), size: 1, mtime: 1 },
        ])).unwrap().unwrap();
        let (a, b) = (unread[0].id, unread[1].id);
        let mut job = LocalFolderJob::default();
        assert!(job.begin_scan("/m", false));
        job.scan_done(Ok(Some(unread)), Some("/m"));
        job.take_all();
        job.finish_read(&db, a, Some(60)).unwrap();
        let length = |id| crate::db::find_local_file_from_db(&db, id).unwrap().unwrap().duration_secs;
        assert_eq!(length(a), Some(60), "a wanted read is stored and counts");
        job.folder_chosen();
        job.finish_read(&db, b, Some(70)).unwrap();
        assert_eq!(length(b), Some(70), "one no scan asks for is still stored, quietly");
        assert!(!job.busy());
        job.finish_read(&db, 999, None).unwrap();
        assert_eq!(job.settle(), None, "nothing failed that counts");
    }

    #[test]
    fn a_scan_with_unreadable_files_counts_them() {
        for tapped in [true, false] {
            let mut job = LocalFolderJob::default();
            walked(&mut job, &[1, 2, 3], tapped);
            let first = job.next_read().unwrap().id;
            job.length_done(first, Read::Stored);
            for u in job.take_all() {
                job.length_done(u.id, Read::Failed);
            }
            assert_eq!(job.settle(), Some(ScanReport::Unreadable(2)), "tapped: {tapped}");
            assert_eq!(job.settle(), None, "once");
        }
    }

    #[test]
    fn rows_show_only_what_is_there() {
        let deep = f("Retreats/Day 3/a.ogg", Some(600), 0);
        assert_eq!(
            file_parts(&deep, true),
            FileParts { folder: Some("Retreats / Day 3".into()), secs: 600, plays: 0 }
        );
        assert_eq!(file_parts(&deep, false).folder, None, "the Folders view");
        assert_eq!(file_parts(&f("a.ogg", Some(60), 4), true), FileParts { folder: None, secs: 60, plays: 4 });
        assert_eq!(counts(2, 0), (Some(2), None));
        assert_eq!(counts(0, 3), (None, Some(3)));
        assert_eq!(counts(2, 3), (Some(2), Some(3)));
        assert_eq!(counts(0, 0), (None, Some(0)));
        assert_eq!(ListSort::ORDER[1], ListSort::Length);
    }

    #[test]
    fn starred_files_list_library_and_local_files() {
        let db = Database::open_in_memory().unwrap();
        db.insert_guided_file_with_uuid("g1", "Loving kindness", "g.ogg", 1080, true).unwrap();
        db.insert_guided_file_with_uuid("g2", "Not starred", "h.ogg", 60, false).unwrap();
        db.set_local_folder("/m").unwrap();
        let scan = |names: &[&str]| {
            FolderScan::Found(
                names.iter().map(|n| ScannedFile { rel_path: (*n).into(), size: 1, mtime: 1 }).collect(),
            )
        };
        db.apply_local_scan("/m", &scan(&["Sleep/Body scan.ogg", "Walking.ogg", "x.ogg"])).unwrap();
        for file in crate::db::list_local_files_from_db(&db, "/m").unwrap() {
            if file.rel_path != "x.ogg" {
                db.set_local_file_starred(file.id, true).unwrap();
            }
        }
        db.apply_local_scan("/m", &scan(&["Sleep/Body scan.ogg", "x.ogg"])).unwrap();
        let body_scan = crate::db::list_local_files_from_db(&db, "/m").unwrap()[0].id;
        db.set_local_file_duration(body_scan, 1380).unwrap();
        let rows = starred_guided_from_db(&db).unwrap();
        assert!(
            rows.iter().any(|r| matches!(r, StarredGuided::Local { file, found: true } if file.duration_secs == Some(1380))),
            "the local entry carries its length"
        );
        let summary: Vec<(String, Option<bool>)> = rows
            .iter()
            .map(|r| match r {
                StarredGuided::Library(g) => (g.name.clone(), None),
                StarredGuided::Local { file, found } => (file_name(&file.rel_path).to_string(), Some(*found)),
            })
            .collect();
        assert_eq!(
            summary,
            vec![
                ("Loving kindness".to_string(), None),
                ("Body scan".to_string(), Some(true)),
                ("Walking".to_string(), Some(false)),
            ]
        );
        // Another folder chosen: the old folder's stars are not found.
        db.set_local_folder("/other").unwrap();
        let rows = starred_guided_from_db(&db).unwrap();
        assert!(rows.iter().all(|r| !matches!(r, StarredGuided::Local { found: true, .. })));
    }

    fn starred_names(db: &Database) -> Vec<String> {
        starred_guided_from_db(db)
            .unwrap()
            .iter()
            .map(|r| match r {
                StarredGuided::Library(g) => g.name.clone(),
                StarredGuided::Local { file, .. } => file_name(&file.rel_path).to_string(),
            })
            .collect()
    }

    /// Starred library files with uuids "a", "b", ... named "A", "B",
    /// ... in that order; local files under /m named by `locals`,
    /// starred.
    fn starred_setup(db: &Database, library: &[&str], locals: &[&str]) {
        for name in library {
            let uuid = name.to_lowercase();
            db.insert_guided_file_with_uuid(&uuid, name, &format!("guided/{uuid}.ogg"), 60, true).unwrap();
        }
        db.set_local_folder("/m").unwrap();
        let files = locals.iter().map(|n| ScannedFile { rel_path: format!("{n}.ogg"), size: 1, mtime: 1 }).collect();
        db.apply_local_scan("/m", &FolderScan::Found(files)).unwrap();
        for file in crate::db::list_local_files_from_db(db, "/m").unwrap() {
            db.set_local_file_starred(file.id, true).unwrap();
        }
    }

    fn local(db: &Database, name: &str) -> StarredGuidedId {
        let path = format!("{name}.ogg");
        let id = crate::db::list_local_files_from_db(db, "/m").unwrap().into_iter().find(|f| f.rel_path == path).unwrap().id;
        StarredGuidedId::Local(id)
    }

    fn library(uuid: &str) -> StarredGuidedId {
        StarredGuidedId::Library(uuid.into())
    }

    #[test]
    fn a_local_file_moves_between_library_files_without_sync() {
        let db = Database::open_in_memory().unwrap();
        starred_setup(&db, &["A", "B"], &["x"]);
        assert_eq!(starred_names(&db), ["A", "B", "x"]);
        let before = crate::db::test_helpers::sent(&db);
        db.move_starred_guided(&local(&db, "x"), 1).unwrap();
        assert_eq!(starred_names(&db), ["A", "x", "B"]);
        assert_eq!(crate::db::test_helpers::sent(&db), before);
    }

    #[test]
    fn a_library_file_moved_past_only_local_files_writes_no_sync() {
        let db = Database::open_in_memory().unwrap();
        starred_setup(&db, &["A", "B"], &["x", "y"]);
        let before = crate::db::test_helpers::sent(&db);
        db.move_starred_guided(&library("b"), 3).unwrap();
        assert_eq!(starred_names(&db), ["A", "x", "y", "B"]);
        db.move_starred_guided(&library("a"), 2).unwrap();
        assert_eq!(starred_names(&db), ["x", "y", "A", "B"]);
        assert_eq!(crate::db::test_helpers::sent(&db), before);
    }

    #[test]
    fn a_library_reorder_reaches_the_other_device() {
        let one = Database::open_in_memory().unwrap();
        let two = Database::open_in_memory().unwrap();
        starred_setup(&one, &["A", "B"], &["x"]);
        one.move_starred_guided(&local(&one, "x"), 1).unwrap();
        crate::db::test_helpers::push(&one, &two);
        let before = crate::db::test_helpers::sent(&one);
        one.move_starred_guided(&library("b"), 0).unwrap();
        assert_eq!(starred_names(&one), ["B", "A", "x"]);
        assert_eq!(crate::db::test_helpers::sent(&one), before + 1);
        crate::db::test_helpers::push(&one, &two);
        assert_eq!(starred_names(&two), ["B", "A"]);
    }

    #[test]
    fn a_reorder_from_another_device_keeps_local_files_in_place() {
        let one = Database::open_in_memory().unwrap();
        let two = Database::open_in_memory().unwrap();
        starred_setup(&one, &["A", "B", "C"], &["x"]);
        one.move_starred_guided(&local(&one, "x"), 1).unwrap();
        assert_eq!(starred_names(&one), ["A", "x", "B", "C"]);
        crate::db::test_helpers::push(&one, &two);
        two.move_starred_guided(&library("c"), 0).unwrap();
        crate::db::test_helpers::push(&two, &one);
        assert_eq!(starred_names(&one), ["C", "A", "x", "B"]);
    }

    #[test]
    fn a_move_on_manage_imports_shows_in_starred_files() {
        let db = Database::open_in_memory().unwrap();
        starred_setup(&db, &["A", "B", "C"], &["x"]);
        db.set_guided_file_starred("b", crate::db::StarredState::Unstarred).unwrap();
        db.move_starred_guided(&local(&db, "x"), 1).unwrap();
        assert_eq!(starred_names(&db), ["A", "x", "C"]);
        let before = crate::db::test_helpers::sent(&db);
        db.move_guided_file("c", 0).unwrap();
        let all: Vec<String> = crate::db::list_guided_files_from_db(&db).unwrap().into_iter().map(|g| g.name).collect();
        assert_eq!(all, ["C", "A", "B"]);
        assert_eq!(starred_names(&db), ["C", "A", "x"]);
        assert_eq!(crate::db::test_helpers::sent(&db), before + 1);
    }

    #[test]
    fn a_newly_starred_local_file_comes_last() {
        let db = Database::open_in_memory().unwrap();
        starred_setup(&db, &["A", "B"], &["x", "y"]);
        let (x, y) = (local(&db, "x"), local(&db, "y"));
        let (StarredGuidedId::Local(x_id), StarredGuidedId::Local(y_id)) = (&x, &y) else { unreachable!() };
        db.set_local_file_starred(*y_id, false).unwrap();
        db.move_starred_guided(&x, 1).unwrap();
        assert_eq!(starred_names(&db), ["A", "x", "B"]);
        db.set_local_file_starred(*y_id, true).unwrap();
        assert_eq!(starred_names(&db), ["A", "x", "B", "y"]);
        db.set_local_file_starred(*x_id, false).unwrap();
        db.set_local_file_starred(*x_id, true).unwrap();
        assert_eq!(starred_names(&db), ["A", "B", "y", "x"]);
    }

    #[test]
    fn a_starred_file_dropped_on_its_place_writes_nothing() {
        let db = Database::open_in_memory().unwrap();
        starred_setup(&db, &["A", "B"], &["x"]);
        let StarredGuidedId::Local(x_id) = local(&db, "x") else { unreachable!() };
        let x_key = || crate::db::find_local_file_from_db(&db, x_id).unwrap().unwrap().star_key;
        let (before, key_before) = (crate::db::test_helpers::sent(&db), x_key());
        db.move_starred_guided(&library("b"), 1).unwrap();
        db.move_starred_guided(&local(&db, "x"), 2).unwrap();
        assert_eq!(starred_names(&db), ["A", "B", "x"]);
        assert_eq!(crate::db::test_helpers::sent(&db), before);
        assert_eq!(x_key(), key_before);
    }

    #[test]
    fn starred_files_from_an_older_database_keep_their_order() {
        let db = crate::db::test_helpers::release_v26_11_0_database();
        assert_eq!(starred_names(&db), ["Earlier", "Later", "b", "c"]);
    }

    #[test]
    fn view_and_sort_are_remembered() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(list_sort_from_db(&db), ListSort::Name);
        assert!(!list_view_on_from_db(&db));
        set_list_sort(&db, ListSort::LeastPlayed).unwrap();
        set_list_view_on(&db, true).unwrap();
        assert_eq!(list_sort_from_db(&db), ListSort::LeastPlayed);
        assert!(list_view_on_from_db(&db));
        db.set_setting(LIST_SORT_KEY, "nonsense").unwrap();
        assert_eq!(list_sort_from_db(&db), ListSort::Name);
    }
}
