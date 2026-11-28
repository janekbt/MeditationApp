//! `bell_sounds` table — bundled + user-imported audio file library
//! shared across Starting / Interval / End bells (General category)
//! and Box-Breath per-phase cues (BoxBreath category).

use rusqlite::params;

use super::events::EventKind;
use super::{Database, DbError, Result};

/// Bundled and user-imported audio files for cue playback. Categories
/// are mutually exclusive — no row sits in both — and the chooser
/// filters by the category its caller passes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BellSound {
    pub id: i64,
    pub uuid: super::BellSoundUuid,
    pub name: String,
    pub file_path: String,
    pub is_bundled: bool,
    pub mime_type: String,
    pub category: BellSoundCategory,
    pub created_iso: String,
}

/// Usage-context partition for the `bell_sounds` library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BellSoundCategory {
    /// Bells, gongs, chimes — Starting / Interval / End bells.
    General,
    /// Voice cues / soft phase markers — Box Breath per-phase chooser.
    BoxBreath,
}

impl BellSoundCategory {
    pub fn as_db_str(self) -> &'static str {
        match self {
            BellSoundCategory::General   => "general",
            BellSoundCategory::BoxBreath => "box_breath",
        }
    }
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "general"    => Some(BellSoundCategory::General),
            "box_breath" => Some(BellSoundCategory::BoxBreath),
            _            => None,
        }
    }
}

impl BellSound {
    /// File extension corresponding to `mime_type`. Used by both the
    /// shell (canonical local-audio path) and the orchestrator
    /// (remote PUT/GET path). Falls back to "wav" for any mime not
    /// in the small known set — matches the import code's default.
    pub fn extension(&self) -> &'static str {
        match self.mime_type.as_str() {
            "audio/ogg" => "ogg",
            "audio/mpeg" => "mp3",
            "audio/opus" => "opus",
            "audio/flac" => "flac",
            "audio/mp4" => "m4a",
            _ => "wav",
        }
    }
}

const COLUMNS: &str = "id, uuid, name, file_path, is_bundled, mime_type, category, created_iso";

fn from_row(row: &rusqlite::Row) -> rusqlite::Result<BellSound> {
    let category: String = row.get(6)?;
    Ok(BellSound {
        id: row.get(0)?,
        uuid: row.get(1)?,
        name: row.get(2)?,
        file_path: row.get(3)?,
        is_bundled: row.get::<_, i64>(4)? != 0,
        mime_type: row.get(5)?,
        category: BellSoundCategory::from_db_str(&category)
            .expect("bell_sounds.category violates CHECK constraint"),
        created_iso: row.get(7)?,
    })
}

const OLD_KANSHO: &str = "Kanshō";
const KANSHO: &str = "Kansho";

/// The name a bell is stored under. Linux once seeded the bundled
/// Kansho bell as "Kanshō"; both apps say "Kansho" (the phone's font
/// lacks the macron). Mapped where rows are built, on every device
/// alike, so no event is sent that could undo a peer's rename.
fn bundled_name<'a>(uuid: &str, name: &'a str) -> &'a str {
    if uuid == crate::seeds::BUNDLED_KANSHO_UUID && name == OLD_KANSHO { KANSHO } else { name }
}

/// True iff a bell sound other than `except_uuid` uses `name`,
/// ignoring case, in either category.
pub fn is_bell_sound_name_taken_from_db(db: &Database, name: &str, except_uuid: &str) -> Result<bool> {
    Ok(db.conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM bell_sounds WHERE name = ?1 COLLATE NOCASE AND uuid != ?2)",
        params![name, except_uuid],
        |row| row.get(0),
    )?)
}

/// A new row, stamped now.
fn new_sound(uuid: &str, name: &str, file_path: &str, is_bundled: bool, mime_type: &str, category: BellSoundCategory) -> BellSound {
    BellSound {
        id: 0,
        uuid: uuid.into(),
        name: name.to_string(),
        file_path: file_path.to_string(),
        is_bundled,
        mime_type: mime_type.to_string(),
        category,
        created_iso: chrono::Utc::now().to_rfc3339(),
    }
}

impl Database {
    /// A bundled Kansho row with no event behind it (Wipe Local keeps
    /// bundled rows and drops their events) is never rebuilt; it gets
    /// the same name here, without an event.
    pub(super) fn rename_unrebuilt_kansho(&self) -> Result<()> {
        self.conn.execute(
            "UPDATE bell_sounds SET name = ?2 WHERE uuid = ?1 AND name = ?3",
            params![crate::seeds::BUNDLED_KANSHO_UUID, KANSHO, OLD_KANSHO],
        )?;
        Ok(())
    }

