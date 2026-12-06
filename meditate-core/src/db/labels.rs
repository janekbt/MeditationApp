//! `labels` table — user-managed tag library. Every CRUD op emits a
//! sync event so the library round-trips across devices.

use rusqlite::params;

use super::events::EventKind;
use super::{Database, DbError, LabelUuid, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub id: i64,
    pub name: String,
    /// Stable cross-device identity, assigned by the DB at insert time.
    /// Same semantics as `Session::uuid` — populated on read.
    pub uuid: LabelUuid,
}

/// Two labels of one name, made on two devices before they synced:
/// `duplicate` is the one with the larger uuid (the same on every
/// device), `base` the one it would merge into. Surfaced to the shells
/// so the user can merge or deliberately keep both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LabelConflict {
    pub base_id: i64,
    pub base_name: String,
    pub duplicate_id: i64,
    pub duplicate_uuid: String,
    /// Sessions on the duplicate, shown in the merge prompt.
    pub duplicate_session_count: i64,
}

/// Sync-state key holding uuids the user chose to keep-both for —
/// device-local (sync_state is not synced), so each device asks at
/// most once per conflict.
const CONFLICT_DISMISSED_KEY: &str = "label_conflict_dismissed";

/// True iff some label OTHER THAN `except_id` already uses `name`
/// (case-insensitive — the column is COLLATE NOCASE). UI-side
/// pre-validation for renames: pass the row's own id as
/// `except_id` so renaming-to-self isn't reported as a collision.
/// Pass any non-existent id (e.g. 0) when validating a brand-new
/// label.
pub fn is_label_name_taken_from_db(db: &Database, name: &str, except_id: i64) -> Result<bool> {
    Ok(db.conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM labels WHERE name = ?1 AND id != ?2)",
        params![name, except_id],
        |row| row.get(0),
    )?)
}

/// `DuplicateLabel` when another label than `except_id` holds `name`.
fn refuse_taken_label(db: &Database, name: &str, except_id: i64) -> Result<()> {
    if is_label_name_taken_from_db(db, name, except_id)? {
        return Err(DbError::DuplicateLabel(name.to_string()));
    }
    Ok(())
}

/// How many sessions reference the label with `id`. Returns 0 for
/// unreferenced or non-existent labels (no error). Used by the UI's
/// "delete N sessions?" confirmation before unlabel-on-delete.
pub fn label_session_count_from_db(db: &Database, id: i64) -> Result<i64> {
    Ok(db.conn.query_row(
        "SELECT COUNT(*) FROM sessions WHERE label_id = ?1",
        params![id],
        |row| row.get(0),
    )?)
}

pub fn count_labels_from_db(db: &Database) -> Result<i64> {
    Ok(db
        .conn
        .query_row("SELECT COUNT(*) FROM labels", [], |row| row.get(0))?)
}

/// Every label as a `Label { id, name, uuid }`, alphabetic by name
/// with the column's NOCASE collation so 'apple', 'Banana', 'cherry'
/// come back in dictionary order regardless of casing.
pub fn list_labels_from_db(db: &Database) -> Result<Vec<Label>> {
    db.query_rows("SELECT id, name, uuid FROM labels ORDER BY name", [], label_row)
}

fn label_row(row: &rusqlite::Row) -> rusqlite::Result<Label> {
    Ok(Label { id: row.get(0)?, name: row.get(1)?, uuid: row.get(2)? })
}

/// Label names by uuid, for preset subtitles: one read per list.
pub fn label_names_from_db(db: &Database) -> Result<std::collections::HashMap<String, String>> {
    Ok(list_labels_from_db(db)?.into_iter().map(|l| (l.uuid.into_string(), l.name)).collect())
}

/// How many colours the Log's label palette has; places wrap after it.
pub const LABEL_COLOR_COUNT: usize = 16;

/// Each label's place (0..16) in the Log's colour palette: labels in
/// the order they were created, the earliest `label_insert` event per
/// uuid by (lamport_ts, device_id), so synced devices agree. Labels
/// with no such event come last, by id.
pub fn label_color_places_from_db(db: &Database) -> Result<std::collections::HashMap<i64, usize>> {
    let ids: Vec<i64> = db.query_rows(
        "SELECT l.id FROM labels l LEFT JOIN events e ON e.event_uuid = (
             SELECT event_uuid FROM events
             WHERE target_id = l.uuid AND kind = 'label_insert'
             ORDER BY lamport_ts, device_id LIMIT 1)
         ORDER BY e.lamport_ts IS NULL, e.lamport_ts, e.device_id, l.id",
        [],
        |row| row.get(0),
    )?;
    Ok(ids.into_iter().enumerate().map(|(rank, id)| (id, rank % LABEL_COLOR_COUNT)).collect())
}

/// One label by its local id; `None` when it is gone.
pub fn find_label_by_id_from_db(db: &Database, id: i64) -> Result<Option<Label>> {
    db.query_one("SELECT id, name, uuid FROM labels WHERE id = ?1", [id], label_row)
}

/// Tests only: imports match names in `label_for_import`.
#[cfg(test)]
pub(crate) fn find_label_by_name_from_db(db: &Database, name: &str) -> Result<Option<i64>> {
    db.query_one("SELECT id FROM labels WHERE name = ?1", [name], |row| row.get(0))
}

impl Database {
    /// Remove the label with `id`. Sessions that referenced it survive
    /// with `label_id = None` (FK is `ON DELETE SET NULL`). Unknown ids
    /// are silently no-ops AND emit no event — peers would otherwise
    /// receive a tombstone for a label they never knew existed.
    pub fn delete_label(&self, id: i64) -> Result<()> {
        let Some(uuid) = self.uuid_by_id("labels", id)? else { return Ok(()); };
        self.delete_synced_row("labels", &uuid, EventKind::LabelDelete).map(drop)
    }

    /// Rename the label with `id` to `name`. Unknown ids are silently
    /// no-ops AND emit no event. If `name` collides case-insensitively
    /// with another label, returns `DbError::DuplicateLabel` and the
    /// transaction rolls back (so no rename event leaks to peers).
    /// Renaming a row to a case variant of its own name succeeds.
    pub fn update_label(&self, id: i64, name: &str) -> Result<()> {
        let name = crate::naming::clean(name)?;
        // Unchanged (Enter on the prefilled dialog): a fresh event would
        // undo a rename another device made in the meantime.
        let change = || Ok(find_label_by_id_from_db(self, id)?.filter(|label| label.name != name));
        self.write_if(change, |tx, label| {
            refuse_taken_label(self, name, id)?;
            self.conn.execute("UPDATE labels SET name = ?1 WHERE id = ?2", params![name, id])?;
            let payload = serde_json::json!({ "uuid": label.uuid, "name": name }).to_string();
            self.emit_event(tx, EventKind::LabelRename, label.uuid.as_str(), payload)
        })
        .map(drop)
    }

    /// Insert a new label (trimmed) and return it. Returns
    /// `DbError::DuplicateLabel` if `name` (case-insensitive) already
    /// exists.
    pub fn insert_label(&self, name: &str) -> Result<Label> {
        let name = crate::naming::clean(name)?;
        let uuid = super::mint_uuid();
        let id = self.insert_label_with_uuid(&uuid, name)?;
        Ok(Label { id, name: name.to_string(), uuid: LabelUuid::new(uuid) })
    }

    /// Insert a label with a caller-supplied uuid. Idempotent on the
    /// uuid: if a row with that uuid already exists (regardless of
    /// its current name), returns its rowid without inserting or
    /// emitting. A duplicate *name* with a different uuid still
    /// surfaces `DuplicateLabel` so unrelated callers don't silently
    /// shadow each other's rows.
    pub fn insert_label_with_uuid(&self, uuid_str: &str, name: &str) -> Result<i64> {
        self.insert_label_row(uuid_str, name, true)
    }

