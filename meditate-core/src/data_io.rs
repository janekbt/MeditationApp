//! CSV import / export for session data.
//!
//! Native format (the one `export_csv` writes + `parse_csv` reads):
//! ```csv
//! start_time_unix,duration_secs,mode,label,note,uuid,start_local,label_uuid,guided_file_uuid,guided_file_name
//! 1712345678,600,timer,Morning,First sit of the day,<uuid>,2024-04-05T21:34:38,<uuid>,,
//! ```
//! - `start_time_unix`: UTC seconds since epoch, read when a file has
//!   no `start_local`.
//! - `duration_secs`: integer seconds.
//! - `mode`: "timer" (countdowns + open-ended runs) or "box_breath".
//! - `label`: plain text — empty means no label. Matched by name on
//!   import when no label with `label_uuid` is here.
//! - `note`: optional free text (csv-quoted as needed).
//! - `uuid`, `start_local`, `label_uuid`, `guided_file_uuid`,
//!   `guided_file_name`: the
//!   session as stored, so a restored backup is the same data sync
//!   brings, not a copy of it, in any time zone. Last, so older
//!   versions still find the first five where they read them.
//!
//! An import reads the whole file first (`parse_csv`,
//! `parse_insighttimer_csv`), so the shell can ask before importing
//! only part of a file, and then writes it in one go (`import_parsed`).

use crate::db::{Database, LabelUuid, Session, SessionMode};
use std::fs::File;
use std::path::Path;

/// Everything that can go wrong during import or export, collapsed into a
/// single error type so the shell can show one toast. Display is
/// English, for the log; each app translates by variant.
#[derive(Debug)]
pub enum DataIoError {
    /// The file can't be opened, read or written.
    Io(std::io::Error),
    Db(crate::db::DbError),
}

impl std::fmt::Display for DataIoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DataIoError::Io(e) => write!(f, "File error: {e}"),
            DataIoError::Db(e) => write!(f, "Database error: {e}"),
        }
    }
}

impl From<std::io::Error> for DataIoError {
    fn from(e: std::io::Error) -> Self {
        DataIoError::Io(e)
    }
}
impl From<csv::Error> for DataIoError {
    /// The reader takes any bytes and the writer writes fixed rows, so
    /// the CSV library only fails on reading or writing the file.
    fn from(e: csv::Error) -> Self {
        DataIoError::Io(e.into())
    }
}
impl From<crate::db::DbError> for DataIoError {
    fn from(e: crate::db::DbError) -> Self {
        DataIoError::Db(e)
    }
}

// ── Export ──────────────────────────────────────────────────────────────

/// OWASP-recommended CSV-injection guard. Excel / LibreOffice /
/// Sheets treat a cell whose first character is `=`, `+`, `-`, `@`,
/// or TAB as a formula — a malicious or unwary user-supplied label
/// like `=HYPERLINK("http://evil/", "click")` would execute on
/// open. Prefix any such cell with a literal single quote, which
/// the spreadsheet renders as plain text and strips on copy.
fn csv_inject_guard(s: &str) -> String {
    match s.chars().next() {
        Some('=') | Some('+') | Some('-') | Some('@') | Some('\t') => {
            let mut out = String::with_capacity(s.len() + 1);
            out.push('\'');
            out.push_str(s);
            out
        }
        _ => s.to_string(),
    }
}

/// Undo `csv_inject_guard` on import: drop the `'` it put before a
/// formula character.
/// ponytail: a note typed as `'=x` comes back as `=x`; guarding `'`
/// itself on export would fix it, at the cost of a changed format.
fn csv_unguard(s: &str) -> &str {
    match s.strip_prefix('\'') {
        Some(rest) if rest.starts_with(['=', '+', '-', '@', '\t']) => rest,
        _ => s,
    }
}

/// Write `path` through `<path><suffix>` and a rename, so a failed
/// write leaves the old file whole and no temporary file behind. The
/// new file keeps the old one's permissions where it can.
pub(crate) fn write_atomically<T, E: From<std::io::Error>>(
    path: &Path,
    suffix: &str,
    write: impl FnOnce(&mut File) -> Result<T, E>,
) -> Result<T, E> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(suffix);
    let tmp = std::path::PathBuf::from(tmp);
    // A killed write's leftover may carry a read-only mode copied below.
    let _ = std::fs::remove_file(&tmp);
    let result = File::create(&tmp).map_err(E::from).and_then(|mut file| {
        // A courtesy: some file systems refuse it.
        if let Ok(old) = std::fs::metadata(path) {
            let _ = file.set_permissions(old.permissions());
        }
        let value = write(&mut file)?;
        file.sync_all()?;
        std::fs::rename(&tmp, path)?;
        Ok(value)
    });
    if result.is_err() {
        // Best effort: the error being returned is the one that matters.
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// The kinds of CSV file the import reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CsvFormat {
    Backup,
    InsightTimer,
    MeditationAssistant,
}

impl CsvFormat {
    /// The kind Android's picker names ("meditate", "insight",
    /// "meditation-assistant"); anything else is a backup.
    pub fn parse(kind: &str) -> Self {
        match kind {
            "insight" => CsvFormat::InsightTimer,
            "meditation-assistant" => CsvFormat::MeditationAssistant,
            _ => CsvFormat::Backup,
        }
    }

    /// Read `path` in this format without writing anything; logged.
    pub fn read(self, path: &Path) -> Result<ParsedImport, DataIoError> {
        let (tag, result) = match self {
            CsvFormat::Backup => ("import.csv", parse_csv(path)),
            CsvFormat::InsightTimer => ("import.insighttimer", parse_insighttimer_csv(path)),
            CsvFormat::MeditationAssistant => ("import.meditation_assistant", parse_meditation_assistant_csv(path)),
        };
        match &result {
            Ok(p) => crate::log(tag, &format!("read rows={} unreadable={} path={}", p.rows.len(), p.unreadable.len(), path.display())),
            Err(e) => crate::log(tag, &format!("FAILED path={} err={e}", path.display())),
        }
        result
    }
}

/// The name both apps suggest for an export started at local time `now`.
pub fn export_file_name(now: chrono::NaiveDateTime) -> String {
    now.format("meditate-backup-%Y-%m-%d_%H%M%S.csv").to_string()
}

/// Write every session in the DB to `path` as CSV. Returns how many rows
/// were written.
pub fn export_csv(db: &Database, path: &Path) -> Result<usize, DataIoError> {
    let labels: std::collections::HashMap<i64, (String, String)> =
        crate::db::list_labels_from_db(db)?
            .into_iter()
            .map(|l| (l.id, (l.name, l.uuid.to_string())))
            .collect();

    write_atomically(path, ".tmp", |file| write_sessions_csv(db, &labels, file))
}