    /// Insert a bell-sound row with a fresh UUID. Used by custom-file
    /// imports (B.5). Returns the AUTOINCREMENT rowid; emits a
    /// `bell_sound_insert` event.
    pub fn insert_bell_sound(
        &self,
        name: &str,
        file_path: &str,
        is_bundled: bool,
        mime_type: &str,
        category: BellSoundCategory,
    ) -> Result<i64> {
        self.insert_bell_sound_with_uuid(
            &super::mint_uuid(),
            name,
            file_path,
            is_bundled,
            mime_type,
            category,
        )
    }

    /// The user imports a custom sound under `name`.
    pub fn import_bell_sound(
        &self,
        uuid_str: &str,
        name: &str,
        file_path: &str,
        mime_type: &str,
        category: BellSoundCategory,
    ) -> Result<i64> {
        let sound = new_sound(uuid_str, crate::naming::clean(name)?, file_path, false, mime_type, category);
        self.insert_bell_sound_at(&sound, true)
    }

    /// Insert with a caller-supplied UUID. Idempotent on uuid: a re-
    /// run with the same id skips the insert AND emits no event so a
    /// peer doesn't get a redundant duplicate-insert. Returns the
    /// existing rowid in that case. Used by the bundled-seed path
    /// where every device must end up with the same UUID per file.
    pub fn insert_bell_sound_with_uuid(
        &self,
        uuid_str: &str,
        name: &str,
        file_path: &str,
        is_bundled: bool,
        mime_type: &str,
        category: BellSoundCategory,
    ) -> Result<i64> {
        self.insert_bell_sound_at(&new_sound(uuid_str, name, file_path, is_bundled, mime_type, category), false)
    }

    /// The insert; `refuse_taken` checks the name under the write lock,
    /// so a sync can't slip the same name in between.
    fn insert_bell_sound_at(&self, sound: &BellSound, refuse_taken: bool) -> Result<i64> {
        let tx = self.tx()?;
        if refuse_taken && is_bell_sound_name_taken_from_db(self, &sound.name, sound.uuid.as_str())? {
            return Err(DbError::DuplicateBellSound(sound.name.clone()));
        }
        let rowid = self.insert_new_in("bell_sounds", sound.uuid.as_str(), || {
            self.write_bell_sound_in(&tx, EventKind::BellSoundInsert, sound)
        })?;
        tx.commit()?;
        Ok(rowid)
    }

    /// Record `sound` as `kind` and store it the way a peer stores it
    /// from the event.
    fn write_bell_sound_in(&self, tx: &super::Tx<'_>, kind: EventKind, sound: &BellSound) -> Result<()> {
        self.emit_and_rebuild_in(tx, kind, sound.uuid.as_str(), serde_json::json!({
            "uuid": sound.uuid,
            "name": sound.name,
            "file_path": sound.file_path,
            "is_bundled": sound.is_bundled,
            "mime_type": sound.mime_type,
            "category": sound.category.as_db_str(),
            "created_iso": sound.created_iso,
        }))
    }

    /// Rename a bell sound. The only mutable property is `name`;
    /// file_path / is_bundled / mime_type are fixed at insert time.
    /// Unknown uuids are silent no-ops AND emit no event (mirrors
    /// the labels rename pattern). The event payload carries every
    /// field of the row so a peer that's missed the insert can still
    /// materialise from this rename alone.
    pub fn rename_bell_sound(&self, uuid_str: &str, name: &str) -> Result<()> {
        let name = crate::naming::clean(name)?;
        let Some(stored) = self.find_bell_sound(uuid_str)? else {
            return Ok(());
        };
        let sound = BellSound { name: bundled_name(uuid_str, name).to_string(), ..stored.clone() };
        // Unchanged: a fresh event would undo a rename another device
        // made in the meantime.
        if sound == stored { return Ok(()); }
        let tx = self.tx()?;
        if is_bell_sound_name_taken_from_db(self, &sound.name, uuid_str)? {
            return Err(DbError::DuplicateBellSound(sound.name));
        }
        self.write_bell_sound_in(&tx, EventKind::BellSoundUpdate, &sound)?;
        tx.commit()?;
        Ok(())
    }

