//! `bell_sounds` table — bundled + user-imported audio file library
//! shared across Starting / Interval / End bells (General category)
//! and Box-Breath per-phase cues (BoxBreath category).

use rusqlite::params;

use super::events::EventKind;
use super::synced_row::{known, SyncedRow};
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
    /// A bundled breath sound, made at its phase's length: the
    /// choosers note that it lasts as long as the phase.
    pub fn lasts_its_phase(&self) -> bool {
        crate::seeds::breath_style(self.uuid.as_str()).is_some()
    }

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

impl SyncedRow for BellSound {
    const TABLE: &'static str = "bell_sounds";
    const COLUMNS: &'static str = COLUMNS;
    const INSERT: EventKind = EventKind::BellSoundInsert;
    const UPDATE: EventKind = EventKind::BellSoundUpdate;
    const DELETE: EventKind = EventKind::BellSoundDelete;
    const DUPLICATE: Option<fn(String) -> DbError> = Some(DbError::DuplicateBellSound);
    fn from_row(row: &rusqlite::Row) -> rusqlite::Result<Self> {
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
    fn from_payload(uuid: &str, v: &serde_json::Value) -> Result<Self> {
        Ok(BellSound {
            id: 0,
            uuid: uuid.into(),
            name: bundled_name(uuid, v["name"].as_str().unwrap_or_default()).to_owned(),
            file_path: v["file_path"].as_str().unwrap_or_default().to_owned(),
            is_bundled: v["is_bundled"].as_bool().unwrap_or(false),
            mime_type: v["mime_type"].as_str().unwrap_or("audio/wav").to_owned(),
            // Payloads from before categories carry none.
            category: known(v, "category", BellSoundCategory::General, BellSoundCategory::from_db_str)?,
            created_iso: v["created_iso"].as_str().unwrap_or_default().to_owned(),
        })
    }
    fn uuid(&self) -> &str {
        self.uuid.as_str()
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn payload(&self) -> serde_json::Value {
        serde_json::json!({
            "uuid": self.uuid,
            "name": self.name,
            "file_path": self.file_path,
            "is_bundled": self.is_bundled,
            "mime_type": self.mime_type,
            "category": self.category.as_db_str(),
            "created_iso": self.created_iso,
        })
    }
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
    super::synced_row::is_name_taken(db, BellSound::TABLE, name, except_uuid)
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
        let old = "SELECT 1 FROM bell_sounds WHERE uuid = ?1 AND name = ?2";
        let unrebuilt = || self.query_one(old, params![crate::seeds::BUNDLED_KANSHO_UUID, OLD_KANSHO], |_| Ok(()));
        self.write_if(unrebuilt, |_, ()| {
            self.conn.execute(
                "UPDATE bell_sounds SET name = ?2 WHERE uuid = ?1 AND name = ?3",
                params![crate::seeds::BUNDLED_KANSHO_UUID, KANSHO, OLD_KANSHO],
            )?;
            Ok(())
        })
        .map(drop)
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
        // The name is checked under the write lock, so a sync can't slip it in between.
        self.insert_row(&sound, true)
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
        self.insert_row(&new_sound(uuid_str, name, file_path, is_bundled, mime_type, category), false)
    }

    /// Rename a bell sound. The only mutable property is `name`;
    /// file_path / is_bundled / mime_type are fixed at insert time.
    /// Unknown uuids are silent no-ops AND emit no event (mirrors
    /// the labels rename pattern). The event payload carries every
    /// field of the row so a peer that's missed the insert can still
    /// materialise from this rename alone.
    pub fn rename_bell_sound(&self, uuid_str: &str, name: &str) -> Result<()> {
        let name = crate::naming::clean(name)?;
        self.edit_row(uuid_str, |s: &mut BellSound| s.name = bundled_name(uuid_str, name).to_string()).map(drop)
    }

    /// See `delete_synced_row`. The UI keeps bundled rows from being
    /// deleted; the database does not.
    pub fn delete_bell_sound(&self, uuid_str: &str) -> Result<()> {
        self.delete::<BellSound>(uuid_str)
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
        self.query_rows(
            &format!("SELECT {COLUMNS} FROM bell_sounds ORDER BY is_bundled ASC, created_iso ASC, uuid ASC"),
            [],
            BellSound::from_row,
        )
    }

    /// The sounds a slot's chooser lists (`BellSlot::fits`; `None`: an
    /// interval bell), in the same order.
    pub fn list_bell_sounds_for_slot(&self, slot: Option<crate::bell_volume::BellSlot>) -> Result<Vec<BellSound>> {
        let mut sounds = self.list_bell_sounds()?;
        sounds.retain(|s| crate::bell_volume::BellSlot::fits(slot, s));
        Ok(sounds)
    }

    /// The bell sound with `uuid`, by its key: playing a bell reads one row.
    pub fn find_bell_sound(&self, uuid: &str) -> Result<Option<BellSound>> {
        self.find(uuid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{test_helpers::{events_of, unsent, synth_event}, Event};

    fn synth_bell_sound_insert(uuid: &str, lamport_ts: i64, device: &str, name: &str) -> Event {
        Event {
            event_uuid: format!("bs-insert-{uuid}-{lamport_ts}-{device}"),
            ..synth_event("bell_sound_insert", uuid, lamport_ts, device, serde_json::json!({
                "uuid": uuid,
                "name": name,
                "file_path": format!("/path/{name}.wav"),
                "is_bundled": false,
                "mime_type": "audio/wav",
                "created_iso": "2026-05-03T00:00:00Z",
            }))
        }
    }

    fn synth_bell_sound_delete(uuid: &str, lamport_ts: i64, device: &str) -> Event {
        Event {
            event_uuid: format!("bs-del-{uuid}-{lamport_ts}-{device}"),
            ..synth_event("bell_sound_delete", uuid, lamport_ts, device, serde_json::json!({ "uuid": uuid }))
        }
    }

    #[test]
    fn each_audio_type_is_stored_under_its_extension() {
        for (mime, ext) in [
            ("audio/ogg", "ogg"), ("audio/mpeg", "mp3"), ("audio/opus", "opus"),
            ("audio/flac", "flac"), ("audio/mp4", "m4a"), ("audio/wav", "wav"), ("audio/x-unknown", "wav"),
        ] {
            let sound = new_sound("", "", "", false, mime, BellSoundCategory::General);
            assert_eq!(sound.extension(), ext, "{mime}");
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
        let inserts: Vec<_> = events_of(&db)
            .into_iter()
            .filter(|e| e.kind == "bell_sound_insert")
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
    fn each_phase_lists_the_sounds_that_fit_it() {
        use crate::bell_volume::BellSlot;
        use crate::db::Phase;
        let db = Database::open_in_memory().unwrap();
        db.seed_bundled_bell_sounds(|f| f.to_string()).unwrap();
        db.seed_bundled_breath_sounds().unwrap();
        db.import_bell_sound("b-1", "Mine", "/x/mine.ogg", "audio/ogg", BellSoundCategory::BoxBreath).unwrap();
        let names = |slot| -> Vec<String> { db.list_bell_sounds_for_slot(Some(slot)).unwrap().into_iter().map(|s| s.name).collect() };
        let breath = ["Mine", "Air", "Ocean", "Whisper", "Wind", "Natural"];
        assert_eq!(names(BellSlot::BoxBreathCue(Phase::In)), breath);
        assert_eq!(names(BellSlot::BoxBreathCue(Phase::Out)), breath);
        assert_eq!(names(BellSlot::BoxBreathCue(Phase::HoldIn)), ["Mine", "Woodblock"]);
        assert_eq!(names(BellSlot::BoxBreathCue(Phase::HoldOut)), ["Mine", "Woodblock"]);
        assert_eq!(names(BellSlot::Starting).len(), 11, "the bells, without breath sounds or phase files");
        assert_eq!(db.list_bell_sounds_for_slot(None).unwrap().len(), 11, "an interval bell lists the bells too");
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
        let events = events_of(&db);
        let inserts: Vec<_> = events
            .iter()
            .filter(|e| e.kind == "bell_sound_insert")
            .collect();
        assert_eq!(inserts.len(), 1);
        let payload: serde_json::Value = serde_json::from_str(&inserts[0].payload).unwrap();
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
        let updates: Vec<_> = events_of(&db)
            .into_iter()
            .filter(|e| e.kind == "bell_sound_update")
            .collect();
        assert_eq!(updates.len(), 1);
        let payload: serde_json::Value = serde_json::from_str(&updates[0].payload).unwrap();
        assert_eq!(payload["name"], "Singing Bowl");
        assert_eq!(payload["uuid"], uuid.into_string());
        assert_eq!(payload["file_path"], "/p/bowl.wav");
        assert_eq!(payload["is_bundled"], true);
        assert_eq!(payload["mime_type"], "audio/wav");
    }

    #[test]
    fn rename_bell_sound_unknown_uuid_is_silent_noop() {
        let db = Database::open_in_memory().unwrap();
        db.rename_bell_sound("non-existent", "Bowl").unwrap();
        let updates: Vec<_> = events_of(&db)
            .into_iter()
            .filter(|e| e.kind == "bell_sound_update")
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
        let deletes: Vec<_> = events_of(&db)
            .into_iter()
            .filter(|e| e.kind == "bell_sound_delete")
            .collect();
        assert_eq!(deletes.len(), 1);
        assert_eq!(deletes[0].target_id, uuid);
    }

    #[test]
    fn delete_bell_sound_unknown_uuid_is_silent_noop() {
        let db = Database::open_in_memory().unwrap();
        db.delete_bell_sound("non-existent").unwrap();
        let deletes: Vec<_> = events_of(&db)
            .into_iter()
            .filter(|e| e.kind == "bell_sound_delete")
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

        let events: Vec<Event> = events_of(&dev_a).into_iter()
            .filter(|e| e.kind.starts_with("bell_sound_"))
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
        let before = unsent(&db);
        db.rename_bell_sound(uuid, "Gong").unwrap();
        assert_eq!(unsent(&db), before);
    }
}