fn write_sessions_csv(
    db: &Database,
    labels: &std::collections::HashMap<i64, (String, String)>,
    file: &mut File,
) -> Result<usize, DataIoError> {
    let mut wtr = csv::Writer::from_writer(file);
    wtr.write_record([
        "start_time_unix", "duration_secs", "mode", "label", "note",
        "uuid", "start_local", "label_uuid", "guided_file_uuid", "guided_file_name",
    ])?;

    // Start-time ascending, as a backup is read in chronological order.
    let mut sessions: Vec<_> = crate::db::list_sessions_from_db(db)?
        .into_iter()
        .map(|(_, s)| (s.start_unix(), s))
        .collect();
    sessions.sort_by_key(|&(start_unix, _)| start_unix);
    let mut n = 0usize;
    for (start_unix, s) in &sessions {
        let (label, label_uuid) = s
            .label_id
            .and_then(|id| labels.get(&id).cloned())
            .unwrap_or_default();
        let note = s.notes.clone().unwrap_or_default();
        wtr.write_record([
            start_unix.to_string(),
            s.duration_secs.to_string(),
            s.mode.as_db_str().to_string(),
            csv_inject_guard(&label),
            csv_inject_guard(&note),
            s.uuid.to_string(),
            s.start_iso.clone(),
            label_uuid,
            s.guided_file_uuid.as_ref().map(ToString::to_string).unwrap_or_default(),
            csv_inject_guard(s.guided_file_name.as_deref().unwrap_or_default()),
        ])?;
        n += 1;
    }
    // `write_atomically` fsyncs after this, before the rename.
    wtr.flush()?;
    Ok(n)
}

// ── Import ──────────────────────────────────────────────────────────────

/// What could not be read in a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unreadable {
    StartTime,
    Duration,
}

/// A file read for import, before anything is written.
#[derive(Debug, Default)]
pub struct ParsedImport {
    /// Label names (case-insensitive, first spelling wins), with the
    /// label's id when the file is a backup.
    pub labels: Vec<(String, Option<LabelUuid>)>,
    /// Each readable line: its session and the index of its label.
    pub rows: Vec<(Session, Option<usize>)>,
    /// The lines that could not be read, by their line in the file.
    pub unreadable: Vec<(usize, Unreadable)>,
}

/// What to ask before importing a file with unreadable lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ImportQuestion {
    /// The first unreadable line, and what in it.
    pub line: usize,
    pub what: Unreadable,
    /// How many more lines can't be read.
    pub more: usize,
    /// Whether any line can be imported at all.
    pub can_import: bool,
}

/// One sentence of the import question, in the order asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImportSentence {
    /// The first unreadable line and what in it.
    Line { line: usize, what: Unreadable },
    /// How many more lines can't be read.
    More(usize),
    NothingImportable,
}

impl ImportQuestion {
    pub fn sentences(&self) -> Vec<ImportSentence> {
        let mut out = vec![ImportSentence::Line { line: self.line, what: self.what }];
        if self.more > 0 {
            out.push(ImportSentence::More(self.more));
        }
        if !self.can_import {
            out.push(ImportSentence::NothingImportable);
        }
        out
    }
}

impl ParsedImport {
    /// `None` when every line was read: import without asking.
    pub fn question(&self) -> Option<ImportQuestion> {
        let &(line, what) = self.unreadable.first()?;
        Some(ImportQuestion {
            line,
            what,
            more: self.unreadable.len() - 1,
            can_import: !self.rows.is_empty(),
        })
    }
}

/// A record's first line in `data` (a quoted note can span lines).
/// The reader stamps a record with where it stood before reading it,
/// before the blank lines it then skipped.
fn line_at(data: &[u8], position: Option<&csv::Position>) -> usize {
    let p = position.cloned().unwrap_or_else(csv::Position::new); // always set by the reader
    let rest = data.get(p.byte() as usize..).unwrap_or_default();
    let blank = rest.iter().take_while(|b| matches!(b, b'\r' | b'\n')).filter(|&&b| b == b'\n').count();
    p.line() as usize + blank
}

/// Column `n`, trimmed; empty when the line is short.
fn field(rec: &csv::StringRecord, n: usize) -> &str {
    rec.get(n).map_or("", str::trim)
}

/// A file's labels: by id where the file has one (two labels may share
/// a name), else by name ignoring case, the first spelling winning.
#[derive(Default)]
struct Labels {
    list: Vec<(String, Option<LabelUuid>)>,
    by_key: std::collections::HashMap<String, usize>,
}

impl Labels {
    /// The index of label `name`, added on first sight.
    fn index(&mut self, name: &str, uuid: Option<LabelUuid>) -> Option<usize> {
        if name.is_empty() {
            return None;
        }
        let next = self.list.len();
        let key = uuid.as_ref().map_or_else(|| name.to_lowercase(), |u| u.to_string());
        let at = *self.by_key.entry(key).or_insert(next);
        if at == next {
            self.list.push((name.to_string(), uuid));
        }
        Some(at)
    }
}

/// What one line gives: its session and label, nothing (a line that
/// is no session), or what in it can't be read.
type Row = Result<Option<(Session, Option<usize>)>, Unreadable>;

/// A stored start time (`YYYY-MM-DDTHH:MM:SS`), as the DB keeps it.
fn a_local_iso(s: &str) -> Option<String> {
    crate::time::parse_local_iso(s).map(|n| n.format(crate::time::ISO_LOCAL).to_string())
}

/// A field that is a valid id, as written.
fn an_id(s: &str) -> Option<String> {
    uuid::Uuid::parse_str(s).is_ok().then(|| s.to_string())
}

/// Read every line of `path` with `row`, without writing. A file
/// that can't be read fails.
fn read_rows(path: &Path, mut row: impl FnMut(&csv::StringRecord, &mut Labels) -> Row) -> Result<ParsedImport, DataIoError> {
    // ponytail: the whole file in memory (a backup of years is a few
    // MB); a huge file picked by mistake is read whole. Stream with a
    // look-ahead for blank lines if that ever matters.
    let data = std::fs::read(path)?;
    // Flexible: a short line is an unreadable line, not a failed file.
    let mut reader = csv::ReaderBuilder::new().flexible(true).from_reader(&data[..]);
    let mut labels = Labels::default();
    let mut out = ParsedImport::default();
    for record in reader.byte_records() {
        // A byte that isn't UTF-8 becomes U+FFFD: the session is kept.
        let rec = csv::StringRecord::from_byte_record_lossy(record?);
        match row(&rec, &mut labels) {
            Ok(Some(read)) => out.rows.push(read),
            Ok(None) => {}
            Err(what) => out.unreadable.push((line_at(&data, rec.position()), what)),
        }
    }
    out.labels = labels.list;
    Ok(out)
}