    /// See `delete_synced_row`. The UI keeps bundled rows from being
    /// deleted; the database does not.
    pub fn delete_bell_sound(&self, uuid_str: &str) -> Result<()> {
        self.delete_synced_row("bell_sounds", uuid_str, EventKind::BellSoundDelete).map(drop)
    }

    /// Delete a custom bell sound and then its audio in `sounds_dir`;
    /// a delete that fails keeps the file.
    pub fn delete_bell_sound_with_files(&self, uuid_str: &str, sounds_dir: &std::path::Path) -> Result<()> {
        self.delete_bell_sound(uuid_str)?;
        crate::audio_files::remove_sound_files(sounds_dir, uuid_str);
        Ok(())
    }

    /// Every bell sound: custom imports first (the chooser puts them
    /// right under "Choose your own"), then the bundled set, each in
    /// creation order, which syncs, so every device lists them alike.
    pub fn list_bell_sounds(&self) -> Result<Vec<BellSound>> {
        self.query_bell_sounds(None)
    }

    /// Same as `list_bell_sounds`, but filters to a single category.
    /// The chooser passes the category implied by its caller — bell
    /// rows pass General, Box Breath phase rows pass BoxBreath — so
    /// the user only sees sounds tailored to the slot they're filling.
    pub fn list_bell_sounds_for_category(&self, category: BellSoundCategory) -> Result<Vec<BellSound>> {
        self.query_bell_sounds(Some(category))
    }

