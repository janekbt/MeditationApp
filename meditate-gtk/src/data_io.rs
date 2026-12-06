//! GTK-shell wrappers around `meditate_core::data_io`: the
//! `MeditateApplication` glue (DB access via `app.with_db*`), the
//! shell's localized error type, and logging. Parsing and writing,
//! Insight Timer's and Meditation Assistant's included, live in core.
//!
//! Native CSV format documented in `meditate_core::data_io`.

use std::path::Path;

use meditate_core::data_io::ParsedImport;

use crate::application::MeditateApplication;

/// Core's import and export error, or no database open.
#[derive(Debug)]
pub enum DataIoError {
    Core(meditate_core::data_io::DataIoError),
    NoDatabase,
}

impl std::fmt::Display for DataIoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use crate::i18n::gettext;
        use meditate_core::data_io::DataIoError as Core;
        match self {
            DataIoError::Core(Core::Io(e)) => write!(f, "{}: {e}", gettext("File error")),
            DataIoError::Core(Core::Db(e)) => write!(f, "{}: {e}", gettext("Database error")),
            DataIoError::NoDatabase => write!(f, "{}", gettext("Database unavailable")),
        }
    }
}

impl From<meditate_core::data_io::DataIoError> for DataIoError {
    fn from(e: meditate_core::data_io::DataIoError) -> Self { DataIoError::Core(e) }
}
impl From<meditate_core::db::DbError> for DataIoError {
    fn from(e: meditate_core::db::DbError) -> Self { DataIoError::Core(e.into()) }
}

/// Suggested filename for an export, e.g. `meditate-backup-2026-04-20_142030.csv`.
pub fn suggested_export_filename() -> String {
    let now = crate::time::now_local();
    let ts  = now.format("%Y-%m-%d_%H%M%S").map_or_else(|_| "unknown".to_string(), |s| s.to_string());
    format!("meditate-backup-{ts}.csv")
}

// ── Export ────────────────────────────────────────────────────────────────────

/// Write every session in the DB to `path` as CSV. Returns how many rows
/// were written. Runs off the main thread.
pub async fn export_csv(app: &MeditateApplication, path: std::path::PathBuf) -> Result<usize, DataIoError> {
    let to = path.clone();
    let result: Result<usize, DataIoError> = app
        .with_db_blocking(move |db| meditate_core::data_io::export_csv(db, &to))
        .await
        .ok_or(DataIoError::NoDatabase)?
        .map_err(DataIoError::from);
    match &result {
        Ok(n) => meditate_core::log(
            "export.csv",
            &format!("wrote sessions={n} path={}", path.display()),
        ),
        Err(e) => meditate_core::log(
            "export.csv",
            &format!("FAILED path={} err={e}", path.display()),
        ),
    }
    result
}

// ── Import ────────────────────────────────────────────────────────────────────

/// Read a backup (native format) without writing anything.
pub fn parse_csv(path: &Path) -> Result<ParsedImport, DataIoError> {
    logged("import.csv", path, meditate_core::data_io::parse_csv(path))
}

/// Read an Insight Timer export without writing anything. Its
/// local-time conversion is core's, DST-safe.
pub fn parse_insighttimer(path: &Path) -> Result<ParsedImport, DataIoError> {
    logged(
        "import.insighttimer",
        path,
        meditate_core::data_io::parse_insighttimer_csv(path),
    )
}

/// Read a Meditation Assistant export without writing anything.
pub fn parse_meditation_assistant(path: &Path) -> Result<ParsedImport, DataIoError> {
    logged(
        "import.meditation_assistant",
        path,
        meditate_core::data_io::parse_meditation_assistant_csv(path),
    )
}

fn logged(
    tag: &str,
    path: &Path,
    result: Result<ParsedImport, meditate_core::data_io::DataIoError>,
) -> Result<ParsedImport, DataIoError> {
    match &result {
        Ok(p) => meditate_core::log(
            tag,
            &format!("read rows={} unreadable={} path={}", p.rows.len(), p.unreadable.len(), path.display()),
        ),
        Err(e) => meditate_core::log(tag, &format!("FAILED path={} err={e}", path.display())),
    }
    Ok(result?)
}

/// Write a read file: all of it, or on an error nothing. Runs off the
/// main thread.
pub async fn import_parsed(app: &MeditateApplication, parsed: ParsedImport) -> Result<usize, DataIoError> {
    let result: Result<usize, DataIoError> = app
        .with_db_blocking(move |db| meditate_core::data_io::import_parsed(db, &parsed))
        .await
        .ok_or(DataIoError::NoDatabase)?
        .map_err(DataIoError::from);
    match &result {
        Ok(n) => meditate_core::log("import.write", &format!("wrote sessions={n}")),
        Err(e) => meditate_core::log("import.write", &format!("FAILED err={e}")),
    }
    result
}

// ── Delete all ────────────────────────────────────────────────────────────────

/// Runs off the main thread.
pub async fn delete_all(app: &MeditateApplication) -> Result<usize, DataIoError> {
    app.with_db_blocking(super::db::Database::delete_all_sessions)
        .await
        .ok_or(DataIoError::NoDatabase)?
        .map_err(Into::into)
}

#[cfg(test)]
mod tests {
    /// A file is read before anything is written. One with unreadable
    /// lines is imported in part only when the user says so: the
    /// question names the first such line, and Cancel writes nothing.
    #[test]
    fn a_partly_unreadable_file_asks_before_importing() {
        let src = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/preferences.rs"),
        )
        .unwrap();
        let at = src.find("async fn import_file(").unwrap();
        let body = &src[at..at + src[at..].find("\n}\n").unwrap()];
        let ask = body.find("if let Some(question) = parsed.question() {").expect("asks first");
        assert!(body.contains("alert.set_response_enabled(\"import\", question.can_import);"));
        let answer = body.find("if alert.choose_future(Some(dialog)).await != \"import\" {\n            return;").expect("Cancel writes nothing");
        assert!(ask < answer && answer < body.find("data_io::import_parsed(").unwrap());
        assert_eq!(src.matches("data_io::import_parsed(").count(), 1, "one write");
    }
}