/// Read a file in the native format (a backup) without writing.
pub fn parse_csv(path: &Path) -> Result<ParsedImport, DataIoError> {
    read_rows(path, |rec, labels| {
        // A backup's stored start time is used as written; older files
        // only have the unix one.
        let start_iso = match field(rec, 6) {
            "" => field(rec, 0).parse().ok().and_then(crate::time::unix_to_local_iso_checked),
            local => a_local_iso(local),
        }
        .ok_or(Unreadable::StartTime)?;
        let duration_secs = field(rec, 1).parse::<u32>().map_err(|_| Unreadable::Duration)?;
        // A crash in a session's first minute left 0 s: no session.
        if duration_secs == 0 {
            return Ok(None);
        }
        let label_name = rec.get(3).map(|s| csv_unguard(s).trim()).unwrap_or_default();
        let label = labels.index(label_name, an_id(field(rec, 7)).map(LabelUuid::new));
        let session = Session {
            // Unknown / typo'd mode values default to Timer — that
            // preserves the row rather than discarding it on import.
            mode: SessionMode::from_db_str(field(rec, 2)).unwrap_or(SessionMode::Timer),
            uuid: crate::db::SessionUuid::new(an_id(field(rec, 5)).unwrap_or_default()),
            guided_file_uuid: an_id(field(rec, 8)).map(crate::db::GuidedFileUuid::new),
            guided_file_name: rec.get(9).map(csv_unguard).filter(|n| !n.is_empty()).map(str::to_string),
            ..Session::timer(start_iso, duration_secs, rec.get(4).map(csv_unguard).unwrap_or_default())
        };
        Ok(Some((session, label)))
    })
}

/// Write a read file in one go: all of it, or on an error nothing.
/// A line whose session is already in the log (by id, or by start and
/// duration) is skipped, so a backup imported twice, or restored next
/// to the synced log, never doubles it. Returns the sessions written.
pub fn import_parsed(db: &Database, parsed: &ParsedImport) -> Result<usize, DataIoError> {
    Ok(db.insert_imported(&parsed.labels, &parsed.rows)?)
}

// ── Insight Timer import ────────────────────────────────────────────────

/// An Insight Timer "Started At" cell → unix seconds, read as local
/// time on this device. Format detection is
/// `format::parse_insighttimer_datetime`; the local-time conversion is
/// `time::local_naive_to_unix`, so a row in a DST gap or overlap
/// still imports.
pub fn insighttimer_started_at(s: &str) -> Option<i64> {
    crate::format::parse_insighttimer_datetime(s).map(crate::time::local_naive_to_unix)
}

/// `insighttimer_started_at` with the time-zone lookup passed in.
#[cfg(test)]
fn insighttimer_started_at_with(
    s: &str,
    lookup: impl Fn(chrono::NaiveDateTime) -> chrono::LocalResult<chrono::DateTime<chrono::FixedOffset>>,
) -> Option<i64> {
    crate::format::parse_insighttimer_datetime(s)
        .map(|n| crate::time::naive_to_unix_with(n, lookup))
}

/// Read an Insight Timer CSV export without writing. Columns:
///   col 0: "Started At", a local time (`insighttimer_started_at`).
///   col 1: "Duration", an HMS string for `parse_hms_duration`.
///   col 3: "Activity", the session's label; empty means none.
/// Insight Timer doesn't record countdown-vs-stopwatch: everything is
/// a Timer session (the closer match: they picked a time).
pub fn parse_insighttimer_csv(path: &Path) -> Result<ParsedImport, DataIoError> {
    parse_insighttimer_csv_with(path, insighttimer_started_at)
}

/// `parse_insighttimer_csv` with the "Started At" reader passed in.
fn parse_insighttimer_csv_with(path: &Path, parse_dt: impl Fn(&str) -> Option<i64>) -> Result<ParsedImport, DataIoError> {
    read_rows(path, |rec, labels| {
        let start_iso = parse_dt(field(rec, 0))
            .and_then(crate::time::unix_to_local_iso_checked)
            .ok_or(Unreadable::StartTime)?;
        let duration_secs = crate::format::parse_hms_duration(field(rec, 1))
            .and_then(|d| u32::try_from(d.as_secs()).ok())
            .ok_or(Unreadable::Duration)?;
        if duration_secs == 0 {
            return Ok(None);
        }
        Ok(Some((Session::timer(start_iso, duration_secs, ""), labels.index(field(rec, 3), None))))
    })
}

// ── Meditation Assistant import ─────────────────────────────────────────

/// Read a Meditation Assistant export without writing. Columns, read
/// by position as Meditation Assistant's own import does:
///   col 1: "Length", `HH:MM`; under a minute is written `00:00` and
///          imports as one minute, so no session is lost.
///   col 2: "Started", `yyyy-MM-dd HH:mm` in UTC (exports since its
///          1.5.6, 2019).
///   col 4: "Message", the note, as written.
/// No labels, no modes: every session is a Timer session.
pub fn parse_meditation_assistant_csv(path: &Path) -> Result<ParsedImport, DataIoError> {
    read_rows(path, |rec, _| {
        let start_iso = chrono::NaiveDateTime::parse_from_str(field(rec, 2), "%Y-%m-%d %H:%M")
            .ok()
            .and_then(|n| crate::time::unix_to_local_iso_checked(n.and_utc().timestamp()))
            .ok_or(Unreadable::StartTime)?;
        let duration_secs = meditation_assistant_secs(field(rec, 1)).ok_or(Unreadable::Duration)?;
        Ok(Some((Session::timer(start_iso, duration_secs.max(60), rec.get(4).unwrap_or_default()), None)))
    })
}