    fn query_bell_sounds(&self, category: Option<BellSoundCategory>) -> Result<Vec<BellSound>> {
        self.query_rows(
            &format!("SELECT {COLUMNS} FROM bell_sounds WHERE ?1 IS NULL OR category = ?1
                      ORDER BY is_bundled ASC, created_iso ASC, uuid ASC"),
            params![category.map(BellSoundCategory::as_db_str)],
            from_row,
        )
    }

    /// The bell sound with `uuid`, by its key: playing a bell reads one row.
    pub fn find_bell_sound(&self, uuid: &str) -> Result<Option<BellSound>> {
        self.query_one(&format!("SELECT {COLUMNS} FROM bell_sounds WHERE uuid = ?1"), params![uuid], from_row)
    }

    /// Recompute the `bell_sounds` row for `sound_uuid` from the events
    /// table. Same precedence rules as labels / interval_bells:
    /// tombstone wins on tie, else the highest-(lamport, device_id)
    /// mutate event drives the row's values. Update events carry every
    /// field plus created_iso so they self-suffice if the corresponding
    /// insert event hasn't arrived yet.
    pub(super) fn recompute_bell_sound(&self, sound_uuid: &str) -> Result<()> {
        let Some(v) = self.winning_mutate(
            sound_uuid,
            [EventKind::BellSoundInsert, EventKind::BellSoundUpdate],
            EventKind::BellSoundDelete,
        )? else {
            self.delete_row("bell_sounds", sound_uuid)?;
            return Ok(());
        };
        {
            let name = bundled_name(sound_uuid, v["name"].as_str().unwrap_or_default());
            let file_path = v["file_path"].as_str().unwrap_or_default();
            let is_bundled = v["is_bundled"].as_bool().unwrap_or(false);
            let mime_type = v["mime_type"].as_str().unwrap_or("audio/wav");
            // Old payloads (pre-categories) won't carry this field;
            // default to 'general' so peer rows materialise into the
            // bell context they came from.
            let category = v["category"].as_str().unwrap_or("general");
            let created_iso = v["created_iso"].as_str().unwrap_or_default();
            self.conn.execute(
                "INSERT INTO bell_sounds
                    (uuid, name, file_path, is_bundled, mime_type, category, created_iso)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
                 ON CONFLICT(uuid) DO UPDATE SET
                    name        = excluded.name,
                    file_path   = excluded.file_path,
                    is_bundled  = excluded.is_bundled,
                    mime_type   = excluded.mime_type,
                    category    = excluded.category,
                    created_iso = excluded.created_iso",
                params![
                    sound_uuid,
                    name,
                    file_path,
                    i64::from(is_bundled),
                    mime_type,
                    category,
                    created_iso,
                ],
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Event;

    fn synth_bell_sound_insert(uuid: &str, lamport_ts: i64, device: &str, name: &str) -> Event {
        Event {
            event_uuid: format!("bs-insert-{uuid}-{lamport_ts}-{device}"),
            lamport_ts,
            device_id: device.to_string(),
            kind: "bell_sound_insert".to_string(),
            target_id: uuid.to_string(),
            payload: serde_json::json!({
                "uuid": uuid,
                "name": name,
                "file_path": format!("/path/{name}.wav"),
                "is_bundled": false,
                "mime_type": "audio/wav",
                "created_iso": "2026-05-03T00:00:00Z",
            }).to_string(),
        }
    }

    fn synth_bell_sound_delete(uuid: &str, lamport_ts: i64, device: &str) -> Event {
        Event {
            event_uuid: format!("bs-del-{uuid}-{lamport_ts}-{device}"),
            lamport_ts,
            device_id: device.to_string(),
            kind: "bell_sound_delete".to_string(),
            target_id: uuid.to_string(),
            payload: serde_json::json!({ "uuid": uuid }).to_string(),
        }
    }

    fn name_of(db: &Database, uuid: &str) -> String {
        db.find_bell_sound(uuid).unwrap().unwrap().name
    }

    #[test]
    fn a_deleted_sound_takes_its_file_only_when_the_delete_worked() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("t.db");
        let db = Database::open(&path).unwrap();
        let file = dir.path().join("b-1.wav");
        std::fs::write(&file, b"RIFF").unwrap();
        db.import_bell_sound("b-1", "Chime", "/x/b-1.wav", "audio/wav", BellSoundCategory::General).unwrap();

        let sync = Database::open(&path).unwrap();
        crate::db::test_helpers::sql(&sync, "BEGIN IMMEDIATE; INSERT INTO sync_state (key, value) VALUES ('busy', '1');");
        db.set_busy_timeout(std::time::Duration::ZERO).unwrap();
        assert!(db.delete_bell_sound_with_files("b-1", dir.path()).is_err());
        assert!(file.exists(), "a failed delete keeps the audio");
        crate::db::test_helpers::sql(&sync, "COMMIT;");

        db.delete_bell_sound_with_files("b-1", dir.path()).unwrap();
        assert!(db.find_bell_sound("b-1").unwrap().is_none());
        assert!(!file.exists());
    }

    #[test]
    fn a_bell_sound_cannot_take_a_used_name() {
        let db = Database::open_in_memory().unwrap();
        db.import_bell_sound("b-1", "Kansho", "/x/k.wav", "audio/wav", BellSoundCategory::General).unwrap();
        // One name set over both categories.
        let err = db.import_bell_sound("b-2", "kansho", "/x/k2.wav", "audio/wav", BellSoundCategory::BoxBreath).unwrap_err();
        assert!(matches!(err, DbError::DuplicateBellSound(_)) && err.is_name_taken(), "{err:?}");
        assert!(db.find_bell_sound("b-2").unwrap().is_none());

        db.import_bell_sound("b-3", "Gong", "/x/g.wav", "audio/wav", BellSoundCategory::BoxBreath).unwrap();
        let err = db.rename_bell_sound("b-3", "KANSHO").unwrap_err();
        assert!(matches!(err, DbError::DuplicateBellSound(_)), "{err:?}");
        assert_eq!(name_of(&db, "b-3"), "Gong");

        assert!(is_bell_sound_name_taken_from_db(&db, "kansho", "").unwrap());
        assert!(!is_bell_sound_name_taken_from_db(&db, "kansho", "b-1").unwrap());
        assert!(!is_bell_sound_name_taken_from_db(&db, "Temple", "").unwrap());
    }

    #[test]
    fn bell_sounds_that_already_share_a_name_keep_working() {
        let db = Database::open_in_memory().unwrap();
        // A user sound holds a bundled name before the seed runs (an
        // upgrade): the seed inserts by uuid and never trips the check.
        db.import_bell_sound("user", "Kansho", "/x/k.wav", "audio/wav", BellSoundCategory::General).unwrap();
        let kansho = crate::seeds::BUNDLED_KANSHO_UUID;
        db.seed_bell_sounds_with_paths(&[(kansho, "Kansho", "res:///kansho.ogg", "audio/ogg")]).unwrap();
        let twins: Vec<_> = db.list_bell_sounds().unwrap().into_iter().filter(|b| b.name == "Kansho").collect();
        assert_eq!(twins.len(), 2);

        // Its own name is no clash; the twin holds the name in other case.
        db.rename_bell_sound("user", "Kansho").unwrap();
        db.rename_bell_sound(kansho, "Kansho").unwrap();
        assert!(matches!(db.rename_bell_sound("user", "kansho"), Err(DbError::DuplicateBellSound(_))));
        assert_eq!(name_of(&db, "user"), "Kansho");

        db.rename_bell_sound("user", "Temple").unwrap();
        assert_eq!(name_of(&db, "user"), "Temple");
        assert_eq!(name_of(&db, kansho), "Kansho");
    }

    #[test]
    fn insert_bell_sound_inserts_a_row_with_uuid_and_returns_rowid() {
        let db = Database::open_in_memory().unwrap();
        let rowid = db
            .insert_bell_sound(
                "Tibetan Bowl",
                "/io/github/janekbt/Meditate/sounds/bowl.wav",
                true,
                "audio/wav",
                BellSoundCategory::General,
            )
            .unwrap();
        assert!(rowid > 0);
        let sounds = db.list_bell_sounds().unwrap();
        assert_eq!(sounds.len(), 1);
        let s = &sounds[0];
        assert_eq!(s.id, rowid);
        assert!(!s.uuid.is_empty());
        assert_eq!(s.name, "Tibetan Bowl");
        assert_eq!(s.file_path, "/io/github/janekbt/Meditate/sounds/bowl.wav");
        assert!(s.is_bundled);
        assert_eq!(s.mime_type, "audio/wav");
        assert_eq!(s.category, BellSoundCategory::General);
        assert!(!s.created_iso.is_empty());
    }

    #[test]
    fn insert_bell_sound_with_explicit_uuid_uses_it() {
        let db = Database::open_in_memory().unwrap();
        let fixed = "11111111-2222-3333-4444-555555555555";
        let rowid = db
            .insert_bell_sound_with_uuid(
                fixed,
                "Bundled bowl",
                "/io/github/janekbt/Meditate/sounds/bowl.wav",
                true,
                "audio/wav",
                BellSoundCategory::General,
            )
            .unwrap();
        assert!(rowid > 0);
        let s = &db.list_bell_sounds().unwrap()[0];
        assert_eq!(s.uuid, fixed);
    }

    #[test]
    fn insert_bell_sound_with_existing_uuid_is_silent_noop() {
        let db = Database::open_in_memory().unwrap();
        let fixed = "22222222-2222-3333-4444-555555555555";
        let r1 = db.insert_bell_sound_with_uuid(
            fixed, "Bowl", "/path/bowl.wav", true, "audio/wav",
            BellSoundCategory::General,
        ).unwrap();
        let r2 = db.insert_bell_sound_with_uuid(
            fixed, "Bowl", "/path/bowl.wav", true, "audio/wav",
            BellSoundCategory::General,
        ).unwrap();
        assert_eq!(r1, r2);
        assert_eq!(db.list_bell_sounds().unwrap().len(), 1);
        let inserts: Vec<_> = db.pending_events().unwrap()
            .into_iter()
            .filter(|(_, e)| e.kind == "bell_sound_insert")
            .collect();
        assert_eq!(inserts.len(), 1);
    }

    #[test]
    fn bell_sound_category_round_trips_through_db_str() {
        for c in [BellSoundCategory::General, BellSoundCategory::BoxBreath] {
            assert_eq!(BellSoundCategory::from_db_str(c.as_db_str()), Some(c));
        }
        assert_eq!(BellSoundCategory::from_db_str("typo"), None);
    }

    #[test]
    fn bell_sounds_category_check_constraint_rejects_unknown_value() {
        let db = Database::open_in_memory().unwrap();
        let bad = db.conn.execute(
            "INSERT INTO bell_sounds
                (uuid, name, file_path, is_bundled, mime_type, category, created_iso)
             VALUES ('u', 'n', '/p', 0, 'audio/wav', 'spiral', 'now')",
            [],
        );
        assert!(bad.is_err());
    }

    #[test]
    fn list_bell_sounds_for_category_filters_by_category() {
        let db = Database::open_in_memory().unwrap();
        db.insert_bell_sound("Bowl", "/p/bowl.wav", true, "audio/wav", BellSoundCategory::General).unwrap();
        db.insert_bell_sound("Inhale", "/p/inhale.ogg", false, "audio/ogg", BellSoundCategory::BoxBreath).unwrap();
        db.insert_bell_sound("Hold", "/p/hold.ogg", false, "audio/ogg", BellSoundCategory::BoxBreath).unwrap();

        let general = db.list_bell_sounds_for_category(BellSoundCategory::General).unwrap();
        assert_eq!(general.len(), 1);
        assert_eq!(general[0].name, "Bowl");

        let box_breath = db.list_bell_sounds_for_category(BellSoundCategory::BoxBreath).unwrap();
        assert_eq!(box_breath.len(), 2);
        let names: Vec<&str> = box_breath.iter().map(|s| s.name.as_str()).collect();
        assert!(names.contains(&"Inhale"));
        assert!(names.contains(&"Hold"));
    }

    #[test]
    fn list_bell_sounds_unfiltered_returns_every_category() {
        let db = Database::open_in_memory().unwrap();
        db.insert_bell_sound("Bowl", "/p/bowl.wav", true, "audio/wav", BellSoundCategory::General).unwrap();
        db.insert_bell_sound("Inhale", "/p/inhale.ogg", false, "audio/ogg", BellSoundCategory::BoxBreath).unwrap();
        assert_eq!(db.list_bell_sounds().unwrap().len(), 2);
    }

    #[test]
    fn insert_bell_sound_emits_a_bell_sound_insert_event() {
        let db = Database::open_in_memory().unwrap();
        db.insert_bell_sound("Zen Bell", "/path/zen.wav", true, "audio/wav", BellSoundCategory::General).unwrap();
        let events = db.pending_events().unwrap();
        let inserts: Vec<_> = events
            .iter()
            .filter(|(_, e)| e.kind == "bell_sound_insert")
            .collect();
        assert_eq!(inserts.len(), 1);
        let payload: serde_json::Value = serde_json::from_str(&inserts[0].1.payload).unwrap();
        assert_eq!(payload["name"], "Zen Bell");
        assert_eq!(payload["file_path"], "/path/zen.wav");
        assert_eq!(payload["is_bundled"], true);
        assert_eq!(payload["mime_type"], "audio/wav");
        assert!(payload["uuid"].is_string());
        assert!(payload["created_iso"].is_string());
    }

    #[test]
    fn list_bell_sounds_returns_custom_rows_before_bundled() {
        let db = Database::open_in_memory().unwrap();
        db.insert_bell_sound("A", "/p/a.wav", true, "audio/wav", BellSoundCategory::General).unwrap();
        db.insert_bell_sound("B", "/p/b.wav", false, "audio/wav", BellSoundCategory::General).unwrap();
        db.insert_bell_sound("C", "/p/c.wav", true, "audio/wav", BellSoundCategory::General).unwrap();
        db.insert_bell_sound("D", "/p/d.wav", false, "audio/wav", BellSoundCategory::General).unwrap();
        let s = db.list_bell_sounds().unwrap();
        let names: Vec<_> = s.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, vec!["B", "D", "A", "C"]);
    }

    #[test]
    fn list_bell_sounds_returns_empty_when_none_inserted() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.list_bell_sounds().unwrap().is_empty());
    }