    fn insert_label_row(&self, uuid_str: &str, name: &str, check_name: bool) -> Result<i64> {
        let tx = self.tx()?;
        if let Some(existing) = self.existing_rowid_by_uuid("labels", uuid_str)? {
            return Ok(existing);
        }
        if check_name {
            refuse_taken_label(self, name, 0)?;
        }
        self.conn.execute("INSERT INTO labels (name, uuid) VALUES (?1, ?2)", params![name, uuid_str])?;
        let rowid = self.conn.last_insert_rowid();
        let payload = serde_json::json!({
            "uuid": uuid_str,
            "name": name,
        }).to_string();
        self.emit_event(&tx, EventKind::LabelInsert, uuid_str, payload)?;
        tx.commit()?;
        Ok(rowid)
    }

    /// The label here of each file label in `used`, so a restored
    /// backup's labels are the synced ones rather than copies:
    /// - by its id when that is here;
    /// - else the smallest-id of the file's labels of its name joins the
    ///   smallest-uuid label here of that name that is none of them;
    /// - else a new label under its own id (unchecked: the file's second
    ///   label of a name is kept, as a peer's would be).
    ///
    /// A file label without an id is the file's own one of that name, if
    /// it has one.
    pub(super) fn import_label_ids(
        &self,
        labels: &[(String, Option<super::LabelUuid>)],
        used: impl Iterator<Item = usize>,
    ) -> Result<std::collections::HashMap<usize, i64>> {
        // A 26.11.x backup may carry a row's own "(conflict-…)" name.
        let names: Vec<&str> = labels.iter()
            .map(|(name, uuid)| uuid.as_ref().map_or(name.as_str(), |u| super::plain_name(name, u.as_str())))
            .collect();
        let mut ids = std::collections::HashMap::new();
        for i in used {
            if ids.contains_key(&i) {
                continue;
            }
            // The ids of the file's labels of this name, smallest first.
            let mut twins: Vec<&str> = (0..labels.len())
                .filter(|&j| names[j].eq_ignore_ascii_case(names[i]))
                .filter_map(|j| labels[j].1.as_ref().map(|u| u.as_str()))
                .collect();
            twins.sort_unstable();
            let uuid = labels[i].1.as_ref().map(|u| u.as_str()).or(twins.first().copied());
            let id = match uuid.map(|u| self.existing_rowid_by_uuid("labels", u)).transpose()?.flatten() {
                Some(id) => id,
                None => {
                    let joins = uuid == twins.first().copied();
                    // Two labels may share a name: every device picks the same one.
                    let here: Vec<(i64, String)> = if joins {
                        self.query_rows("SELECT id, uuid FROM labels WHERE name = ?1 ORDER BY uuid", [names[i]], |row| Ok((row.get(0)?, row.get(1)?)))?
                    } else {
                        Vec::new()
                    };
                    match here.into_iter().find(|(_, other)| !twins.contains(&other.as_str())) {
                        Some((id, _)) => id,
                        None => self.insert_label_row(&uuid.map_or_else(super::mint_uuid, str::to_owned), names[i], false)?,
                    }
                }
            };
            ids.insert(i, id);
        }
        Ok(ids)
    }

    /// Every unresolved label-name conflict: each label whose name
    /// (ignoring case) a label with a smaller uuid has, paired with the
    /// smallest-uuid one. Dismissed conflicts (keep-both) are left out.
    pub fn list_label_conflicts(&self) -> Result<Vec<LabelConflict>> {
        let mut labels = list_labels_from_db(self)?;
        labels.sort_by(|a, b| a.uuid.as_str().cmp(b.uuid.as_str()));
        let dismissed = self.get_sync_state(CONFLICT_DISMISSED_KEY, "")?;
        let dismissed: std::collections::HashSet<&str> =
            dismissed.split(',').filter(|s| !s.is_empty()).collect();
        let mut bases: std::collections::HashMap<String, &Label> = std::collections::HashMap::new();
        let mut out = Vec::new();
        for l in &labels {
            // ASCII only, as the name check (COLLATE NOCASE) folds.
            let base = match bases.entry(l.name.to_ascii_lowercase()) {
                std::collections::hash_map::Entry::Vacant(slot) => {
                    slot.insert(l);
                    continue;
                }
                std::collections::hash_map::Entry::Occupied(slot) => *slot.get(),
            };
            if dismissed.contains(l.uuid.as_str()) {
                continue;
            }
            out.push(LabelConflict {
                base_id: base.id,
                base_name: base.name.clone(),
                duplicate_id: l.id,
                duplicate_uuid: l.uuid.to_string(),
                duplicate_session_count: label_session_count_from_db(self, l.id)?,
            });
        }
        Ok(out)
    }

    /// Merge `from_id` into `into_id`: re-tag every session of
    /// `from` (each an authored `session_update` event), then
    /// delete the emptied label (`label_delete` event). Everything
    /// rides the event log, so peers converge to the same merged
    /// state on their next sync. Returns the re-tagged count.
    pub fn merge_labels(&self, from_id: i64, into_id: i64) -> Result<usize> {
        // One transaction: the merge lands whole or, on an error,
        // leaves both labels as they were.
        let tx = self.tx()?;
        let sessions = crate::db::sessions::list_sessions_for_label_from_db(
            self, from_id,
        )?;
        let n = sessions.len();
        for (id, mut session) in sessions {
            session.label_id = Some(into_id);
            self.update_session(id, &session)?;
        }
        // A mode whose default was the merged-away label takes the kept one.
        if let (Some(from_uuid), Some(into_uuid)) = (self.uuid_by_id("labels", from_id)?, self.uuid_by_id("labels", into_id)?) {
            for mode in [crate::SessionMode::Timer, crate::SessionMode::BoxBreath, crate::SessionMode::Guided] {
                let current = crate::labels::label_uuid_from_db(self, mode)
                    .unwrap_or_else(|| crate::settings_keys::default_label_uuid_for_mode(mode).to_string());
                if current == from_uuid {
                    self.set_setting(crate::settings_keys::label_uuid_key_for_mode(mode), &into_uuid)?;
                }
            }
            // A preset pinned to the merged-away label takes the kept one.
            for preset in crate::db::list_presets_from_db(self)? {
                if let Some(config) = crate::preset_config::retarget_label(&preset.config_json, preset.mode, &from_uuid, &into_uuid) {
                    self.update_preset_config(preset.uuid.as_str(), &config)?;
                }
            }
        }
        self.delete_label(from_id)?;
        tx.commit()?;
        crate::diag::log(
            "label.merge",
            &format!("from={from_id} into={into_id} retagged={n}"),
        );
        Ok(n)
    }

    /// Keep-both: never prompt for this duplicate's uuid again on this
    /// device.
    pub fn dismiss_label_conflict(&self, duplicate_uuid: &str) -> Result<()> {
        let cur = self.get_sync_state(CONFLICT_DISMISSED_KEY, "")?;
        if cur.split(',').any(|u| u == duplicate_uuid) {
            return Ok(());
        }
        let next = if cur.is_empty() {
            duplicate_uuid.to_string()
        } else {
            format!("{cur},{duplicate_uuid}")
        };
        self.set_sync_state(CONFLICT_DISMISSED_KEY, &next)
    }

