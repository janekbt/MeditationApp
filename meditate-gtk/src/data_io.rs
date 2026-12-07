//! GTK-shell wrappers around `meditate_core::data_io`: the
//! `MeditateApplication` glue (DB access via `app.with_db*`), the
//! shell's localized error type, and logging. Parsing and writing,
//! Insight Timer's and Meditation Assistant's included, live in core.
//!
//! Native CSV format documented in `meditate_core::data_io`.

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