    #[test]
    fn rename_bell_sound_changes_name_and_emits_update_event() {
        let db = Database::open_in_memory().unwrap();
        db.insert_bell_sound("Bowl", "/p/bowl.wav", true, "audio/wav", BellSoundCategory::General).unwrap();
        let uuid = db.list_bell_sounds().unwrap()[0].uuid.clone();
        db.rename_bell_sound(uuid.as_str(), "Singing Bowl").unwrap();
        assert_eq!(db.list_bell_sounds().unwrap()[0].name, "Singing Bowl");
        let updates: Vec<_> = db.pending_events().unwrap()
            .into_iter()
            .filter(|(_, e)| e.kind == "bell_sound_update")
            .collect();
        assert_eq!(updates.len(), 1);
        let payload: serde_json::Value = serde_json::from_str(&updates[0].1.payload).unwrap();
        assert_eq!(payload["name"], "Singing Bowl");
        assert_eq!(payload["uuid"], uuid.0);
        assert_eq!(payload["file_path"], "/p/bowl.wav");
        assert_eq!(payload["is_bundled"], true);
        assert_eq!(payload["mime_type"], "audio/wav");
    }

    #[test]
    fn rename_bell_sound_unknown_uuid_is_silent_noop() {
        let db = Database::open_in_memory().unwrap();
        db.rename_bell_sound("non-existent", "Bowl").unwrap();
        let updates: Vec<_> = db.pending_events().unwrap()
            .into_iter()
            .filter(|(_, e)| e.kind == "bell_sound_update")
            .collect();
        assert!(updates.is_empty());
    }

