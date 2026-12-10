//! First-launch bundled-row seeders. Each fn is gated on a settings
//! flag so a re-open doesn't resurrect deleted seed rows (a fresh
//! `*_insert` event with a newer Lamport ts would otherwise override
//! the user's delete on every synced peer). `seed_all_non_audio`
//! composes the platform-agnostic seed steps; `seed_bundled_bell_sounds`
//! seeds core's bell list at the paths each app gives.

use super::{BellSoundCategory, Phase, Database, DbError, Result};

impl Database {
    /// Seed the bundled bells once, each at the path `path_of` gives
    /// for its file (a GResource path on Linux, the extracted file on
    /// the phone).
    pub fn seed_bundled_bell_sounds(&self, path_of: impl Fn(&str) -> String) -> Result<()> {
        let paths: Vec<String> = crate::seeds::BUNDLED_BELL_SOUNDS.iter().map(|(.., file)| path_of(file)).collect();
        let rows: Vec<(&str, &str, &str, &str)> = crate::seeds::BUNDLED_BELL_SOUNDS
            .iter()
            .zip(&paths)
            .map(|((uuid, name, file), path)| (*uuid, *name, path.as_str(), crate::sound::import_target(std::path::Path::new(file)).1))
            .collect();
        self.seed_bell_sounds_with_paths(&rows)
    }

    /// Seed-once bell-sound rows: gated on `BELLS_SEEDED_KEY` so a
    /// repeat startup is a no-op; inserts each `(uuid, name,
    /// file_path, mime)` as a bundled General-category row (with its
    /// sync event), then sets the gate.
    pub fn seed_bell_sounds_with_paths(
        &self,
        rows: &[(&str, &str, &str, &str)],
    ) -> Result<()> {
        self.seed_once(crate::seeds::BELLS_SEEDED_KEY, "seed.bell_sounds", || {
            for (uuid, name, file_path, mime) in rows {
                self.insert_bell_sound_with_uuid(
                    uuid, name, file_path, true, mime, BellSoundCategory::General,
                )?;
            }
            Ok(rows.len())
        })
    }

    /// Seed the bundled Box Breath sounds once, also on an install
    /// that seeded the bells before they came.
    pub fn seed_bundled_breath_sounds(&self) -> Result<()> {
        self.seed_once(crate::seeds::BREATH_SOUNDS_SEEDED_KEY, "seed.breath_sounds", || {
            for (uuid, name, _) in crate::seeds::BUNDLED_BREATH_SOUNDS {
                self.insert_bell_sound_with_uuid(uuid, name, "", true, "audio/wav", BellSoundCategory::BoxBreath)?;
            }
            Ok(crate::seeds::BUNDLED_BREATH_SOUNDS.len())
        })
    }

    /// Seed all four rows once on first open. Idempotent — re-seeding
    /// after the rows exist is a no-op (INSERT OR IGNORE on the
    /// `phase` PK). Doesn't emit events: the rows hold default values
    /// only, so a peer that already has them seeded would see a
    /// pointless overwrite.
    pub fn seed_box_breath_phases(&self) -> Result<()> {
        // Seeded: a read, so a sync write elsewhere doesn't hold up the open.
        let missing = || {
            let have: i64 = self.conn.query_row("SELECT COUNT(*) FROM box_breath_phases", [], |r| r.get(0))?;
            Ok((have as usize != Phase::all().len()).then_some(()))
        };
        let mut new_rows = 0;
        self.write_if(missing, |_, ()| {
            new_rows = self.insert_box_breath_defaults()?;
            Ok(())
        })?;
        // Inside an open write the rows land with it, or not at all.
        if new_rows > 0 && self.outermost() {
            crate::diag::log("seed.box_breath_phases", &format!("rows={new_rows}"));
        }
        Ok(())
    }

    /// The four phase rows at their defaults, where missing (also after
    /// Wipe Local); returns the rows added.
    pub(super) fn insert_box_breath_defaults(&self) -> Result<usize> {
        Ok(self.conn
            .prepare_cached("INSERT OR IGNORE INTO box_breath_phases (phase) VALUES (?1), (?2), (?3), (?4)")?
            .execute(rusqlite::params_from_iter(Phase::all().iter().map(|p| p.as_db_str())))?)
    }