    /// Recompute the `labels` row for `label_uuid` from the events table.
    /// Same precedence rules as sessions: tombstone wins on tie/precedence,
    /// else the highest-(lamport, device_id) mutate event drives the name.
    pub(super) fn recompute_label(&self, label_uuid: &str) -> Result<()> {
        let Some(v) = self.winning_mutate(label_uuid, [EventKind::LabelInsert, EventKind::LabelRename], EventKind::LabelDelete)? else {
            // Tombstoned. `ON DELETE SET NULL` on the FK clears
            // label_id on any cached sessions that referenced this row.
            self.delete_row("labels", label_uuid)?;
            return Ok(());
        };
        let name = super::plain_name(v["name"].as_str().unwrap_or_default(), label_uuid);
        // Two devices may have picked one name before they synced; both stay.
        self.conn.prepare_cached(
            "INSERT INTO labels (uuid, name) VALUES (?1, ?2)
             ON CONFLICT(uuid) DO UPDATE SET name = excluded.name",
        )?.execute(params![label_uuid, name])?;

        // Re-link any sessions whose LATEST mutate event references
        // this label. Without this, an out-of-order delivery
        // (session_insert arrives in batch 1, label_insert in
        // batch 2) leaves the session permanently orphaned —
        // recompute_session ran before the label existed and set
        // label_id = None, but nothing recomputes the session when
        // the label finally arrives. Only "latest mutate references
        // this label" matches: a session that was inserted with L1
        // and later updated to L2 must NOT be re-stolen by L1.
        self.conn.execute(
            "UPDATE sessions
             SET label_id = (SELECT id FROM labels WHERE uuid = ?1)
             WHERE uuid IN (
                 SELECT e1.target_id FROM events e1
                 WHERE e1.kind IN ('session_insert', 'session_update')
                   AND json_extract(e1.payload, '$.label_uuid') = ?1
                   AND NOT EXISTS (
                       SELECT 1 FROM events e2
                       WHERE e2.target_id = e1.target_id
                         AND e2.kind IN ('session_insert', 'session_update')
                         AND (e2.lamport_ts > e1.lamport_ts
                              OR (e2.lamport_ts = e1.lamport_ts
                                  AND e2.device_id > e1.device_id))
                   )
             )",
            params![label_uuid],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{test_helpers::*, Event, Session, SessionMode};

    fn places_by_name(db: &Database) -> Vec<(String, usize)> {
        let places = label_color_places_from_db(db).unwrap();
        let mut v: Vec<(String, usize)> = list_labels_from_db(db).unwrap()
            .into_iter().map(|l| (l.name, places[&l.id])).collect();
        v.sort_by_key(|(_, p)| *p);
        v
    }

    #[test]
    fn label_names_are_keyed_by_uuid() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Walking").unwrap().id;
        let uuid = list_labels_from_db(&db).unwrap().into_iter().find(|l| l.id == id).unwrap().uuid;
        let names = label_names_from_db(&db).unwrap();
        assert_eq!(names.get(uuid.as_str()).map(String::as_str), Some("Walking"));
        assert_eq!(names.len(), list_labels_from_db(&db).unwrap().len());
    }

    #[test]
    fn labels_take_colours_in_the_order_they_were_created() {
        let db = Database::open_in_memory().unwrap();
        for name in ["Morning", "Walking", "Evening"] {
            db.insert_label(name).unwrap();
        }
        let before = places_by_name(&db);
        assert_eq!(before, [("Morning".into(), 0), ("Walking".into(), 1), ("Evening".into(), 2)]);
        db.insert_label("Body Scan").unwrap();
        assert_eq!(places_by_name(&db)[..3], before[..]);
        assert_eq!(places_by_name(&db)[3], ("Body Scan".into(), 3));
        for i in 5..=17 {
            db.insert_label(&format!("L{i}")).unwrap();
        }
        let places = label_color_places_from_db(&db).unwrap();
        let seventeenth = find_label_by_name_from_db(&db, "L17").unwrap().unwrap();
        let sixteenth = find_label_by_name_from_db(&db, "L16").unwrap().unwrap();
        assert_eq!(places[&sixteenth], 15);
        assert_eq!(places[&seventeenth], 0);
    }

    #[test]
    fn a_rename_keeps_a_label_colour_and_a_delete_moves_later_ones_up() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        let walking = db.insert_label("Walking").unwrap().id;
        db.insert_label("Evening").unwrap();
        db.update_label(walking, "Walk").unwrap();
        assert_eq!(places_by_name(&db), [("Morning".into(), 0), ("Walk".into(), 1), ("Evening".into(), 2)]);
        db.delete_label(morning).unwrap();
        assert_eq!(places_by_name(&db), [("Walk".into(), 0), ("Evening".into(), 1)]);
    }

    #[test]
    fn a_label_made_before_a_device_first_synced_moves_the_others_once() {
        let laptop = Database::open_in_memory().unwrap();
        for i in 0..3 {
            laptop.insert_session(&Session::from_unix(1_700_000_000 + i * 3600, 600, None, None, SessionMode::Timer, None, None))
                .unwrap();
        }
        laptop.insert_label("Morning").unwrap();
        laptop.insert_label("Evening").unwrap();
        let phone = Database::open_in_memory().unwrap();
        phone.insert_label("Walking").unwrap();
        let from_laptop = laptop.all_events().unwrap();
        let from_phone = phone.all_events().unwrap();
        laptop.replay_events(&from_phone).unwrap();
        phone.replay_events(&from_laptop).unwrap();
        let want: [(String, usize); 3] = [("Walking".into(), 0), ("Morning".into(), 1), ("Evening".into(), 2)];
        assert_eq!(places_by_name(&laptop), want);
        assert_eq!(places_by_name(&phone), want);
    }

    #[test]
    fn synced_devices_agree_on_label_colours() {
        let a = Database::open_in_memory().unwrap();
        let b = Database::open_in_memory().unwrap();
        a.insert_label("Morning").unwrap();
        a.insert_label("Evening").unwrap();
        b.insert_label("Walking").unwrap();
        let from_a = a.all_events().unwrap();
        let from_b = b.all_events().unwrap();
        a.replay_events(&from_b).unwrap();
        b.replay_events(&from_a).unwrap();
        let on_a = places_by_name(&a);
        let mut seen: Vec<usize> = on_a.iter().map(|(_, p)| *p).collect();
        seen.sort();
        assert_eq!(seen, [0, 1, 2]);
        assert_eq!(on_a, places_by_name(&b));
    }

    #[test]
    fn a_merge_lands_whole_or_not_at_all() {
        // One write per session: a failure partway left the sessions
        // split between the two labels, and nothing said so.
        let db = Database::open_in_memory().unwrap();
        let from = db.insert_label("Walking").unwrap().id;
        let into = db.insert_label("Walk").unwrap().id;
        for i in 0..3 {
            db.insert_session(&Session::from_unix(1_700_000_000 + i * 3600, 600, Some(from), None, SessionMode::Timer, None, None))
                .unwrap();
        }
        db.conn
            .execute_batch("CREATE TRIGGER boom BEFORE DELETE ON labels BEGIN SELECT RAISE(ABORT, 'boom'); END;")
            .unwrap();
        assert!(db.merge_labels(from, into).is_err());
        let labels: Vec<Option<i64>> =
            crate::db::list_sessions_from_db(&db).unwrap().iter().map(|(_, s)| s.label_id).collect();
        assert_eq!(labels, [Some(from); 3]);
    }