/// `HH:MM` → seconds; anything else (other digits, minutes past 59) is
/// unreadable rather than guessed.
fn meditation_assistant_secs(s: &str) -> Option<u32> {
    let (h, m) = s.split_once(':')?;
    let digits = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    if !digits(h) || !digits(m) {
        return None;
    }
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
    (m < 60).then_some(h.checked_mul(60)?.checked_add(m)?.checked_mul(60)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::time::unix_to_local_iso;
    use std::io::Write;

    #[test]
    fn the_export_file_is_named_after_its_moment() {
        let now = chrono::NaiveDate::from_ymd_opt(2026, 12, 7).unwrap().and_hms_opt(14, 20, 30).unwrap();
        assert_eq!(export_file_name(now), "meditate-backup-2026-12-07_142030.csv");
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_leftover_does_not_block_the_next_write() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.csv");
        let leftover = dir.path().join("backup.csv.tmp");
        std::fs::write(&leftover, "half").unwrap();
        std::fs::set_permissions(&leftover, std::fs::Permissions::from_mode(0o444)).unwrap();
        if std::fs::OpenOptions::new().write(true).open(&leftover).is_ok() {
            return; // root writes it anyway
        }
        let r: Result<(), DataIoError> = write_atomically(&path, ".tmp", |f| Ok(f.write_all(b"new")?));
        r.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"new");
        assert!(!leftover.exists());
    }

    fn write_csv(contents: &str) -> tempfile::NamedTempFile {
        write_bytes(contents.as_bytes())
    }

    #[test]
    fn an_insighttimer_row_in_the_skipped_dst_hour_still_imports() {
        // 02:30 on the spring-forward night never happened on the
        // clock; the row must import (shifted to 03:30), not abort
        // the whole file.
        let csv = "Started At,Duration,Type,Activity\n\
                   03/28/2026 22:00:00,00:10:00,T,Meditation\n\
                   03/29/2026 02:30:00,00:20:00,T,Meditation\n\
                   03/29/2026 08:00:00,00:15:00,T,Meditation\n";
        let f = write_csv(csv);
        let p = parse_insighttimer_csv_with(f.path(), |s| {
            insighttimer_started_at_with(s, crate::time::test_zone::berlin)
        })
        .unwrap();
        assert_eq!(p.rows.len(), 3);
        let shifted = chrono::NaiveDate::from_ymd_opt(2026, 3, 29)
            .unwrap()
            .and_hms_opt(3, 30, 0)
            .unwrap()
            .and_utc()
            .timestamp()
            - 7200;
        assert_eq!(p.rows[1].0.start_iso, unix_to_local_iso(shifted));
    }

    #[test]
    fn an_insighttimer_row_in_the_doubled_dst_hour_takes_the_first_one() {
        let csv = "Started At,Duration,Type,Activity\n\
                   10/25/2026 02:30:00,00:10:00,T,Meditation\n";
        let f = write_csv(csv);
        let p = parse_insighttimer_csv_with(f.path(), |s| {
            insighttimer_started_at_with(s, crate::time::test_zone::berlin)
        })
        .unwrap();
        let first = chrono::NaiveDate::from_ymd_opt(2026, 10, 25)
            .unwrap()
            .and_hms_opt(2, 30, 0)
            .unwrap()
            .and_utc()
            .timestamp()
            - 7200;
        assert_eq!(p.rows[0].0.start_iso, unix_to_local_iso(first));
    }

    #[test]
    fn insighttimer_started_at_reads_local_time_consistently() {
        // Exact value depends on the host zone; an ordinary time must
        // parse, repeat identically, and an hour later be 3600 s later.
        let a = insighttimer_started_at("04/21/2026 08:30:00").unwrap();
        assert_eq!(insighttimer_started_at("04/21/2026 08:30:00"), Some(a));
        assert_eq!(insighttimer_started_at("04/21/2026 09:30:00"), Some(a + 3600));
    }

    #[test]
    fn insighttimer_started_at_rejects_garbage() {
        for bad in ["", "04/21/2026", "2026-04-21 08:30:00", "xx/yy/zzzz 08:30:00", "04/21/2026 08:30", "13/21/2026 08:30:00"] {
            assert_eq!(insighttimer_started_at(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn an_unparseable_insighttimer_time_is_still_rejected() {
        assert_eq!(insighttimer_started_at("not a date"), None);
        assert_eq!(insighttimer_started_at_with("not a date", crate::time::test_zone::berlin), None);
    }

    /// A stub "Started At" reader: a distinct, valid time per text.
    fn stub_time(s: &str) -> Option<i64> {
        (!s.is_empty()).then(|| 1_700_000_000 + s.len() as i64 * 60)
    }

    #[test]
    fn parse_insighttimer_csv_dedupes_labels_case_insensitively() {
        // Two rows whose Activity differs only in case must land
        // under the same label name (the first spelling).
        let csv = "Started At,Duration,Type,Activity\n\
                   2024-04-17T08:00:00,00:10:00,T,Meditation\n\
                   2024-04-18T08:00:00,00:15:00,T,meditation\n";
        let f = write_csv(csv);
        let p = parse_insighttimer_csv_with(f.path(), stub_time).unwrap();
        assert_eq!(p.labels, vec![("Meditation".to_string(), None)]);
        assert_eq!(p.rows.len(), 2);
        assert_eq!(p.rows[0].1, Some(0));
        assert_eq!(p.rows[1].1, Some(0));
    }

    #[test]
    fn parse_insighttimer_csv_empty_activity_yields_no_label() {
        let csv = "Started At,Duration,Type,Activity\n\
                   2024-04-17T08:00:00,00:10:00,T,\n";
        let f = write_csv(csv);
        let p = parse_insighttimer_csv_with(f.path(), stub_time).unwrap();
        assert!(p.labels.is_empty());
        assert_eq!(p.rows[0].1, None);
    }

    #[test]
    fn zero_second_rows_are_skipped_not_fatal() {
        // A 0 s session (a crash in its first minute) failed the whole
        // import, and older backups contain them.
        let it = "Started At,Duration,Type,Activity\n\
                  2024-04-17T08:00:00,00:00:00,T,Meditation\n\
                  2024-04-18T08:00:00,00:10:00,T,Meditation\n";
        let p = parse_insighttimer_csv_with(write_csv(it).path(), stub_time).unwrap();
        assert_eq!((p.rows.len(), p.question()), (1, None));
        let ours = "start_time_unix,duration_secs,mode,label,note\n\
                    1700000000,0,timer,,\n\
                    1700003600,600,timer,,\n";
        let p = parse_csv(write_csv(ours).path()).unwrap();
        assert_eq!((p.rows.len(), p.question()), (1, None));
    }

    #[test]
    fn an_unreadable_insighttimer_time_is_listed_not_fatal() {
        let csv = "Started At,Duration,Type,Activity\n\
                   garbage,00:10:00,T,Meditation\n\
                   2024-04-18T08:00:00,00:10:00,T,Meditation\n";
        let p = parse_insighttimer_csv_with(write_csv(csv).path(), |s| (s != "garbage").then_some(1_700_000_000)).unwrap();
        assert_eq!(p.rows.len(), 1);
        assert_eq!(p.unreadable, [(2, Unreadable::StartTime)]);
    }

    fn fresh_db() -> Database {
        Database::open_in_memory().unwrap()
    }

    fn row(start_unix: i64, duration_secs: u32, mode: SessionMode, note: Option<&str>, label: Option<usize>) -> (Session, Option<usize>) {
        let session = Session {
            start_iso: unix_to_local_iso(start_unix),
            duration_secs,
            label_id: None,
            notes: note.map(str::to_string),
            mode,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        };
        (session, label)
    }

    fn parsed(labels: &[&str], rows: Vec<(Session, Option<usize>)>) -> ParsedImport {
        ParsedImport {
            labels: labels.iter().map(|n| ((*n).to_string(), None)).collect(),
            rows,
            unreadable: Vec::new(),
        }
    }

    /// Import a file that has no unreadable lines.
    fn import_file(db: &Database, path: &Path) -> usize {
        let p = parse_csv(path).unwrap();
        assert_eq!(p.question(), None);
        import_parsed(db, &p).unwrap()
    }

    #[test]
    fn a_backup_with_two_same_named_labels_restores_both() {
        let (a, b) = (fresh_db(), fresh_db());
        for (db, start) in [(&a, 1_712_000_000), (&b, 1_712_100_000)] {
            let label = db.insert_label("Walking").unwrap();
            db.insert_session(&Session::from_unix(start, 600, Some(label.id), None, SessionMode::Timer, None, None)).unwrap();
        }
        crate::db::test_helpers::exchange(&a, &b);
        let tmp = tempfile::NamedTempFile::new().unwrap();
        export_csv(&a, tmp.path()).unwrap();
        let fresh = fresh_db();
        assert_eq!(import_file(&fresh, tmp.path()), 2);
        assert_eq!(crate::db::list_labels_from_db(&fresh).unwrap().len(), 2);
        assert_eq!(crate::db::test_helpers::session_labels(&fresh), crate::db::test_helpers::session_labels(&a));
    }

    #[test]
    fn a_restored_backup_keeps_guided_file_names() {
        let db = fresh_db();
        db.insert_session(&Session::from_unix(
            1_712_000_000, 600, None, None, SessionMode::Guided, None, Some("Body Scan, part 2".into()),
        ))
        .unwrap();
        let tmp = tempfile::NamedTempFile::new().unwrap();
        export_csv(&db, tmp.path()).unwrap();
        let fresh = fresh_db();
        assert_eq!(import_file(&fresh, tmp.path()), 1);
        let after = crate::db::list_sessions_from_db(&fresh).unwrap();
        assert_eq!(after[0].1.guided_file_name.as_deref(), Some("Body Scan, part 2"));
    }

    #[test]
    fn a_restored_backup_keeps_ids_start_times_labels_and_guided_files() {
        // Rows got new ids on import, so a backup restored next to the
        // synced log doubled it (1,500 became 3,000), every label came
        // back as a "(conflict)" copy, and restored rows could wipe
        // the guided file shown under a session.
        let db = fresh_db();
        let morning = db.insert_label("Morning").unwrap().id;
        let originals = [
            Session {
                start_iso: unix_to_local_iso(1_712_000_000),
                duration_secs: 600,
                mode: SessionMode::Timer,
                label_id: Some(morning),
                // Commas and a quote to exercise CSV escaping on the note column.
                notes: Some("first sit, \"nice\" focus".to_string()),
                uuid: crate::db::SessionUuid::new(""),
                guided_file_uuid: Some("6f1c6a54-3d8e-4c2a-9b1e-2f7d8a9c0b1d".into()),
                guided_file_name: None,
            },
            Session {
                start_iso: unix_to_local_iso(1_712_086_400),
                duration_secs: 1200,
                mode: SessionMode::BoxBreath,
                label_id: None,
                notes: None,
                uuid: crate::db::SessionUuid::new(""),
                guided_file_uuid: None,
                guided_file_name: None,
            },
        ];
        for s in &originals {
            db.insert_session(s).unwrap();
        }
        let tmp = tempfile::NamedTempFile::new().unwrap();
        assert_eq!(export_csv(&db, tmp.path()).unwrap(), originals.len());

        let fresh = fresh_db();
        assert_eq!(import_file(&fresh, tmp.path()), originals.len());
        let label_uuid = |db: &Database, id: Option<i64>| {
            id.map(|id| crate::db::list_labels_from_db(db).unwrap().into_iter().find(|l| l.id == id).unwrap().uuid)
        };
        let before = crate::db::list_sessions_from_db(&db).unwrap();
        let after = crate::db::list_sessions_from_db(&fresh).unwrap();
        assert_eq!(after.len(), before.len());
        for ((_, want), (_, got)) in before.iter().zip(&after) {
            assert_eq!(got.uuid, want.uuid);
            assert_eq!(got.start_iso, want.start_iso);
            assert_eq!(got.duration_secs, want.duration_secs);
            assert_eq!(got.mode, want.mode);
            assert_eq!(got.notes, want.notes);
            assert_eq!(got.guided_file_uuid, want.guided_file_uuid);
            assert_eq!(label_uuid(&fresh, got.label_id), label_uuid(&db, want.label_id));
        }
    }

    #[test]
    fn older_versions_still_find_their_five_columns_first() {
        let db = fresh_db();
        let tmp = tempfile::NamedTempFile::new().unwrap();
        export_csv(&db, tmp.path()).unwrap();
        let header = std::fs::read_to_string(tmp.path()).unwrap();
        assert!(header.starts_with("start_time_unix,duration_secs,mode,label,note,"), "{header}");
    }

    #[test]
    fn an_old_five_column_backup_still_imports() {
        let csv = "start_time_unix,duration_secs,mode,label,note\n\
                   1700000000,600,timer,Morning,calm\n";
        let db = fresh_db();
        assert_eq!(import_file(&db, write_csv(csv).path()), 1);
        let (_, s) = crate::db::list_sessions_from_db(&db).unwrap().remove(0);
        assert_eq!(s.start_iso, unix_to_local_iso(1_700_000_000));
        assert!(!s.uuid.is_empty(), "a new id");
    }

    #[test]
    fn the_stored_start_time_is_used_as_written() {
        // The unix column moved every start by the time-zone change
        // between export and import (07:00 in Berlin became 01:00).
        let csv = "start_time_unix,duration_secs,mode,label,note,uuid,start_local,label_uuid,guided_file_uuid\n\
                   1,600,timer,,,,2026-03-01T07:00:00,,\n";
        let db = fresh_db();
        assert_eq!(import_file(&db, write_csv(csv).path()), 1);
        assert_eq!(crate::db::list_sessions_from_db(&db).unwrap()[0].1.start_iso, "2026-03-01T07:00:00");
    }

    #[test]
    fn a_session_already_here_is_skipped_by_its_id() {
        // Even when it was edited since the backup: same session.
        let db = fresh_db();
        db.insert_session(&row(1_700_000_000, 600, SessionMode::Timer, None, None).0).unwrap();
        let tmp = tempfile::NamedTempFile::new().unwrap();
        export_csv(&db, tmp.path()).unwrap();
        let (id, mut s) = crate::db::list_sessions_from_db(&db).unwrap().remove(0);
        s.duration_secs = 900;
        db.update_session(id, &s).unwrap();
        assert_eq!(import_file(&db, tmp.path()), 0);
        assert_eq!(crate::db::count_sessions_from_db(&db).unwrap(), 1);
    }

    #[test]
    fn an_id_repeated_in_one_file_imports_once() {
        let id = "0c6b2f7e-7f4a-4d3e-9a51-3e2b1c0d9f8a";
        let csv = format!(
            "start_time_unix,duration_secs,mode,label,note,uuid,start_local,label_uuid,guided_file_uuid\n\
             1700000000,600,timer,,,{id},,,\n\
             1700003600,900,timer,,,{id},,,\n"
        );
        let db = fresh_db();
        assert_eq!(import_file(&db, write_csv(&csv).path()), 1);
    }

    #[test]
    fn a_millisecond_start_time_is_unreadable_not_1970() {
        // It became 1970-01-01, and the duplicate check then kept one
        // row per duration while reporting success.
        let csv = "start_time_unix,duration_secs,mode,label,note\n\
                   1700000000000,600,timer,,\n\
                   1700003600000,600,timer,,\n";
        let p = parse_csv(write_csv(csv).path()).unwrap();
        assert_eq!(p.unreadable, [(2, Unreadable::StartTime), (3, Unreadable::StartTime)]);
        assert!(p.rows.is_empty());
    }

    #[test]
    fn an_unreadable_line_is_named_by_its_line_in_the_file() {
        // The record index ignored the newline inside a quoted note.
        let csv = "start_time_unix,duration_secs,mode,label,note\n\
                   1700000000,600,timer,,\"two\nlines\"\n\
                   1700003600,abc,timer,,\n";
        let p = parse_csv(write_csv(csv).path()).unwrap();
        assert_eq!(p.unreadable, [(4, Unreadable::Duration)]);
    }

    #[test]
    fn readable_lines_wait_while_the_question_says_what_was_not() {
        let csv = "start_time_unix,duration_secs,mode,label,note\n\
                   1700000000,600,timer,,\n\
                   x,600,timer,,\n\
                   1700007200,,timer,,\n\
                   1700010800,600,timer,,\n";
        let p = parse_csv(write_csv(csv).path()).unwrap();
        assert_eq!(p.rows.len(), 2);
        assert_eq!(
            p.question(),
            Some(ImportQuestion { line: 3, what: Unreadable::StartTime, more: 1, can_import: true })
        );
        let none = "start_time_unix,duration_secs,mode,label,note\nx,600,timer,,\n";
        let p = parse_csv(write_csv(none).path()).unwrap();
        assert_eq!(p.question().map(|q| q.can_import), Some(false));
    }

    #[test]
    fn the_import_question_lists_its_sentences_in_order() {
        use ImportSentence::*;
        let q = |more, can_import| ImportQuestion { line: 3, what: Unreadable::StartTime, more, can_import }.sentences();
        assert_eq!(q(2, false), vec![Line { line: 3, what: Unreadable::StartTime }, More(2), NothingImportable]);
        assert_eq!(q(0, true), vec![Line { line: 3, what: Unreadable::StartTime }]);
    }

    #[test]
    fn a_reimport_creates_no_label_for_rows_it_skips() {
        // Labels were made for every name in the file before the
        // duplicate check: a deleted "Work" came back empty.
        let db = fresh_db();
        import_parsed(&db, &parsed(&["Work"], vec![row(1_700_000_000, 600, SessionMode::Timer, None, Some(0))])).unwrap();
        let tmp = tempfile::NamedTempFile::new().unwrap();
        export_csv(&db, tmp.path()).unwrap();
        let work = crate::db::list_labels_from_db(&db).unwrap()[0].id;
        db.delete_label(work).unwrap();
        assert_eq!(import_file(&db, tmp.path()), 0);
        assert!(crate::db::list_labels_from_db(&db).unwrap().iter().all(|l| l.name != "Work"));
    }

    #[test]
    fn csv_inject_guard_prefixes_formula_starters() {
        // The five characters Excel / LibreOffice / Sheets treat as
        // formula starters when at the head of a cell.
        assert_eq!(csv_inject_guard("=HYPERLINK(\"a\",\"b\")"), "'=HYPERLINK(\"a\",\"b\")");
        assert_eq!(csv_inject_guard("+1+1"), "'+1+1");
        assert_eq!(csv_inject_guard("-2+2"), "'-2+2");
        assert_eq!(csv_inject_guard("@SUM(A1:A9)"), "'@SUM(A1:A9)");
        assert_eq!(csv_inject_guard("\tmischief"), "'\tmischief");
    }

    #[test]
    fn csv_inject_guard_leaves_normal_cells_alone() {
        // Plain text, leading digit, leading-space — all benign as
        // first chars; no prefix added.
        assert_eq!(csv_inject_guard("Morning sit"), "Morning sit");
        assert_eq!(csv_inject_guard("4 minutes in"), "4 minutes in");
        assert_eq!(csv_inject_guard(" leading space"), " leading space");
        assert_eq!(csv_inject_guard(""), "");
    }

    // ── Import dedupe ────────────────────────────────────────────

    #[test]
    fn reimporting_the_same_rows_inserts_nothing() {
        // The backup-restore foot-gun: importing rows that already
        // exist (same start + duration) must not duplicate them.
        let db = Database::open_in_memory().unwrap();
        let p = parsed(&[], vec![
            row(1_700_000_000, 600, SessionMode::Timer, None, None),
            row(1_700_010_000, 900, SessionMode::Timer, None, None),
        ]);
        assert_eq!(import_parsed(&db, &p).unwrap(), 2);
        assert_eq!(import_parsed(&db, &p).unwrap(), 0,
            "exact (start, duration) matches must be skipped");
        assert_eq!(crate::db::count_sessions_from_db(&db).unwrap(), 2);
    }

    #[test]
    fn duplicate_rows_within_one_batch_insert_once() {
        let db = Database::open_in_memory().unwrap();
        let p = parsed(&[], vec![
            row(1_700_000_000, 600, SessionMode::Timer, None, None),
            row(1_700_000_000, 600, SessionMode::Timer, None, None),
        ]);
        assert_eq!(import_parsed(&db, &p).unwrap(), 1);
    }

    #[test]
    fn same_start_different_duration_is_not_a_duplicate() {
        let db = Database::open_in_memory().unwrap();
        let p = parsed(&[], vec![
            row(1_700_000_000, 600, SessionMode::Timer, None, None),
            row(1_700_000_000, 601, SessionMode::Timer, None, None),
        ]);
        assert_eq!(import_parsed(&db, &p).unwrap(), 2);
    }

    #[test]
    fn guarded_cells_and_note_whitespace_survive_a_round_trip() {
        // The export's formula guard `'` came back as part of the
        // text, and import trimmed notes (#7).
        let db = fresh_db();
        let notes = ["- calm", "=x", "+y", "@z", "\tt", "  indented ", "plain"];
        let rows = notes
            .iter()
            .enumerate()
            .map(|(i, n)| row(1_700_000_000 + i as i64 * 3600, 600, SessionMode::Timer, Some(n), Some(0)))
            .collect();
        import_parsed(&db, &parsed(&["-Work"], rows)).unwrap();
        let f = tempfile::NamedTempFile::new().unwrap();
        export_csv(&db, f.path()).unwrap();

        let fresh = fresh_db();
        assert_eq!(import_file(&fresh, f.path()), notes.len());
        let mut got: Vec<String> = crate::db::list_sessions_from_db(&fresh)
            .unwrap()
            .into_iter()
            .map(|(_, s)| s.notes.unwrap_or_default())
            .collect();
        got.sort();
        let mut want: Vec<String> = notes.iter().map(|n| (*n).to_string()).collect();
        want.sort();
        assert_eq!(got, want);
        let labels = crate::db::list_labels_from_db(&fresh).unwrap();
        assert_eq!(labels.len(), 1, "one label, not a guarded copy");
        assert_eq!(labels[0].name, "-Work");
    }

    #[test]
    fn export_is_in_start_time_order() {
        // Rows came out by id, reversed (#36).
        let db = fresh_db();
        let rows = [1_700_020_000_i64, 1_700_000_000, 1_700_010_000]
            .iter()
            .map(|t| row(*t, 600, SessionMode::Timer, None, None))
            .collect();
        import_parsed(&db, &parsed(&[], rows)).unwrap();
        let f = tempfile::NamedTempFile::new().unwrap();
        export_csv(&db, f.path()).unwrap();
        let starts: Vec<i64> = csv::Reader::from_path(f.path())
            .unwrap()
            .records()
            .map(|r| r.unwrap()[0].parse().unwrap())
            .collect();
        assert_eq!(starts, [1_700_000_000, 1_700_010_000, 1_700_020_000]);
    }

    #[test]
    fn export_then_reimport_into_same_db_inserts_nothing() {
        // End-to-end user story: export your own log, re-import the
        // file into the same DB — the log must not double.
        let db = Database::open_in_memory().unwrap();
        let p = parsed(&["Sitting"], vec![
            row(1_700_000_000, 600, SessionMode::Timer, Some("note"), Some(0)),
            row(1_700_010_000, 1200, SessionMode::BoxBreath, None, None),
        ]);
        import_parsed(&db, &p).unwrap();
        let f = tempfile::NamedTempFile::new().unwrap();
        export_csv(&db, f.path()).unwrap();
        assert_eq!(import_file(&db, f.path()), 0,
            "re-import of an unmodified export must be a no-op");
        assert_eq!(crate::db::count_sessions_from_db(&db).unwrap(), 2);
    }

    #[test]
    fn a_failed_export_keeps_the_old_backup() {
        // #170: a write that fails halfway must not have emptied the
        // backup it was replacing, nor leave its temporary file.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.csv");
        std::fs::write(&path, "old").unwrap();
        let r: Result<(), DataIoError> = write_atomically(&path, ".tmp", |f| {
            f.write_all(b"half")?;
            Err(std::io::Error::other("disk full").into())
        });
        assert!(r.is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "no temporary file left");

        // And the export itself never opens the backup for writing:
        // with its temporary file blocked it fails, the old one whole.
        let db = fresh_db();
        import_parsed(&db, &parsed(&[], vec![row(1_700_000_000, 600, SessionMode::Timer, None, None)])).unwrap();
        std::fs::create_dir(dir.path().join("backup.csv.tmp")).unwrap();
        assert!(export_csv(&db, &path).is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "old");
    }

    #[test]
    fn an_export_replaces_the_backup_and_leaves_no_temp_file() {
        let db = fresh_db();
        import_parsed(&db, &parsed(&[], vec![row(1_700_000_000, 600, SessionMode::Timer, None, None)])).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("backup.csv");
        std::fs::write(&path, "old").unwrap();
        assert_eq!(export_csv(&db, &path).unwrap(), 1);
        assert!(std::fs::read_to_string(&path).unwrap().starts_with("start_time_unix,"));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "no temporary file left");
    }

    /// The export attached to issue #16, as Meditation Assistant writes it.
    const MEDITATION_ASSISTANT_EXPORT: &str = "\"ID\",\"Length\",\"Started\",\"Completed\",\"Message\"\n\
        \"3\",\"00:04\",\"2026-10-30 21:11\",\"2026-10-30 21:15\",\"\"\n\
        \"2\",\"00:07\",\"2026-10-30 20:09\",\"2026-10-30 20:16\",\"\"\n\
        \"1\",\"00:05\",\"2026-10-30 18:36\",\"2026-10-30 18:41\",\"That's a column for notes\"\n";

    #[test]
    fn a_meditation_assistant_export_reads_its_sessions() {
        let f = write_csv(MEDITATION_ASSISTANT_EXPORT);
        let p = parse_meditation_assistant_csv(f.path()).unwrap();
        assert!(p.unreadable.is_empty());
        assert!(p.labels.is_empty());
        let got: Vec<_> = p
            .rows
            .iter()
            .map(|(s, label)| (s.start_iso.clone(), s.duration_secs, s.notes.clone(), s.mode, *label))
            .collect();
        // Started is UTC: 2026-10-30 21:11, 20:09 and 18:36 UTC.
        assert_eq!(
            got,
            vec![
                (unix_to_local_iso(1793394660), 240, None, SessionMode::Timer, None),
                (unix_to_local_iso(1793390940), 420, None, SessionMode::Timer, None),
                (unix_to_local_iso(1793385360), 300, Some("That's a column for notes".to_string()), SessionMode::Timer, None),
            ]
        );
    }

    #[test]
    fn a_meditation_assistant_line_that_cant_be_read_is_reported() {
        let f = write_csv(
            "\"ID\",\"Length\",\"Started\",\"Completed\",\"Message\"\n\
             \"3\",\"abc\",\"2026-10-30 21:11\",\"2026-10-30 21:15\",\"\"\n\
             \"2\",\"00:07\",\"yesterday\",\"2026-10-30 20:16\",\"\"\n\
             \"1\",\"01:05\",\"2026-10-30 18:36\",\"2026-10-30 19:41\",\"\"\n",
        );
        let p = parse_meditation_assistant_csv(f.path()).unwrap();
        assert_eq!(p.unreadable, vec![(2, Unreadable::Duration), (3, Unreadable::StartTime)]);
        for bad in ["00:60", "0:", ":05", "٠١:٠٥", "99999999:00", "01:05:00"] {
            assert_eq!(meditation_assistant_secs(bad), None, "{bad:?}");
        }
        assert_eq!(p.rows.len(), 1);
        assert_eq!(p.rows[0].0.duration_secs, 3900);
    }

    #[test]
    fn a_meditation_assistant_session_under_a_minute_imports_as_one() {
        let f = write_csv(
            "\"ID\",\"Length\",\"Started\",\"Completed\",\"Message\"\n\
             \"1\",\"00:00\",\"2026-10-30 18:36\",\"2026-10-30 18:36\",\"\"\n",
        );
        let p = parse_meditation_assistant_csv(f.path()).unwrap();
        assert_eq!(p.rows.len(), 1);
        assert_eq!(p.rows[0].0.duration_secs, 60);
    }

    #[test]
    fn a_meditation_assistant_export_imported_twice_adds_nothing() {
        let db = Database::open_in_memory().unwrap();
        let f = write_csv(MEDITATION_ASSISTANT_EXPORT);
        let p = parse_meditation_assistant_csv(f.path()).unwrap();
        assert_eq!(import_parsed(&db, &p).unwrap(), 3);
        assert_eq!(import_parsed(&db, &p).unwrap(), 0);
        assert_eq!(crate::db::list_sessions_from_db(&db).unwrap().len(), 3);
    }

    /// The file `bytes` as written, invalid UTF-8 included.
    fn write_bytes(bytes: &[u8]) -> tempfile::NamedTempFile {
        let mut f = tempfile::NamedTempFile::new().unwrap();
        f.write_all(bytes).unwrap();
        f.flush().unwrap();
        f
    }

    #[test]
    fn a_character_that_cant_be_decoded_keeps_its_session() {
        // #305: one line the reader can't decode stopped the whole file.
        // The bad byte becomes U+FFFD; the session is kept.
        let backup = write_bytes(
            b"start_time_unix,duration_secs,mode,label,note\n\
              1712345678,600,timer,,\n\
              1712345999,300,timer,,caf\xff\n\
              1712349999,900,timer,,\n",
        );
        let insight = write_bytes(
            b"Started At,Duration,Preset,Activity\n\
              04/21/2026 08:30:00,0:10:00,,\n\
              04/21/2026 09:30:00,0:05:00,,Gehmeditation \xff\n\
              04/21/2026 10:30:00,0:15:00,,\n",
        );
        let assistant = write_bytes(
            b"\"ID\",\"Length\",\"Started\",\"Completed\",\"Message\"\n\
              \"3\",\"00:04\",\"2026-10-30 21:11\",\"2026-10-30 21:15\",\"\"\n\
              \"2\",\"00:07\",\"2026-10-30 20:09\",\"2026-10-30 20:16\",\"\xff\"\n\
              \"1\",\"00:05\",\"2026-10-30 18:36\",\"2026-10-30 18:41\",\"\"\n",
        );
        let backup = parse_csv(backup.path()).unwrap();
        let insight = parse_insighttimer_csv_with(insight.path(), stub_time).unwrap();
        let assistant = parse_meditation_assistant_csv(assistant.path()).unwrap();
        for p in [&backup, &insight, &assistant] {
            assert_eq!(p.rows.len(), 3);
            assert!(p.unreadable.is_empty());
        }
        assert_eq!(backup.rows[1].0.notes.as_deref(), Some("caf\u{FFFD}"));
        assert_eq!(insight.labels, vec![("Gehmeditation \u{FFFD}".to_string(), None)]);
        assert_eq!(assistant.rows[1].0.notes.as_deref(), Some("\u{FFFD}"));
    }

    #[test]
    fn an_unreadable_line_keeps_its_number_after_blank_lines_and_long_notes() {
        // The reader stamps a line with where it stood before reading
        // it, before the blank lines it skips; a note over two lines
        // makes the line number differ from the record count.
        let f = write_bytes(
            b"start_time_unix,duration_secs,mode,label,note\n\
              1712345678,abc,timer,,\n\
              1712345999,300,timer,,\"one\ntwo\"\n\
              \n\
              1712349999,abc,timer,,\n\
              \r\n\
              \n\
              x,900,timer,,\n",
        );
        let p = parse_csv(f.path()).unwrap();
        assert_eq!(p.rows.len(), 1);
        assert_eq!(p.unreadable, vec![(2, Unreadable::Duration), (6, Unreadable::Duration), (9, Unreadable::StartTime)]);
    }

    #[test]
    fn a_file_that_cant_be_read_fails_the_import() {
        // A folder opens but can't be read: the import fails once and
        // returns, never an unreadable line read again forever.
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(parse_csv(dir.path()), Err(DataIoError::Io(_))));
        assert!(matches!(parse_insighttimer_csv_with(dir.path(), stub_time), Err(DataIoError::Io(_))));
        assert!(matches!(parse_meditation_assistant_csv(dir.path()), Err(DataIoError::Io(_))));
    }

    #[test]
    fn a_csv_library_failure_is_a_file_error() {
        let e = DataIoError::from(csv::Error::from(std::io::Error::other("disk full")));
        assert!(matches!(e, DataIoError::Io(_)), "{e:?}");
    }

    #[test]
    fn a_database_decode_error_is_a_database_error() {
        // #310: it said "CSV error".
        let e = DataIoError::from(crate::db::DbError::Decode("bad payload".into()));
        assert!(matches!(e, DataIoError::Db(_)), "{e:?}");
    }
}