    #[test]
    fn delete_bell_sound_removes_the_row_and_emits_tombstone() {
        let db = Database::open_in_memory().unwrap();
        db.insert_bell_sound("Bowl", "/p/bowl.wav", false, "audio/wav", BellSoundCategory::General).unwrap();
        let uuid = db.list_bell_sounds().unwrap()[0].uuid.clone();
        db.delete_bell_sound(uuid.as_str()).unwrap();
        assert!(db.list_bell_sounds().unwrap().is_empty());
        let deletes: Vec<_> = db.pending_events().unwrap()
            .into_iter()
            .filter(|(_, e)| e.kind == "bell_sound_delete")
            .collect();
        assert_eq!(deletes.len(), 1);
        assert_eq!(deletes[0].1.target_id, uuid);
    }

    #[test]
    fn delete_bell_sound_unknown_uuid_is_silent_noop() {
        let db = Database::open_in_memory().unwrap();
        db.delete_bell_sound("non-existent").unwrap();
        let deletes: Vec<_> = db.pending_events().unwrap()
            .into_iter()
            .filter(|(_, e)| e.kind == "bell_sound_delete")
            .collect();
        assert!(deletes.is_empty());
    }

    #[test]
    fn apply_event_bell_sound_insert_creates_the_row() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_bell_sound_insert("bs-1", 5, "dev-A", "Bowl")).unwrap();
        let s = &db.list_bell_sounds().unwrap()[0];
        assert_eq!(s.uuid, "bs-1");
        assert_eq!(s.name, "Bowl");
        assert_eq!(s.file_path, "/path/Bowl.wav");
    }

    #[test]
    fn apply_event_bell_sound_delete_removes_the_row() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_bell_sound_insert("bs-1", 5, "dev-A", "Bowl")).unwrap();
        db.apply_event(&synth_bell_sound_delete("bs-1", 6, "dev-A")).unwrap();
        assert!(db.list_bell_sounds().unwrap().is_empty());
    }

    #[test]
    fn apply_event_bell_sound_tombstone_resists_lower_lamport_insert() {
        let db = Database::open_in_memory().unwrap();
        db.apply_event(&synth_bell_sound_delete("bs-1", 10, "dev-A")).unwrap();
        db.apply_event(&synth_bell_sound_insert("bs-1", 5, "dev-A", "Bowl")).unwrap();
        assert!(db.list_bell_sounds().unwrap().is_empty());
    }

    #[test]
    fn apply_event_bell_sound_replay_round_trip_across_peers() {
        let dev_a = Database::open_in_memory().unwrap();
        dev_a.insert_bell_sound("Bowl", "/p/bowl.wav", true, "audio/wav", BellSoundCategory::General).unwrap();
        let uuid = dev_a.list_bell_sounds().unwrap()[0].uuid.clone();
        dev_a.rename_bell_sound(uuid.as_str(), "Singing Bowl").unwrap();

        let events: Vec<Event> = dev_a.pending_events().unwrap()
            .into_iter()
            .filter(|(_, e)| e.kind.starts_with("bell_sound_"))
            .map(|(_, e)| e)
            .collect();

        let dev_b = Database::open_in_memory().unwrap();
        dev_b.replay_events(&events).unwrap();
        let sounds = dev_b.list_bell_sounds().unwrap();
        assert_eq!(sounds.len(), 1);
        assert_eq!(sounds[0].uuid, uuid);
        assert_eq!(sounds[0].name, "Singing Bowl");
        assert!(sounds[0].is_bundled);
        assert_eq!(sounds[0].file_path, "/p/bowl.wav");
    }

    #[test]
    fn renaming_a_sound_to_its_own_name_writes_nothing() {
        let db = Database::open_in_memory().unwrap();
        let uuid = "11111111-0000-4000-8000-000000000001";
        db.insert_bell_sound_with_uuid(uuid, "Gong", "/p/g.ogg", false, "audio/ogg", BellSoundCategory::General).unwrap();
        let before = db.pending_events().unwrap().len();
        db.rename_bell_sound(uuid, "Gong").unwrap();
        assert_eq!(db.pending_events().unwrap().len(), before);
    }
}