    #[test]
    fn inserting_label_increases_count() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        assert_eq!(count_labels_from_db(&db).unwrap(), 1);
    }

    #[test]
    fn inserting_two_distinct_labels_yields_count_of_two() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        db.insert_label("Evening").unwrap();
        assert_eq!(count_labels_from_db(&db).unwrap(), 2);
    }

    #[test]
    fn a_label_cannot_take_a_used_name() {
        let db = Database::open_in_memory().unwrap();
        let walking = db.insert_label("Walking").unwrap();
        let other = db.insert_label("Sitting").unwrap();
        let before = sent(&db);
        assert!(matches!(db.insert_label("walking"), Err(DbError::DuplicateLabel(_))));
        assert!(matches!(db.update_label(other.id, "WALKING"), Err(DbError::DuplicateLabel(_))));
        assert_eq!(sent(&db), before, "a refused name sends nothing");
        db.update_label(walking.id, "walking").unwrap();
        assert_eq!(find_label_by_id_from_db(&db, walking.id).unwrap().unwrap().name, "walking");
    }

    #[test]
    fn creating_a_label_returns_it() {
        let db = Database::open_in_memory().unwrap();
        let label = db.insert_label("  Walk ").unwrap();
        let stored = list_labels_from_db(&db).unwrap();
        assert_eq!(stored.len(), 1);
        assert_eq!(label.name, "Walk");
        assert_eq!(label, stored[0]);
    }

    #[test]
    fn inserting_duplicate_label_returns_err() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let second = db.insert_label("Morning");
        assert!(second.is_err());
        assert_eq!(count_labels_from_db(&db).unwrap(), 1);
    }

    #[test]
    fn is_label_name_taken_false_for_empty_db() {
        let db = Database::open_in_memory().unwrap();
        assert!(!is_label_name_taken_from_db(&db, "Morning", 0).unwrap());
    }

    #[test]
    fn is_label_name_taken_true_for_existing_other_label() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let evening = db.insert_label("Evening").unwrap().id;
        assert!(is_label_name_taken_from_db(&db, "Morning", evening).unwrap());
    }

    #[test]
    fn is_label_name_taken_false_when_only_owner_is_excluded() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        assert!(!is_label_name_taken_from_db(&db, "Morning", morning).unwrap());
    }

    #[test]
    fn is_label_name_taken_is_case_insensitive() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        assert!(is_label_name_taken_from_db(&db, "morning", 0).unwrap());
        assert!(is_label_name_taken_from_db(&db, "MORNING", 0).unwrap());
        assert!(!is_label_name_taken_from_db(&db, "morning", morning).unwrap());
    }

    #[test]
    fn label_session_count_zero_for_unreferenced_label() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Morning").unwrap().id;
        assert_eq!(label_session_count_from_db(&db, id).unwrap(), 0);
    }

    #[test]
    fn label_session_count_counts_referencing_sessions() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        let evening = db.insert_label("Evening").unwrap().id;
        for i in 0..3 {
            db.insert_session(&Session {
                start_iso: format!("2026-04-2{i}T10:00:00Z"),
                duration_secs: 600,
                label_id: Some(morning),
                notes: None,
                mode: SessionMode::Timer,
                uuid: crate::db::SessionUuid::new(""),
                guided_file_uuid: None,
                guided_file_name: None,
            }).unwrap();
        }
        db.insert_session(&Session {
            start_iso: "2026-04-27T19:00:00Z".to_string(),
            duration_secs: 600,
            label_id: Some(evening),
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        for i in 0..2 {
            db.insert_session(&Session {
                start_iso: format!("2026-04-2{i}T20:00:00Z"),
                duration_secs: 300,
                label_id: None,
                notes: None,
                mode: SessionMode::Timer,
                uuid: crate::db::SessionUuid::new(""),
                guided_file_uuid: None,
                guided_file_name: None,
            }).unwrap();
        }
        assert_eq!(label_session_count_from_db(&db, morning).unwrap(), 3);
        assert_eq!(label_session_count_from_db(&db, evening).unwrap(), 1);
    }

    #[test]
    fn label_session_count_unknown_id_is_zero() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(label_session_count_from_db(&db, 9999).unwrap(), 0);
    }

    #[test]
    fn delete_label_removes_only_that_row() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        let evening = db.insert_label("Evening").unwrap().id;
        db.delete_label(morning).unwrap();
        assert_eq!(find_label_by_name_from_db(&db, "Morning").unwrap(), None);
        assert_eq!(find_label_by_name_from_db(&db, "Evening").unwrap(), Some(evening));
        let names: Vec<String> =
            list_labels_from_db(&db).unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(names, vec!["Evening"]);
        assert_eq!(count_labels_from_db(&db).unwrap(), 1);
    }

    #[test]
    fn delete_label_unknown_id_is_noop() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Morning").unwrap().id;
        db.delete_label(id + 999).unwrap();
        assert_eq!(count_labels_from_db(&db).unwrap(), 1);
        assert_eq!(find_label_by_name_from_db(&db, "Morning").unwrap(), Some(id));
    }

    #[test]
    fn delete_label_unlinks_sessions_via_set_null() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        let labeled_id = db.insert_session(&Session {
            start_iso: "2026-04-27T10:00:00Z".to_string(),
            duration_secs: 600,
            label_id: Some(morning),
            notes: Some("first sit".to_string()),
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        let labeled_id2 = db.insert_session(&Session {
            start_iso: "2026-04-27T11:00:00Z".to_string(),
            duration_secs: 1200,
            label_id: Some(morning),
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        let unlabeled_id = db.insert_session(&Session {
            start_iso: "2026-04-27T12:00:00Z".to_string(),
            duration_secs: 300,
            label_id: None,
            notes: None,
            mode: SessionMode::BoxBreath,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();

        db.delete_label(morning).unwrap();

        let rows = crate::db::list_sessions_from_db(&db).unwrap();
        assert_eq!(rows.len(), 3);
        let by_id: std::collections::HashMap<i64, &Session> =
            rows.iter().map(|(i, s)| (*i, s)).collect();
        assert_eq!(by_id[&labeled_id].label_id, None);
        assert_eq!(by_id[&labeled_id2].label_id, None);
        assert_eq!(by_id[&unlabeled_id].label_id, None);
        assert_eq!(count_labels_from_db(&db).unwrap(), 0);
    }

    #[test]
    fn delete_label_does_not_affect_unrelated_sessions() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        let evening = db.insert_label("Evening").unwrap().id;
        let evening_id = db.insert_session(&Session {
            start_iso: "2026-04-27T19:00:00Z".to_string(),
            duration_secs: 600,
            label_id: Some(evening),
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        db.delete_label(morning).unwrap();
        let row = &crate::db::list_sessions_from_db(&db).unwrap()[0];
        assert_eq!(row.0, evening_id);
        assert_eq!(row.1.label_id, Some(evening));
    }

    #[test]
    fn update_label_renames_row() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        let evening = db.insert_label("Evening").unwrap().id;
        db.update_label(morning, "Pre-coffee").unwrap();
        assert_eq!(find_label_by_name_from_db(&db, "Pre-coffee").unwrap(), Some(morning));
        assert_eq!(find_label_by_name_from_db(&db, "Morning").unwrap(), None);
        assert_eq!(find_label_by_name_from_db(&db, "Evening").unwrap(), Some(evening));
        assert_eq!(count_labels_from_db(&db).unwrap(), 2);
    }

    #[test]
    fn update_label_to_same_name_is_idempotent() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Morning").unwrap().id;
        db.update_label(id, "Morning").unwrap();
        assert_eq!(count_labels_from_db(&db).unwrap(), 1);
        assert_eq!(find_label_by_name_from_db(&db, "Morning").unwrap(), Some(id));
    }

    #[test]
    fn list_labels_returns_label_per_row_alphabetic_by_name() {
        let db = Database::open_in_memory().unwrap();
        let evening = db.insert_label("Evening").unwrap().id;
        let morning = db.insert_label("Morning").unwrap().id;
        let afternoon = db.insert_label("Afternoon").unwrap().id;
        let rows = list_labels_from_db(&db).unwrap();
        assert_eq!(rows.len(), 3);
        let uuids: std::collections::HashSet<_> =
            rows.iter().map(|l| l.uuid.clone()).collect();
        assert_eq!(uuids.len(), 3);
        for label in &rows {
            assert!(looks_like_uuid_v4(label.uuid.as_str()));
        }
        let by_name: std::collections::HashMap<_, _> =
            rows.iter().map(|l| (l.name.clone(), l.uuid.clone())).collect();
        assert_eq!(rows, vec![
            Label { id: afternoon, name: "Afternoon".to_string(),
                uuid: by_name["Afternoon"].clone() },
            Label { id: evening,   name: "Evening".to_string(),
                uuid: by_name["Evening"].clone() },
            Label { id: morning,   name: "Morning".to_string(),
                uuid: by_name["Morning"].clone() },
        ]);
    }

    #[test]
    fn list_labels_returns_label_per_row_case_insensitive_sort() {
        let db = Database::open_in_memory().unwrap();
        let banana = db.insert_label("Banana").unwrap().id;
        let cherry = db.insert_label("cherry").unwrap().id;
        let apple = db.insert_label("apple").unwrap().id;
        let rows = list_labels_from_db(&db).unwrap();
        let names: Vec<&str> = rows.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, vec!["apple", "Banana", "cherry"]);
        assert_eq!(rows[0].id, apple);
        assert_eq!(rows[1].id, banana);
        assert_eq!(rows[2].id, cherry);
    }

    #[test]
    fn update_label_to_case_variant_of_own_name_succeeds() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("morning").unwrap().id;
        db.update_label(id, "Morning").unwrap();
        assert_eq!(find_label_by_name_from_db(&db, "morning").unwrap(), Some(id));
        assert_eq!(find_label_by_name_from_db(&db, "Morning").unwrap(), Some(id));
        let names: Vec<String> =
            list_labels_from_db(&db).unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(names, vec!["Morning"]);
    }

    #[test]
    fn update_label_to_existing_other_name_returns_duplicate_error() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        let _evening = db.insert_label("Evening").unwrap().id;
        let result = db.update_label(morning, "Evening");
        assert!(
            matches!(result, Err(DbError::DuplicateLabel(ref n)) if n == "Evening"),
            "expected DuplicateLabel(\"Evening\"), got {result:?}"
        );
        assert_eq!(find_label_by_name_from_db(&db, "Morning").unwrap(), Some(morning));
    }

    #[test]
    fn update_label_to_case_variant_of_other_name_returns_duplicate_error() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap().id;
        db.insert_label("Evening").unwrap();
        let result = db.update_label(morning, "evening");
        assert!(
            matches!(result, Err(DbError::DuplicateLabel(ref n)) if n == "evening"),
            "expected DuplicateLabel(\"evening\"), got {result:?}"
        );
    }

    #[test]
    fn update_label_unknown_id_is_noop() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Morning").unwrap().id;
        db.update_label(id + 999, "Phantom").unwrap();
        assert_eq!(find_label_by_name_from_db(&db, "Morning").unwrap(), Some(id));
        assert_eq!(find_label_by_name_from_db(&db, "Phantom").unwrap(), None);
        assert_eq!(count_labels_from_db(&db).unwrap(), 1);
    }

    #[test]
    fn insert_label_returns_new_rowid() {
        let db = Database::open_in_memory().unwrap();
        let id1 = db.insert_label("Morning").unwrap().id;
        let id2 = db.insert_label("Evening").unwrap().id;
        let id3 = db.insert_label("Afternoon").unwrap().id;
        assert_eq!(id1, 1);
        assert_eq!(id2, 2);
        assert_eq!(id3, 3);
        assert_eq!(find_label_by_name_from_db(&db, "Morning").unwrap(), Some(id1));
        assert_eq!(find_label_by_name_from_db(&db, "Evening").unwrap(), Some(id2));
    }

    #[test]
    fn label_uniqueness_is_case_insensitive() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let result = db.insert_label("morning");
        assert!(
            matches!(result, Err(DbError::DuplicateLabel(ref name)) if name == "morning")
        );
        assert!(matches!(db.insert_label("MORNING"), Err(DbError::DuplicateLabel(_))));
        assert!(matches!(db.insert_label("MoRnInG"), Err(DbError::DuplicateLabel(_))));
        assert_eq!(count_labels_from_db(&db).unwrap(), 1);
    }

    #[test]
    fn find_label_by_name_is_case_insensitive() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let canonical_id = find_label_by_name_from_db(&db, "Morning").unwrap();
        assert!(canonical_id.is_some());
        assert_eq!(find_label_by_name_from_db(&db, "morning").unwrap(), canonical_id);
        assert_eq!(find_label_by_name_from_db(&db, "MORNING").unwrap(), canonical_id);
        assert_eq!(find_label_by_name_from_db(&db, "MoRnInG").unwrap(), canonical_id);
    }

    #[test]
    fn duplicate_label_error_identifies_offending_name() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let err = db.insert_label("Morning").unwrap_err();
        assert!(matches!(err, DbError::DuplicateLabel(ref name) if name == "Morning"));
    }

    #[test]
    fn list_labels_returns_inserted_names_alphabetically() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        db.insert_label("Afternoon").unwrap();
        db.insert_label("Evening").unwrap();
        let names: Vec<String> =
            list_labels_from_db(&db).unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(names, vec!["Afternoon", "Evening", "Morning"]);
    }

    #[test]
    fn find_label_by_name_returns_some_id_when_present() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        assert!(find_label_by_name_from_db(&db, "Morning").unwrap().is_some());
    }

    #[test]
    fn a_label_is_found_by_its_id() {
        let db = Database::open_in_memory().unwrap();
        let morning = db.insert_label("Morning").unwrap();
        let evening = db.insert_label("Evening").unwrap();
        let found = find_label_by_id_from_db(&db, evening.id).unwrap().unwrap();
        assert_eq!((found.id, found.name.as_str(), &found.uuid), (evening.id, "Evening", &evening.uuid));
        db.delete_label(morning.id).unwrap();
        assert_eq!(find_label_by_id_from_db(&db, morning.id).unwrap(), None, "deleted");
        assert_eq!(find_label_by_id_from_db(&db, 0).unwrap(), None, "no label");
    }

    #[test]
    fn find_label_by_name_returns_none_when_absent() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(find_label_by_name_from_db(&db, "Morning").unwrap(), None);
    }

    #[test]
    fn insert_label_appends_a_label_insert_event() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let events = db.pending_events().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].1.kind, "label_insert");
    }

    #[test]
    fn label_insert_event_payload_carries_uuid_and_name() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let row_uuid = list_labels_from_db(&db).unwrap()[0].uuid.clone();
        let payload = event_payload(&db.pending_events().unwrap()[0].1);
        assert_eq!(payload["uuid"], serde_json::Value::String(row_uuid.into_string()));
        assert_eq!(payload["name"], "Morning");
    }

    #[test]
    fn duplicate_insert_label_emits_no_event() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        drain_events(&db);
        let result = db.insert_label("Morning");
        assert!(result.is_err());
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn update_label_appends_a_label_rename_event() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Morning").unwrap().id;
        let row_uuid = list_labels_from_db(&db).unwrap()[0].uuid.clone();
        drain_events(&db);
        db.update_label(id, "Sunrise").unwrap();
        let events = db.pending_events().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].1.kind, "label_rename");
        let payload = event_payload(&events[0].1);
        assert_eq!(payload["uuid"], serde_json::Value::String(row_uuid.into_string()));
        assert_eq!(payload["name"], "Sunrise");
    }

    #[test]
    fn update_label_unknown_id_emits_no_event() {
        let db = Database::open_in_memory().unwrap();
        drain_events(&db);
        db.update_label(9999, "Whatever").unwrap();
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn update_label_to_duplicate_emits_no_event() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let evening_id = db.insert_label("Evening").unwrap().id;
        drain_events(&db);
        let result = db.update_label(evening_id, "Morning");
        assert!(result.is_err());
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn delete_label_appends_a_label_delete_event() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Morning").unwrap().id;
        let row_uuid = list_labels_from_db(&db).unwrap()[0].uuid.clone();
        drain_events(&db);
        db.delete_label(id).unwrap();
        let events = db.pending_events().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].1.kind, "label_delete");
        let payload = event_payload(&events[0].1);
        assert_eq!(payload["uuid"], serde_json::Value::String(row_uuid.into_string()));
    }

    #[test]
    fn delete_label_unknown_id_emits_no_event() {
        let db = Database::open_in_memory().unwrap();
        drain_events(&db);
        db.delete_label(9999).unwrap();
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn apply_event_label_insert_creates_the_label() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_label_insert(LABEL_X, 5, DEVICE_A, "Morning")).unwrap();
        let labels = list_labels_from_db(&db).unwrap();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].name, "Morning");
        assert_eq!(labels[0].uuid, LABEL_X);
    }

    #[test]
    fn apply_event_label_rename_updates_the_name() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_label_insert(LABEL_X, 5, DEVICE_A, "Morning")).unwrap();
        db.apply_event(&synth_label_rename(LABEL_X, 10, DEVICE_A, "Sunrise")).unwrap();
        let labels = list_labels_from_db(&db).unwrap();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].name, "Sunrise");
        assert_eq!(labels[0].uuid, LABEL_X);
    }

    #[test]
    fn apply_event_label_delete_removes_the_label() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_label_insert(LABEL_X, 5, DEVICE_A, "Morning")).unwrap();
        db.apply_event(&synth_label_delete(LABEL_X, 10, DEVICE_A)).unwrap();
        assert!(list_labels_from_db(&db).unwrap().is_empty());
    }

    #[test]
    fn apply_event_label_tombstone_resists_lower_lamport_insert() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_label_delete(LABEL_X, 10, DEVICE_A)).unwrap();
        db.apply_event(&synth_label_insert(LABEL_X, 5, DEVICE_A, "Morning")).unwrap();
        assert!(list_labels_from_db(&db).unwrap().is_empty());
    }

    #[test]
    fn apply_event_label_concurrent_renames_break_ties_on_device_id() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_label_insert(LABEL_X, 1, DEVICE_A, "Morning")).unwrap();
        db.apply_event(&synth_label_rename(LABEL_X, 5, DEVICE_A, "From A")).unwrap();
        db.apply_event(&synth_label_rename(LABEL_X, 5, DEVICE_B, "From B")).unwrap();
        let labels = list_labels_from_db(&db).unwrap();
        assert_eq!(labels[0].name, "From B");
    }

    #[test]
    fn apply_event_label_delete_clears_label_id_on_cached_sessions() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_label_insert(LABEL_X, 1, DEVICE_A, "Morning")).unwrap();
        db.apply_event(&synth_session_insert(
            SESSION_X, 2, DEVICE_A,
            "2026-04-30T10:00:00", 600,
            Some(LABEL_X), None, SessionMode::Timer,
        )).unwrap();
        assert!(crate::db::list_sessions_from_db(&db).unwrap()[0].1.label_id.is_some());
        db.apply_event(&synth_label_delete(LABEL_X, 10, DEVICE_A)).unwrap();
        assert!(list_labels_from_db(&db).unwrap().is_empty());
        let s = &crate::db::list_sessions_from_db(&db).unwrap()[0].1;
        assert_eq!(s.label_id, None);
    }

    #[test]
    fn apply_event_label_is_idempotent() {
        let db = Database::open_in_memory().unwrap();
        let event = synth_label_insert(LABEL_X, 5, DEVICE_A, "Morning");
        db.apply_event(&event).unwrap();
        db.apply_event(&event).unwrap();
        let labels = list_labels_from_db(&db).unwrap();
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].name, "Morning");
    }

    // ── UUIDs on labels ──────────────────────────────────────────────────

    #[test]
    fn inserted_label_has_a_uuid() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let labels = list_labels_from_db(&db).unwrap();
        assert_eq!(labels.len(), 1);
        assert!(!labels[0].uuid.is_empty(), "uuid must be populated on read");
    }

    #[test]
    fn two_inserted_labels_get_distinct_uuids() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        db.insert_label("Evening").unwrap();
        let labels = list_labels_from_db(&db).unwrap();
        assert_eq!(labels.len(), 2);
        assert_ne!(labels[0].uuid, labels[1].uuid);
    }

    #[test]
    fn inserted_label_uuid_is_v4_shaped() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let uuid = &list_labels_from_db(&db).unwrap()[0].uuid;
        assert!(looks_like_uuid_v4(uuid.as_str()),
            "label uuid `{uuid}` doesn't match v4 shape");
    }
    // ── recompute_label re-links orphaned sessions ────────────────────

    #[test]
    fn session_arriving_before_label_gets_relinked_when_label_arrives() {
        // Out-of-order event delivery: a peer pushes label_insert and
        // session_insert in separate batches. Pull processes the
        // session batch first; recompute_session looks up the label
        // uuid and finds nothing (label_id = None — orphan). Later
        // the label batch arrives; recompute_label must re-link the
        // orphan sessions or they stay label-less forever even after
        // the label exists locally.
        let db = Database::open_in_memory().unwrap();
        let label_uuid = "550e8400-e29b-41d4-a716-446655440001";
        let session_uuid = "550e8400-e29b-41d4-a716-446655440002";

        // Step 1: session_insert arrives, label doesn't exist yet.
        let session_payload = serde_json::json!({
            "uuid": session_uuid,
            "start_iso": "2026-05-01T10:00:00",
            "duration_secs": 600,
            "label_uuid": label_uuid,
            "notes": null,
            "mode": "timer",
            "guided_file_uuid": null,
        }).to_string();
        db.apply_event(&Event {
            event_uuid: uuid::Uuid::new_v4().to_string(),
            lamport_ts: 5,
            device_id: "peer".to_string(),
            kind: "session_insert".to_string(),
            target_id: session_uuid.to_string(),
            payload: session_payload,
        }).unwrap();

        // Session exists but label_id is None — the orphan state.
        let sessions = crate::db::list_sessions_from_db(&db).unwrap();
        assert_eq!(sessions.len(), 1);
        assert!(
            sessions[0].1.label_id.is_none(),
            "session must be orphaned before label arrives"
        );

        // Step 2: label_insert arrives. Re-link must happen inside
        // recompute_label so the orphan resolves.
        let label_payload = serde_json::json!({
            "uuid": label_uuid,
            "name": "Focus",
        }).to_string();
        db.apply_event(&Event {
            event_uuid: uuid::Uuid::new_v4().to_string(),
            lamport_ts: 6,
            device_id: "peer".to_string(),
            kind: "label_insert".to_string(),
            target_id: label_uuid.to_string(),
            payload: label_payload,
        }).unwrap();

        let sessions = crate::db::list_sessions_from_db(&db).unwrap();
        let s = &sessions[0].1;
        assert!(s.label_id.is_some(), "session must be re-linked after label arrives");
        let labels = list_labels_from_db(&db).unwrap();
        let focus_id = labels.iter().find(|l| l.name == "Focus").unwrap().id;
        assert_eq!(s.label_id, Some(focus_id));
    }

    #[test]
    fn label_relink_only_targets_sessions_whose_latest_event_references_this_label() {
        // A session that was inserted with label_uuid=L1 and later
        // updated to label_uuid=L2 must stay linked to L2 when L1
        // arrives — the re-link query must check the LATEST event's
        // label_uuid, not just any event in history.
        let db = Database::open_in_memory().unwrap();
        let l1 = "550e8400-e29b-41d4-a716-44665544aaaa";
        let l2 = "550e8400-e29b-41d4-a716-44665544bbbb";
        let s = "550e8400-e29b-41d4-a716-44665544cccc";

        // session_insert references L1 at lamport 5
        db.apply_event(&Event {
            event_uuid: uuid::Uuid::new_v4().to_string(),
            lamport_ts: 5, device_id: "peer".to_string(),
            kind: "session_insert".to_string(),
            target_id: s.to_string(),
            payload: serde_json::json!({
                "uuid": s, "start_iso": "2026-05-01T10:00:00",
                "duration_secs": 600, "label_uuid": l1,
                "notes": null, "mode": "timer", "guided_file_uuid": null,
            }).to_string(),
        }).unwrap();
        // session_update points to L2 at lamport 7 (the latest)
        db.apply_event(&Event {
            event_uuid: uuid::Uuid::new_v4().to_string(),
            lamport_ts: 7, device_id: "peer".to_string(),
            kind: "session_update".to_string(),
            target_id: s.to_string(),
            payload: serde_json::json!({
                "uuid": s, "start_iso": "2026-05-01T10:00:00",
                "duration_secs": 600, "label_uuid": l2,
                "notes": null, "mode": "timer", "guided_file_uuid": null,
            }).to_string(),
        }).unwrap();
        // Now L2 arrives — should link the session.
        db.apply_event(&Event {
            event_uuid: uuid::Uuid::new_v4().to_string(),
            lamport_ts: 8, device_id: "peer".to_string(),
            kind: "label_insert".to_string(),
            target_id: l2.to_string(),
            payload: serde_json::json!({"uuid": l2, "name": "L2"}).to_string(),
        }).unwrap();
        let labels = list_labels_from_db(&db).unwrap();
        let l2_id = labels.iter().find(|l| l.name == "L2").unwrap().id;
        let session_label = crate::db::list_sessions_from_db(&db).unwrap()[0].1.label_id;
        assert_eq!(session_label, Some(l2_id), "linked to L2 (latest)");

        // L1 arrives — must NOT re-steal the session away from L2.
        db.apply_event(&Event {
            event_uuid: uuid::Uuid::new_v4().to_string(),
            lamport_ts: 9, device_id: "peer".to_string(),
            kind: "label_insert".to_string(),
            target_id: l1.to_string(),
            payload: serde_json::json!({"uuid": l1, "name": "L1"}).to_string(),
        }).unwrap();
        let session_label = crate::db::list_sessions_from_db(&db).unwrap()[0].1.label_id;
        assert_eq!(session_label, Some(l2_id),
            "session must remain on L2, not re-linked to L1 by the stale event");
    }

    // ── Label conflicts + merge (conflict dialog feature) ────────────────

    /// Materialise a real sync-style conflict: local label `name`,
    /// then a peer event inserting a different-uuid label with the
    /// same name.
    fn make_conflict(db: &Database, name: &str) -> (i64, i64, String) {
        // Fixed uuids: the larger one is the duplicate.
        let base_id = db.insert_label_with_uuid("00000000-1111-4222-8333-444455556666", name).unwrap();
        let peer_uuid = "aabbccdd-1111-4222-8333-444455556666";
        db.apply_event(&Event {
            event_uuid: "e-conflict-1".into(),
            lamport_ts: 900,
            device_id: "peer".into(),
            kind: "label_insert".into(),
            target_id: peer_uuid.into(),
            payload: format!(r#"{{"name":"{name}"}}"#),
        }).unwrap();
        let duplicate = crate::db::labels::list_labels_from_db(db)
            .unwrap()
            .into_iter()
            .find(|l| l.uuid.as_str() == peer_uuid)
            .expect("peer label materialised");
        (base_id, duplicate.id, peer_uuid.to_string())
    }

    #[test]
    fn conflict_listing_pairs_the_duplicate_with_its_base() {
        let db = Database::open_in_memory().unwrap();
        let (base_id, duplicate_id, uuid) = make_conflict(&db, "Gehmeditation");
        let conflicts = db.list_label_conflicts().unwrap();
        assert_eq!(conflicts.len(), 1);
        let c = &conflicts[0];
        assert_eq!(c.base_id, base_id);
        assert_eq!(c.base_name, "Gehmeditation");
        assert_eq!(c.duplicate_id, duplicate_id);
        assert_eq!(c.duplicate_uuid, uuid);
    }

    /// One session a day from 2026-07-01, each on the file label given.
    fn rows_on(labels: &[usize]) -> Vec<(Session, Option<usize>)> {
        labels.iter().enumerate()
            .map(|(day, &i)| (Session { start_iso: format!("2026-07-{:02}T08:00:00", day + 1), ..guided_session() }, Some(i)))
            .collect()
    }

    /// The expected `session_labels` of `rows_on`, one uuid a day.
    fn on_days(uuids: &[&str]) -> Vec<(String, String)> {
        uuids.iter().enumerate().map(|(day, u)| (format!("2026-07-{:02}T08:00:00", day + 1), u.to_string())).collect()
    }

    #[test]
    fn an_import_keeps_a_files_same_named_labels_apart_in_any_order() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label_with_uuid(SMALL, "Walking").unwrap();
        let labels = [("Walking".to_string(), Some(LabelUuid::new(LARGE))), ("Walking".to_string(), Some(LabelUuid::new(SMALL)))];
        let rows = rows_on(&[0, 1]);
        db.insert_imported(&labels, &rows).unwrap();
        assert_eq!(session_labels(&db), on_days(&[LARGE, SMALL]));
    }

    #[test]
    fn a_backups_conflict_name_comes_back_plain() {
        let db = Database::open_in_memory().unwrap();
        // A 26.11.x backup of a pair, as that release stored it.
        let labels = [("Walking".to_string(), Some(LabelUuid::new(SMALL))),
            ("Walking (conflict-99999999)".to_string(), Some(LabelUuid::new(LARGE)))];
        let rows = rows_on(&[0, 1]);
        db.insert_imported(&labels, &rows).unwrap();
        let names: Vec<String> = list_labels_from_db(&db).unwrap().into_iter().map(|l| l.name).collect();
        assert_eq!(names, ["Walking", "Walking"]);
        assert_eq!(session_labels(&db), on_days(&[SMALL, LARGE]));
        let sent: Vec<serde_json::Value> = db.pending_events().unwrap().into_iter()
            .filter(|(_, e)| e.kind == "label_insert").map(|(_, e)| event_payload(&e)["name"].clone()).collect();
        assert_eq!(sent, ["Walking", "Walking"]);
    }

    #[test]
    fn an_import_keeps_a_files_pair_apart_beside_a_local_namesake() {
        const OWN: &str = "55555555-0000-4000-8000-000000000005";
        let db = Database::open_in_memory().unwrap();
        db.insert_label_with_uuid(OWN, "Walking").unwrap();
        let labels = [("Walking".to_string(), Some(LabelUuid::new(LARGE))), ("Walking".to_string(), Some(LabelUuid::new(SMALL)))];
        let rows = rows_on(&[0, 1]);
        db.insert_imported(&labels, &rows).unwrap();
        // The pair's first joins the namesake here, the other keeps its own.
        assert_eq!(session_labels(&db), on_days(&[LARGE, OWN]));
    }

    #[test]
    fn an_import_without_an_id_joins_the_files_namesake() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label_with_uuid(SMALL, "Walking").unwrap();
        let labels = [("Walking".to_string(), Some(LabelUuid::new(SMALL))), ("Walking".to_string(), None)];
        let rows = rows_on(&[0, 1]);
        db.insert_imported(&labels, &rows).unwrap();
        assert_eq!(session_labels(&db), on_days(&[SMALL, SMALL]));
    }

    #[test]
    fn an_import_without_an_id_first_still_keeps_the_files_id() {
        let db = Database::open_in_memory().unwrap();
        let labels = [("walking".to_string(), None), ("Walking".to_string(), Some(LabelUuid::new(SMALL)))];
        let rows = rows_on(&[0, 1]);
        db.insert_imported(&labels, &rows).unwrap();
        assert_eq!(session_labels(&db), on_days(&[SMALL, SMALL]));
    }

    #[test]
    fn an_import_joins_a_label_renamed_to_its_name() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label_with_uuid(SMALL, "Walking").unwrap();
        // The file still knows SMALL as "Walk"; its "Walking" was deleted here.
        let labels = [("Walking".to_string(), Some(LabelUuid::new(LARGE))), ("Walk".to_string(), Some(LabelUuid::new(SMALL)))];
        let rows = rows_on(&[0]);
        db.insert_imported(&labels, &rows).unwrap();
        assert_eq!(session_labels(&db), on_days(&[SMALL]));
    }

    #[test]
    fn an_import_picks_the_same_of_two_same_named_labels() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_label_insert(LARGE, 1, "peer", "Walking")).unwrap();
        db.apply_event(&synth_label_insert(SMALL, 2, "peer", "Walking")).unwrap();
        let small_id = db.existing_rowid_by_uuid("labels", SMALL).unwrap().unwrap();
        let labels = [("walking".to_string(), Some(LabelUuid::new("77777777-0000-4000-8000-000000000007")))];
        assert_eq!(db.import_label_ids(&labels, [0].into_iter()).unwrap()[&0], small_id);
    }

    #[test]
    fn the_duplicate_of_a_same_named_pair_is_the_same_on_every_device() {
        let (a, b) = (Database::open_in_memory().unwrap(), Database::open_in_memory().unwrap());
        a.insert_label_with_uuid(LARGE, "walking").unwrap();
        b.insert_label_with_uuid(SMALL, "Walking").unwrap();
        exchange(&a, &b);
        for db in [&a, &b] {
            let conflicts = db.list_label_conflicts().unwrap();
            assert_eq!(conflicts.len(), 1);
            let small_id = db.existing_rowid_by_uuid("labels", SMALL).unwrap().unwrap();
            assert_eq!((conflicts[0].base_id, conflicts[0].base_name.as_str(), conflicts[0].duplicate_uuid.as_str()),
                (small_id, "Walking", LARGE));
        }
    }

    /// The name check folds ASCII only, so "Übung" and "übung" are two
    /// names one device may hold; no dialog says another device made one.
    #[test]
    fn names_that_differ_beyond_ascii_case_are_no_conflict() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Übung").unwrap();
        db.insert_label("übung").unwrap();
        assert!(db.list_label_conflicts().unwrap().is_empty());
    }

    #[test]
    fn three_same_named_labels_give_two_questions() {
        const MID: &str = "55555555-0000-4000-8000-000000000005";
        let db = Database::open_in_memory().unwrap();
        for (i, uuid) in [LARGE, MID, SMALL].into_iter().enumerate() {
            db.apply_event(&synth_label_insert(uuid, i as i64 + 1, "peer", "Walking")).unwrap();
        }
        let small_id = db.existing_rowid_by_uuid("labels", SMALL).unwrap().unwrap();
        let conflicts = db.list_label_conflicts().unwrap();
        let mut dups: Vec<&str> = conflicts.iter().map(|c| c.duplicate_uuid.as_str()).collect();
        dups.sort_unstable();
        assert_eq!(dups, [MID, LARGE]);
        assert!(conflicts.iter().all(|c| c.base_id == small_id));
        db.merge_labels(conflicts[0].duplicate_id, small_id).unwrap();
        assert_eq!(db.list_label_conflicts().unwrap().len(), 1);
        db.delete_label(conflicts[1].duplicate_id).unwrap();
        assert!(db.list_label_conflicts().unwrap().is_empty());
    }

    #[test]
    fn merge_retags_sessions_and_deletes_the_duplicate() {
        let db = Database::open_in_memory().unwrap();
        let (base_id, duplicate_id, _) = make_conflict(&db, "Gehmeditation");
        for i in 0..3 {
            let sid = db.insert_session(&Session {
                start_iso: format!("2026-07-0{}T08:00:00", i + 1),
                duration_secs: 600,
                label_id: Some(duplicate_id),
                notes: None,
                mode: SessionMode::Timer,
                uuid: crate::db::SessionUuid::new(""),
                guided_file_uuid: None,
                guided_file_name: None,
            }).unwrap();
            assert!(sid > 0);
        }
        let n = db.merge_labels(duplicate_id, base_id).unwrap();
        assert_eq!(n, 3);
        assert_eq!(label_session_count_from_db(&db, base_id).unwrap(), 3);
        assert_eq!(count_labels_from_db(&db).unwrap(), 1,
            "the duplicate is deleted after the merge");
        assert!(db.list_label_conflicts().unwrap().is_empty());
    }

    #[test]
    fn merge_is_evented_and_a_peer_converges() {
        let db = Database::open_in_memory().unwrap();
        let (base_id, duplicate_id, _) = make_conflict(&db, "Gehmeditation");
        let sid = db.insert_session(&Session {
            start_iso: "2026-07-01T08:00:00".into(),
            duration_secs: 600,
            label_id: Some(duplicate_id),
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        assert!(sid > 0);
        db.merge_labels(duplicate_id, base_id).unwrap();

        // Fresh peer replays db's full event log → same end state.
        let peer = Database::open_in_memory().unwrap();
        let events = db.all_events().unwrap();
        peer.replay_events(&events).unwrap();
        assert_eq!(count_labels_from_db(&peer).unwrap(), 1);
        let peer_base = crate::db::labels::list_labels_from_db(&peer)
            .unwrap()
            .into_iter()
            .find(|l| l.name == "Gehmeditation")
            .unwrap();
        assert_eq!(
            label_session_count_from_db(&peer, peer_base.id).unwrap(),
            1,
            "peer's session lands on the surviving label",
        );
        assert!(peer.list_label_conflicts().unwrap().is_empty());
    }

    #[test]
    fn dismissed_conflict_stops_appearing() {
        let db = Database::open_in_memory().unwrap();
        let (_, _, uuid) = make_conflict(&db, "Gehmeditation");
        assert_eq!(db.list_label_conflicts().unwrap().len(), 1);
        db.dismiss_label_conflict(&uuid).unwrap();
        assert!(db.list_label_conflicts().unwrap().is_empty());
        // Idempotent + doesn't grow the key.
        db.dismiss_label_conflict(&uuid).unwrap();
        let stored = db.get_sync_state("label_conflict_dismissed", "").unwrap();
        assert_eq!(stored, uuid);
    }

    const SMALL: &str = "11111111-0000-4000-8000-000000000001";
    const LARGE: &str = "99999999-0000-4000-8000-000000000009";

    /// A mode whose default label was merged away showed "(none, pick
    /// one)" and saved new sessions unlabelled.
    #[test]
    fn a_merge_moves_a_modes_default_label_to_the_kept_one() {
        let db = Database::open_in_memory().unwrap();
        let (base_id, duplicate_id, uuid) = make_conflict(&db, "Walking");
        crate::labels::persist_uuid_for_mode(&db, SessionMode::Guided, &uuid).unwrap();
        db.merge_labels(duplicate_id, base_id).unwrap();
        let base = list_labels_from_db(&db).unwrap().into_iter().find(|l| l.id == base_id).unwrap();
        assert_eq!(
            crate::labels::label_uuid_from_db(&db, SessionMode::Guided).as_deref(),
            Some(base.uuid.as_str()),
        );
    }

    #[test]
    fn a_merge_moves_presets_to_the_kept_label() {
        let db = Database::open_in_memory().unwrap();
        let (base_id, duplicate_id, uuid) = make_conflict(&db, "Walk");
        let preset = "a0000000-0000-4000-8000-00000000000a";
        // A field a newer version wrote stays as it is.
        let config = serde_json::json!({ "label": { "enabled": true, "uuid": uuid }, "future": 7 });
        db.insert_preset_with_uuid(preset, "Calm", SessionMode::Timer, true, &config.to_string()).unwrap();
        db.merge_labels(duplicate_id, base_id).unwrap();
        let base = list_labels_from_db(&db).unwrap().into_iter().find(|l| l.id == base_id).unwrap();
        let peer = Database::open_in_memory().unwrap();
        exchange(&db, &peer);
        for db in [&db, &peer] {
            let stored = crate::db::find_preset_by_uuid_from_db(db, preset).unwrap().unwrap();
            let stored: serde_json::Value = serde_json::from_str(&stored.config_json).unwrap();
            assert_eq!(stored["label"]["uuid"], base.uuid.as_str());
            assert_eq!(stored["future"], 7);
        }
    }

    /// Enter on the prefilled rename dialog sent the old name with a
    /// fresh time, undoing another device's rename.
    #[test]
    fn renaming_a_label_to_its_own_name_writes_nothing() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Yoga").unwrap().id;
        let before = db.pending_events().unwrap().len();
        db.update_label(id, "Yoga").unwrap();
        assert_eq!(db.pending_events().unwrap().len(), before);
        db.update_label(id, "yoga").unwrap();
        assert_eq!(db.pending_events().unwrap().len(), before + 1, "a case change still saves");
    }

    /// Laptop deletes a label while the phone renames it, later: the
    /// rename wins, and the label must come back with its sessions.
    #[test]
    fn a_label_renamed_elsewhere_while_deleted_here_keeps_its_sessions() {
        use crate::sync::{FakeWebDav, Sync};
        let server = FakeWebDav::new();
        let sync = |db: &Database| {
            Sync::new(db, &server, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        };
        let (laptop, phone) = (Database::open_in_memory().unwrap(), Database::open_in_memory().unwrap());
        let yoga = laptop.insert_label("Yoga").unwrap().id;
        laptop.insert_session(&Session {
            start_iso: "2026-10-10T08:00:00".into(),
            duration_secs: 600,
            label_id: Some(yoga),
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        sync(&laptop);
        sync(&phone);

        laptop.delete_label(yoga).unwrap();
        let on_phone = find_label_by_name_from_db(&phone, "Yoga").unwrap().unwrap();
        phone.insert_label("Later").unwrap();
        phone.update_label(on_phone, "Zen").unwrap();
        sync(&laptop);
        sync(&phone);
        sync(&laptop);

        let zen = find_label_by_name_from_db(&laptop, "Zen").unwrap().expect("the rename wins");
        let sessions = crate::db::list_sessions_from_db(&laptop).unwrap();
        assert_eq!(sessions[0].1.label_id, Some(zen));
    }
}