    /// Seed the two default labels ("Meditation", "Box-Breathing")
    /// with stable UUIDs, gated by the one-shot
    /// `default_labels_seeded` settings flag. Deleting a seed label
    /// must NOT resurrect it on the next open — a fresh
    /// `label_insert` with a newer lamport ts would override the
    /// user's deletion via sync. `DuplicateLabel` (the user already
    /// owns a label with the same name under a different UUID) is
    /// silently swallowed so we don't shadow user-managed rows.
    pub fn seed_default_labels(&self) -> Result<()> {
        self.seed_once(crate::seeds::LABELS_SEEDED_KEY, "seed.default_labels", || {
            for (uuid, name) in crate::seeds::DEFAULT_LABELS {
                match self.insert_label_with_uuid(uuid, name) {
                    Ok(_) | Err(DbError::DuplicateLabel(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(crate::seeds::DEFAULT_LABELS.len())
        })
    }

    /// Seed the five bundled vibration patterns (Pulse / Heartbeat
    /// / Wave / Ripple / Pyramid) under stable UUIDs, gated by the
    /// one-shot `bundled_vibration_patterns_seeded` settings flag.
    /// Same resurrect-bug guard as the labels seed.
    pub fn seed_bundled_vibration_patterns(&self) -> Result<()> {
        self.seed_once(crate::seeds::VIBRATION_PATTERNS_SEEDED_KEY, "seed.bundled_vibration_patterns", || {
            for &(uuid, name, duration_ms, intensities, chart_kind) in crate::seeds::BUNDLED_VIBRATION_PATTERNS {
                // The user's own pattern of that name stays (#247).
                match self.insert_vibration_pattern_with_uuid(uuid, name, duration_ms, intensities, chart_kind, true) {
                    Ok(_) | Err(DbError::DuplicateVibrationPattern(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(crate::seeds::BUNDLED_VIBRATION_PATTERNS.len())
        })
    }

    /// Seed the three bundled presets — one Timer ("Sitting") plus
    /// two Box-Breath patterns (4-4-4-4 and 4-7-8-0) — under stable
    /// UUIDs, all starred so they show in the home-screen chip list
    /// on first run. Mode-strict separation means the user always
    /// sees one of each kind regardless of which mode they start
    /// the app in. Same resurrect-bug guard via the
    /// `default_presets_seeded` one-shot flag; `DuplicatePreset`
    /// (user has a preset with the same name under a different UUID)
    /// is silently swallowed.
    pub fn seed_default_presets(&self) -> Result<()> {
        self.seed_once(crate::seeds::PRESETS_SEEDED_KEY, "seed.default_presets", || {
            let presets = crate::seeds::default_presets();
            let n = presets.len();
            for (uuid, name, mode, cfg) in presets {
                match self.insert_preset_with_uuid(uuid, name, mode, true, &cfg.to_json()) {
                    Ok(_) | Err(DbError::DuplicatePreset(_)) => {}
                    Err(e) => return Err(e),
                }
            }
            Ok(n)
        })
    }

    /// Run `seed` once per database: the `key` setting (synced) marks
    /// it done, so a seeded row the user deleted never comes back. The
    /// rows and the marker land together.
    fn seed_once(&self, key: &str, tag: &str, seed: impl FnOnce() -> Result<usize>) -> Result<()> {
        // Done: a read, so a sync write elsewhere doesn't hold up the open.
        let undone = || Ok((self.get_setting(key, "0")? != "1").then_some(()));
        let mut rows = 0;
        if self.write_if(undone, |_, ()| {
            rows = seed()?;
            self.set_setting(key, "1")
        })? && self.outermost()
        {
            // Inside an open write the rows land with it, or not at all.
            crate::diag::log(tag, &format!("rows={rows}"));
        }
        Ok(())
    }

    /// Every non-audio seed step, for tests: the apps run the same
    /// list one step at a time in `startup::open_for_app`.
    pub fn seed_all_non_audio(&self) -> Result<()> {
        NON_AUDIO_SEEDS.iter().try_for_each(|(_, seed)| seed(self))
    }
}

type SeedStep = fn(&Database) -> Result<()>;

/// The seed steps every app runs whatever its audio files, by name.
pub(crate) const NON_AUDIO_SEEDS: [(&str, SeedStep); 5] = [
    ("box_breath_phases", Database::seed_box_breath_phases),
    ("breath_sounds", Database::seed_bundled_breath_sounds),
    ("labels", Database::seed_default_labels),
    ("presets", Database::seed_default_presets),
    ("vibration_patterns", Database::seed_bundled_vibration_patterns),
];

#[cfg(test)]
mod tests {
    use crate::db::test_helpers::{events_of, unsent};
    use crate::db::{ChartKind, Database, SessionMode};
    use crate::preset_config::{PresetConfig, PresetTiming};
    use crate::seeds::{
        BUNDLED_BELL_UUID, BUNDLED_BOWL_UUID, BUNDLED_GONG_UUID,
        BUNDLED_PATTERN_HEARTBEAT_UUID, BUNDLED_PATTERN_PULSE_UUID,
        BUNDLED_PATTERN_PYRAMID_UUID, BUNDLED_PATTERN_RIPPLE_UUID,
        BUNDLED_PATTERN_WAVE_UUID, DEFAULT_BOX_BREATH_4444_UUID,
        DEFAULT_BOX_BREATH_4780_UUID, DEFAULT_BREATHING_LABEL_UUID,
        DEFAULT_LABELS, DEFAULT_SITTING_PRESET_UUID, DEFAULT_TIMER_LABEL_UUID,
    };

    /// Synthetic bell-sound seed list used by the tests that exercise
    /// `seed_bell_sounds_with_paths`: (uuid, name, file_path, mime)
    /// with made-up paths; the seeding under test doesn't read them.
    const TEST_BELL_SOUNDS: &[(&str, &str, &str, &str)] = &[
        (BUNDLED_BOWL_UUID, "Singing Bowl", "/test/bowl.ogg", "audio/ogg"),
        (BUNDLED_BELL_UUID, "Bell",         "/test/bell.ogg", "audio/ogg"),
        (BUNDLED_GONG_UUID, "Gong",         "/test/gong.ogg", "audio/ogg"),
    ];

    #[test]
    fn a_seeded_database_seeds_without_the_write_lock() {
        // Seeding runs at every start; once done it only reads, so a
        // sync write in progress doesn't hold up the app's open.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeded.db");
        let app = Database::open(&path).unwrap();
        app.seed_all_non_audio().unwrap();
        app.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
        let sync = Database::open(&path).unwrap();
        crate::db::test_helpers::sql(&sync, "BEGIN IMMEDIATE; INSERT INTO sync_state (key, value) VALUES ('busy', '1');");
        app.set_busy_timeout(std::time::Duration::ZERO).unwrap();
        app.seed_all_non_audio().expect("nothing to seed takes no lock");
        app.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).expect("nothing to seed takes no lock");
        crate::db::test_helpers::sql(&sync, "COMMIT;");
    }

    #[test]
    fn a_seed_that_fails_leaves_no_done_marker() {
        // The seed's rows and its done marker land together: a failure
        // halfway leaves nothing, so the next start seeds it whole.
        let db = Database::open_in_memory().unwrap();
        crate::db::test_helpers::sql(&db,
            "CREATE TEMP TRIGGER full BEFORE INSERT ON bell_sounds WHEN NEW.name = 'Gong'
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;");
        assert!(db.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).is_err());
        assert!(db.list_bell_sounds().unwrap().is_empty());
        assert_eq!(db.get_setting(crate::seeds::BELLS_SEEDED_KEY, "0").unwrap(), "0");
        assert_eq!(unsent(&db), 0);
    }

    #[test]
    fn an_existing_install_gets_the_breath_sounds_once() {
        // What the last release seeded.
        let db = Database::open_in_memory().unwrap();
        db.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
        for (_, seed) in super::NON_AUDIO_SEEDS.iter().filter(|(name, _)| *name != "breath_sounds") {
            seed(&db).unwrap();
        }
        let before = unsent(&db);
        db.seed_all_non_audio().unwrap();
        db.seed_all_non_audio().unwrap();
        let breath: Vec<(String, bool)> = db.list_bell_sounds_for_slot(Some(crate::bell_volume::BellSlot::BoxBreathCue(crate::db::Phase::In))).unwrap()
            .into_iter().map(|s| (s.name, s.is_bundled)).collect();
        let want: Vec<(String, bool)> = ["Air", "Ocean", "Whisper", "Wind", "Natural"].iter().map(|n| ((*n).to_string(), true)).collect();
        assert_eq!(breath, want);
        assert_eq!(unsent(&db), before + 6, "an insert each and the done marker, for other devices");
    }

    /// An upgrade from before the pattern seed with the user's own
    /// "pulse": the seed failed at every start and none of the five
    /// patterns came (#247).
    #[test]
    fn bundled_patterns_seed_beside_a_users_pattern_of_the_same_name() {
        let db = Database::open_in_memory().unwrap();
        let mine = db.insert_vibration_pattern("pulse", 700, &[0.2, 0.4], ChartKind::Bar, false).unwrap();
        db.seed_bundled_vibration_patterns().expect("seeds");
        let names: Vec<String> = crate::db::list_vibration_patterns_from_db(&db).unwrap().into_iter().map(|p| p.name).collect();
        for name in ["Heartbeat", "Wave", "Ripple", "Pyramid", "pulse"] {
            assert!(names.contains(&name.to_string()), "{name} in {names:?}");
        }
        assert_eq!(names.len(), 5, "no second Pulse");
        let kept = crate::db::find_vibration_pattern_by_uuid_from_db(&db, &mine).unwrap().unwrap();
        assert_eq!((kept.name.as_str(), kept.duration_ms), ("pulse", 700), "the user's pattern stays");
        let before = unsent(&db);
        db.seed_bundled_vibration_patterns().unwrap();
        assert_eq!(unsent(&db), before, "seeded once");
    }

    // ── Default labels ─────────────────────────────────────────────────

    const KANSHO: &str = crate::seeds::BUNDLED_KANSHO_UUID;

    #[test]
    fn the_bundled_kansho_bell_drops_its_macron_once() {
        // A Linux database seeded before both apps said "Kansho".
        let db = Database::open_in_memory().unwrap();
        db.seed_bell_sounds_with_paths(&[(KANSHO, "Kanshō", "kansho.ogg", "audio/ogg")]).unwrap();
        db.conn.execute("UPDATE bell_sounds SET name = 'Kanshō'", []).unwrap();
        db.set_sync_state(crate::db::events::LAST_APPLIED_EVENT_ID_KEY, "0").unwrap();
        let before = crate::db::test_helpers::unsent(&db);
        let crate::db::Database { conn, .. } = db;
        let db = Database::init(conn).unwrap();
        let name = |db: &Database| db.list_bell_sounds().unwrap()[0].name.clone();
        assert_eq!(name(&db), "Kansho");
        assert_eq!(crate::db::test_helpers::unsent(&db), before, "nothing is sent");
        let phone = Database::open_in_memory().unwrap();
        crate::db::test_helpers::exchange(&db, &phone);
        assert_eq!(name(&phone), "Kansho");
    }

    #[test]
    fn a_kansho_bell_without_events_drops_its_macron_too() {
        // Wipe Local keeps bundled rows and drops their events.
        let db = Database::open_in_memory().unwrap();
        db.seed_bell_sounds_with_paths(&[(KANSHO, "Kansho", "kansho.ogg", "audio/ogg")]).unwrap();
        db.conn.execute_batch("DELETE FROM events; UPDATE bell_sounds SET name = 'Kanshō';").unwrap();
        let crate::db::Database { conn, .. } = db;
        let db = Database::init(conn).unwrap();
        assert_eq!(db.list_bell_sounds().unwrap()[0].name, "Kansho");
        assert_eq!(crate::db::test_helpers::unsent(&db), 0);
    }

    #[test]
    fn typing_kansho_with_its_macron_sends_nothing() {
        let db = Database::open_in_memory().unwrap();
        db.seed_bell_sounds_with_paths(&[(KANSHO, "Kansho", "kansho.ogg", "audio/ogg")]).unwrap();
        let before = crate::db::test_helpers::unsent(&db);
        db.rename_bell_sound(KANSHO, "Kanshō").unwrap();
        assert_eq!(crate::db::test_helpers::unsent(&db), before);
        assert_eq!(db.list_bell_sounds().unwrap()[0].name, "Kansho");
    }

    #[test]
    fn a_user_name_on_the_kansho_bell_stays() {
        let db = Database::open_in_memory().unwrap();
        db.seed_bell_sounds_with_paths(&[(KANSHO, "Kanshō", "kansho.ogg", "audio/ogg")]).unwrap();
        db.rename_bell_sound(KANSHO, "Temple").unwrap();
        db.set_sync_state(crate::db::events::LAST_APPLIED_EVENT_ID_KEY, "0").unwrap();
        let crate::db::Database { conn, .. } = db;
        let db = Database::init(conn).unwrap();
        assert_eq!(db.list_bell_sounds().unwrap()[0].name, "Temple");
    }

    #[test]
    fn seed_default_labels_creates_each_default_under_its_stable_uuid() {
        let db = Database::open_in_memory().unwrap();
        db.seed_default_labels().unwrap();
        let labels = crate::db::list_labels_from_db(&db).unwrap();
        assert!(
            labels.iter().any(|l| l.uuid == DEFAULT_TIMER_LABEL_UUID
                && l.name == "Meditation"),
            "Meditation default seeded under stable uuid",
        );
        assert!(
            labels.iter().any(|l| l.uuid == DEFAULT_BREATHING_LABEL_UUID
                && l.name == "Box-Breathing"),
            "Box-Breathing default seeded under stable uuid",
        );
    }

    #[test]
    fn seed_default_labels_twice_is_idempotent() {
        let db = Database::open_in_memory().unwrap();
        db.seed_default_labels().unwrap();
        db.seed_default_labels().unwrap();
        let labels = crate::db::list_labels_from_db(&db).unwrap();
        assert_eq!(
            labels.iter().filter(|l| l.uuid == DEFAULT_TIMER_LABEL_UUID).count(),
            1,
            "second seed must not duplicate the Meditation row",
        );
        assert_eq!(
            labels.iter().filter(|l| l.uuid == DEFAULT_BREATHING_LABEL_UUID).count(),
            1,
            "second seed must not duplicate the Box-Breathing row",
        );
    }

    #[test]
    fn deleted_default_label_stays_deleted_after_reopen() {
        // The LABELS_SEEDED_KEY gate prevents re-seeding on subsequent
        // opens. Without it, a user who deleted a seeded label would
        // see it resurrect every launch — and the re-insert would
        // tombstone-override the user's delete on every synced peer.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds_labels.db");
        {
            let db = Database::open(&path).unwrap();
            db.seed_default_labels().unwrap();
            let labels = crate::db::list_labels_from_db(&db).unwrap();
            let meditation = labels.iter()
                .find(|l| l.uuid == DEFAULT_TIMER_LABEL_UUID)
                .expect("Meditation seeded on first open");
            db.delete_label(meditation.id).unwrap();
        }
        let db2 = Database::open(&path).unwrap();
        db2.seed_default_labels().unwrap();
        let labels2 = crate::db::list_labels_from_db(&db2).unwrap();
        assert!(
            !labels2.iter().any(|l| l.uuid == DEFAULT_TIMER_LABEL_UUID),
            "deleted seed label must stay deleted across reopen",
        );
    }

    // ── Default presets ────────────────────────────────────────────────

    #[test]
    fn seed_default_presets_creates_three_starred_rows_with_stable_uuids() {
        let db = Database::open_in_memory().unwrap();
        db.seed_default_presets().unwrap();
        let presets = crate::db::list_presets_from_db(&db).unwrap();
        assert_eq!(presets.len(), 3);
        assert!(presets.iter().all(|p| p.is_starred),
            "all bundled presets ship starred");
        assert!(presets.iter().any(|p| p.uuid == DEFAULT_SITTING_PRESET_UUID
            && p.name == "Sitting" && p.mode == SessionMode::Timer));
        assert!(presets.iter().any(|p| p.uuid == DEFAULT_BOX_BREATH_4444_UUID
            && p.name == "Box Breath 4-4-4-4" && p.mode == SessionMode::BoxBreath));
        assert!(presets.iter().any(|p| p.uuid == DEFAULT_BOX_BREATH_4780_UUID
            && p.name == "Box Breath 4-7-8-0" && p.mode == SessionMode::BoxBreath));
    }

    #[test]
    fn seeded_preset_config_json_round_trips_through_preset_config_schema() {
        // Each seeded preset's config_json must parse back into a
        // PresetConfig and the timing-variant has to agree with the
        // column-level mode — drift would break the Setup view's
        // apply path (and silently for any new build that adds a
        // shape).
        let db = Database::open_in_memory().unwrap();
        db.seed_default_presets().unwrap();
        for p in crate::db::list_presets_from_db(&db).unwrap() {
            let cfg = PresetConfig::from_json(&p.config_json)
                .unwrap_or_else(|e| panic!(
                    "preset '{}' config_json must round-trip: {e} — json={}",
                    p.name, p.config_json,
                ));
            match (&p.mode, &cfg.timing) {
                (SessionMode::Timer, PresetTiming::Timer { .. }) => {},
                (SessionMode::BoxBreath, PresetTiming::BoxBreath { .. }) => {},
                _ => panic!("preset '{}' column mode {:?} disagrees with timing variant",
                    p.name, p.mode),
            }
        }
    }

    #[test]
    fn seed_default_presets_twice_is_idempotent() {
        let db = Database::open_in_memory().unwrap();
        db.seed_default_presets().unwrap();
        db.seed_default_presets().unwrap();
        assert_eq!(crate::db::list_presets_from_db(&db).unwrap().len(), 3,
            "second seed must not duplicate rows");
    }

    #[test]
    fn deleted_default_preset_stays_deleted_after_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds_presets.db");
        {
            let db = Database::open(&path).unwrap();
            db.seed_default_presets().unwrap();
            db.delete_preset(DEFAULT_SITTING_PRESET_UUID).unwrap();
        }
        let db2 = Database::open(&path).unwrap();
        db2.seed_default_presets().unwrap();
        let presets = crate::db::list_presets_from_db(&db2).unwrap();
        assert!(
            !presets.iter().any(|p| p.uuid == DEFAULT_SITTING_PRESET_UUID),
            "deleted seed preset must stay deleted across reopen",
        );
        assert_eq!(presets.len(), 2, "the other two seeds remain");
    }

    // ── Bundled vibration patterns ─────────────────────────────────────

    #[test]
    fn seed_bundled_vibration_patterns_inserts_each_pattern_with_expected_shape() {
        let db = Database::open_in_memory().unwrap();
        db.seed_bundled_vibration_patterns().unwrap();
        let mut rows = crate::db::list_vibration_patterns_from_db(&db).unwrap();
        // Stable order — sort by uuid so the assertion doesn't depend
        // on the seed-list ordering.
        rows.sort_by(|a, b| a.uuid.cmp(&b.uuid));
        let expected = [
            (BUNDLED_PATTERN_PULSE_UUID,     "Pulse",     400u32,  ChartKind::Line, 3),
            (BUNDLED_PATTERN_HEARTBEAT_UUID, "Heartbeat", 1500u32, ChartKind::Line, 6),
            (BUNDLED_PATTERN_WAVE_UUID,      "Wave",      2000u32, ChartKind::Line, 7),
            (BUNDLED_PATTERN_RIPPLE_UUID,    "Ripple",    2500u32, ChartKind::Line, 6),
            (BUNDLED_PATTERN_PYRAMID_UUID,   "Pyramid",   3000u32, ChartKind::Bar,  5),
        ];
        let mut expected_sorted: Vec<_> = expected.into_iter().collect();
        expected_sorted.sort_by(|a, b| a.0.cmp(b.0));
        assert_eq!(rows.len(), expected_sorted.len());
        for (row, (uuid, name, dur, kind, n)) in rows.iter().zip(expected_sorted.iter()) {
            assert_eq!(row.uuid, *uuid);
            assert_eq!(row.name, *name);
            assert_eq!(row.duration_ms, *dur);
            assert_eq!(row.chart_kind, *kind);
            assert_eq!(row.intensities.len(), *n,
                "{name} should have {n} intensity samples");
            assert!(row.is_bundled, "{name} must be flagged as bundled");
        }
    }

    #[test]
    fn seed_bundled_vibration_patterns_twice_is_idempotent() {
        let db = Database::open_in_memory().unwrap();
        db.seed_bundled_vibration_patterns().unwrap();
        db.seed_bundled_vibration_patterns().unwrap();
        assert_eq!(crate::db::list_vibration_patterns_from_db(&db).unwrap().len(), 5,
            "second seed must not duplicate rows");
    }

    #[test]
    fn deleted_bundled_vibration_pattern_stays_deleted_after_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds_vibration.db");
        {
            let db = Database::open(&path).unwrap();
            db.seed_bundled_vibration_patterns().unwrap();
            db.delete_vibration_pattern(BUNDLED_PATTERN_PULSE_UUID).unwrap();
        }
        let db2 = Database::open(&path).unwrap();
        db2.seed_bundled_vibration_patterns().unwrap();
        let rows = crate::db::list_vibration_patterns_from_db(&db2).unwrap();
        assert!(
            !rows.iter().any(|p| p.uuid == BUNDLED_PATTERN_PULSE_UUID),
            "deleted bundled pattern must stay deleted across reopen",
        );
    }

    // ── Bell sounds (seed list lives shell-side; tests use synthetic data) ──

    #[test]
    fn seed_bell_sounds_with_paths_creates_one_row_per_tuple() {
        let db = Database::open_in_memory().unwrap();
        db.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
        let sounds = db.list_bell_sounds().unwrap();
        assert_eq!(sounds.len(), TEST_BELL_SOUNDS.len());
        assert!(sounds.iter().all(|s| s.is_bundled),
            "every row inserted via the seed helper is flagged bundled");
        assert!(sounds.iter().any(|s| s.uuid == BUNDLED_BOWL_UUID));
        assert!(sounds.iter().any(|s| s.uuid == BUNDLED_BELL_UUID));
        assert!(sounds.iter().any(|s| s.uuid == BUNDLED_GONG_UUID));
    }

    #[test]
    fn seed_bell_sounds_with_paths_twice_is_idempotent() {
        let db = Database::open_in_memory().unwrap();
        db.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
        db.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
        assert_eq!(db.list_bell_sounds().unwrap().len(), TEST_BELL_SOUNDS.len(),
            "second seed must not duplicate rows");
    }

    #[test]
    fn deleted_seeded_bell_sound_stays_deleted_after_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds_bell_sounds.db");
        {
            let db = Database::open(&path).unwrap();
            db.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
            db.delete_bell_sound(BUNDLED_BOWL_UUID).unwrap();
        }
        let db2 = Database::open(&path).unwrap();
        db2.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
        let sounds = db2.list_bell_sounds().unwrap();
        assert!(
            !sounds.iter().any(|s| s.uuid == BUNDLED_BOWL_UUID),
            "deleted seed bell sound must stay deleted across reopen",
        );
    }

    // ── Cross-entity invariants ────────────────────────────────────────

    #[test]
    fn seed_bell_sounds_emits_one_insert_event_per_row_and_none_on_re_seed() {
        // Every seeded bell-sound row must produce exactly one
        // bell_sound_insert in the event log so peers materialise the
        // same set on first sync. A re-seed on a device that's
        // already done it must NOT emit additional events — peers
        // don't need a redundant insert.
        let db = Database::open_in_memory().unwrap();
        db.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
        let after_first: Vec<_> = events_of(&db)
            .into_iter()
            .filter(|e| e.kind == "bell_sound_insert")
            .collect();
        assert_eq!(after_first.len(), TEST_BELL_SOUNDS.len());

        db.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
        let after_second: Vec<_> = events_of(&db)
            .into_iter()
            .filter(|e| e.kind == "bell_sound_insert")
            .collect();
        assert_eq!(
            after_second.len(),
            TEST_BELL_SOUNDS.len(),
            "no extra events on re-seed",
        );
    }

    #[test]
    fn second_open_emits_no_seed_events() {
        // Belt-and-braces sync test: even if every per-entity seed gate
        // is doing its job, a vanilla second `open()` followed by the
        // seed calls on a previously-seeded DB must not append
        // bell_sound_insert / label_insert / preset_insert events —
        // those would propagate to peers and look like the local user
        // just re-created the rows.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("seeds_second_open.db");
        {
            let db = Database::open(&path).unwrap();
            db.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
            db.seed_all_non_audio().unwrap();
        }
        let db2 = Database::open(&path).unwrap();
        db2.seed_bell_sounds_with_paths(TEST_BELL_SOUNDS).unwrap();
        db2.seed_all_non_audio().unwrap();
        let pending = events_of(&db2);
        let bell_count = pending.iter()
            .filter(|e| e.kind == "bell_sound_insert").count();
        let label_count = pending.iter()
            .filter(|e| e.kind == "label_insert").count();
        let preset_count = pending.iter()
            .filter(|e| e.kind == "preset_insert").count();
        assert_eq!(bell_count, TEST_BELL_SOUNDS.len() + 5,
            "no extra bell_sound_insert events on reopen (the bells and the five breath sounds)");
        assert_eq!(label_count, DEFAULT_LABELS.len(),
            "no extra label_insert events on reopen");
        assert_eq!(preset_count, 3,
            "no extra preset_insert events on reopen");
    }
}
