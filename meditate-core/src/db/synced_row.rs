//! The row types of the synced tables keyed by uuid (guided files,
//! presets, interval bells, vibration patterns, bell sounds), and the
//! one find, insert, edit and delete they share.

use rusqlite::params;

use super::events::EventKind;
use super::{Database, DbError, Result};

pub(super) trait SyncedRow: Clone + PartialEq {
    const TABLE: &'static str;
    const COLUMNS: &'static str;
    const INSERT: EventKind;
    const UPDATE: EventKind;
    const DELETE: EventKind;
    /// The error for a name another row holds; `None`: no name.
    const DUPLICATE: Option<fn(String) -> DbError> = None;
    fn from_row(row: &rusqlite::Row) -> rusqlite::Result<Self>;
    fn uuid(&self) -> &str;
    /// Every column, for the event a peer rebuilds the row from.
    fn payload(&self) -> serde_json::Value;
    fn name(&self) -> &str {
        ""
    }
    /// True when `self`, edited from `stored`, changes nothing.
    fn unchanged(&mut self, stored: &Self) -> bool {
        self == stored
    }
    /// Mark an edit (its `updated_iso`).
    fn touch(&mut self) {}
}

/// True iff a row of `table` other than `except_uuid` holds `name`
/// (case-insensitive): the import and rename dialogs' live check.
pub(super) fn is_name_taken(db: &Database, table: &'static str, name: &str, except_uuid: &str) -> Result<bool> {
    let sql = format!("SELECT 1 FROM {table} WHERE name = ?1 COLLATE NOCASE AND uuid != ?2");
    Ok(db.query_one(&sql, params![name, except_uuid], |_| Ok(()))?.is_some())
}

impl Database {
    pub(super) fn find<R: SyncedRow>(&self, uuid: &str) -> Result<Option<R>> {
        let sql = format!("SELECT {} FROM {} WHERE uuid = ?1", R::COLUMNS, R::TABLE);
        self.query_one(&sql, params![uuid], R::from_row)
    }

    fn refuse_taken<R: SyncedRow>(&self, row: &R) -> Result<()> {
        match R::DUPLICATE {
            Some(duplicate) if is_name_taken(self, R::TABLE, row.name(), row.uuid())? => Err(duplicate(row.name().to_string())),
            _ => Ok(()),
        }
    }

    /// Insert `row` as it is (its id is ignored) and return its rowid;
    /// a row already there under its uuid is returned as it is. With
    /// `check_name`, a name another row holds is refused.
    pub(super) fn insert_row<R: SyncedRow>(&self, row: &R, check_name: bool) -> Result<i64> {
        let tx = self.tx()?;
        let rowid = self.insert_new_in(R::TABLE, row.uuid(), || {
            // Checked first: the rebuild would suffix a taken name instead.
            if check_name {
                self.refuse_taken(row)?;
            }
            self.emit_and_rebuild_in(&tx, R::INSERT, row.uuid(), row.payload())
        })?;
        tx.commit()?;
        Ok(rowid)
    }

    /// See `delete_synced_row`.
    pub(super) fn delete<R: SyncedRow>(&self, uuid: &str) -> Result<()> {
        self.delete_synced_row(R::TABLE, uuid, R::DELETE).map(drop)
    }

    /// Apply `edit` to the stored row and write it, unless that changes
    /// nothing: a fresh event would undo an edit another device made in
    /// the meantime. Unknown uuids write nothing. A new name another row
    /// holds is refused. True when it wrote.
    pub(super) fn edit_row<R: SyncedRow>(&self, uuid: &str, edit: impl Fn(&mut R)) -> Result<bool> {
        let change = || {
            let Some(stored) = self.find::<R>(uuid)? else { return Ok(None) };
            let mut row = stored.clone();
            edit(&mut row);
            Ok((!row.unchanged(&stored)).then_some((row, stored)))
        };
        self.write_if(change, |tx, (mut row, stored): (R, R)| {
            if row.name() != stored.name() {
                self.refuse_taken(&row)?;
            }
            row.touch();
            self.emit_and_rebuild_in(tx, R::UPDATE, uuid, row.payload())
        })
    }
}
