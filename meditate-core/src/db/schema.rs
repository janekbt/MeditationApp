//! Version sentinels + the SQL schema string applied at DB init.

use crate::seeds::{BUNDLED_BOWL_UUID, BUNDLED_PATTERN_PULSE_UUID};

/// On-disk schema version. Bumped when the SQL in `SCHEMA` changes in
/// a way that an older build cannot read safely. A DB whose
/// `PRAGMA user_version` exceeds this constant is rejected at open
/// time to prevent a downgrade from silently corrupting forward-only
/// data.
pub(crate) const SCHEMA_VERSION: u32 = 1;

/// Cache materialization version. Bumped when `apply_event_record_only`
/// learns a new event kind it previously recorded-but-skipped, or
/// changes the cache columns a kind materialises. On open, if the
/// stored value is less than this constant, the target of every
/// event in the log is rebuilt once so historical events for
/// newly-understood kinds land in the cache. Stored in `sync_state`
/// (local-only) rather than `settings` (event-sourced) so peers don't
/// see each other's cache progress as something to sync.
pub(crate) const CACHE_SCHEMA_VERSION: u32 = 2;

/// Columns added after a release, as (table, column, definition).
/// `CREATE TABLE IF NOT EXISTS` leaves an existing table alone, so
/// `add_missing_columns` adds these to databases created by an older
/// build. Only additive, defaulted columns belong here: the release
/// that created the database can still open and write it, so
/// `SCHEMA_VERSION` stays put and going back stays possible. Data an
/// older release kept only in the events is filled by the start-up
/// rebuild (`rebuild_events_from_older_builds`).
const ADDED_COLUMNS: &[(&str, &str, &str)] = &[
    ("interval_bells", "volume_pct", "INTEGER NOT NULL DEFAULT 50"),
    ("box_breath_phases", "volume_pct", "INTEGER NOT NULL DEFAULT 50"),
    // Bell times in seconds, each with the unit it was set in. NULL on
    // rows from before them: those read from minutes and jitter_pct.
    ("interval_bells", "secs", "INTEGER"),
    ("interval_bells", "secs_unit", "TEXT"),
    ("interval_bells", "jitter_secs", "INTEGER"),
    ("interval_bells", "jitter_unit", "TEXT"),
    ("interval_bells", "step_secs", "INTEGER"),
    ("interval_bells", "step_unit", "TEXT"),
    // A starred local file's place in Starred Files, a key from the
    // order-key scheme (`order_key.rs`). Local only; NULL: after every
    // keyed row, by name.
    ("local_guided_files", "star_key", "TEXT"),
    // Where the phone opens a local file (an Android document id), from
    // the last walk. Local only; NULL on Linux and on rows the last
    // release scanned, until the next walk.
    ("local_guided_files", "doc_id", "TEXT"),
    // A peer's name the older release received is still in its event;
    // the start-up rebuild of what an older build applied restores it.
    ("sessions", "guided_file_name", "TEXT"),
];

/// Add any `ADDED_COLUMNS` the database lacks. Idempotent.
pub(super) fn add_missing_columns(conn: &rusqlite::Connection) -> rusqlite::Result<()> {
    let mut stmt = conn.prepare("SELECT m.name, p.name FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type = 'table'")?;
    let columns: std::collections::HashSet<(String, String)> =
        stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?.collect::<rusqlite::Result<_>>()?;
    for (table, column, definition) in ADDED_COLUMNS {
        if !columns.contains(&(table.to_string(), column.to_string())) {
            conn.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {definition};"))?;
        }
    }
    Ok(())
}

/// `sync_state` key holding the device-local cache schema version.
pub(crate) const CACHE_SCHEMA_VERSION_KEY: &str = "cache_schema_version";

// The named kinds' columns. A name is unique only when typed here
// (refused as taken); two devices may sync two of one name.
const LABELS: &str = "
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        name TEXT NOT NULL COLLATE NOCASE,
        uuid TEXT NOT NULL UNIQUE";
const PRESETS: &str = "
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        uuid        TEXT NOT NULL UNIQUE,
        name        TEXT NOT NULL COLLATE NOCASE,
        mode        TEXT NOT NULL CHECK (mode IN ('timer', 'box_breath', 'guided')),
        is_starred  INTEGER NOT NULL DEFAULT 0,
        config_json TEXT NOT NULL,
        created_iso TEXT NOT NULL,
        updated_iso TEXT NOT NULL";
const GUIDED_FILES: &str = "
        id            INTEGER PRIMARY KEY AUTOINCREMENT,
        uuid          TEXT NOT NULL UNIQUE,
        name          TEXT NOT NULL COLLATE NOCASE,
        file_path     TEXT NOT NULL,
        duration_secs INTEGER NOT NULL,
        is_starred    INTEGER NOT NULL DEFAULT 0,
        created_iso   TEXT NOT NULL,
        updated_iso   TEXT NOT NULL";
const VIBRATION_PATTERNS: &str = "
        id               INTEGER PRIMARY KEY AUTOINCREMENT,
        uuid             TEXT NOT NULL UNIQUE,
        name             TEXT NOT NULL COLLATE NOCASE,
        duration_ms      INTEGER NOT NULL,
        intensities_json TEXT NOT NULL,
        chart_kind       TEXT NOT NULL DEFAULT 'line'
                         CHECK (chart_kind IN ('line', 'bar')),
        is_bundled       INTEGER NOT NULL DEFAULT 0,
        created_iso      TEXT NOT NULL,
        updated_iso      TEXT NOT NULL";

/// Rebuild the named kinds' tables of an older release without UNIQUE
/// on `name`, each row keeping its id and losing its own "(conflict-…)"
/// suffix (the name its events carry); true when it did. Runs before
/// `schema()`, which then adds the indexes back.
pub(super) fn drop_unique_names(conn: &rusqlite::Connection) -> rusqlite::Result<bool> {
    let unique: Vec<String> = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND sql LIKE '%COLLATE NOCASE UNIQUE%'")?
        .query_map([], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let old: Vec<(&str, &str)> = [("labels", LABELS), ("presets", PRESETS), ("guided_files", GUIDED_FILES), ("vibration_patterns", VIBRATION_PATTERNS)]
        .into_iter()
        .filter(|(table, _)| unique.iter().any(|u| u == table))
        .collect();
    if old.is_empty() {
        return Ok(false);
    }
    // Off, or dropping `labels` would clear every session's label.
    conn.execute_batch("PRAGMA foreign_keys=OFF")?;
    let rebuilt = (|| {
        let tx = rusqlite::Transaction::new_unchecked(conn, rusqlite::TransactionBehavior::Immediate)?;
        for (table, columns) in old {
            let names: Vec<String> = tx
                .prepare("SELECT name FROM pragma_table_info(?1)")?
                .query_map([table], |row| row.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            let names = names.join(", ");
            // AUTOINCREMENT's counter goes with the dropped table; a deleted row's id stays used.
            let seq: Option<i64> = rusqlite::OptionalExtension::optional(tx.query_row(
                "SELECT seq FROM sqlite_sequence WHERE name = ?1", [table], |row| row.get(0)))?;
            tx.execute_batch(&format!(
                "CREATE TABLE {table}_new ({columns});
                 INSERT INTO {table}_new ({names}) SELECT {names} FROM {table};
                 DROP TABLE {table};
                 ALTER TABLE {table}_new RENAME TO {table};
                 UPDATE {table} SET name = substr(name, 1, length(name) - 20)
                     WHERE length(uuid) >= 8
                       AND substr(name, -20) COLLATE BINARY = ' (conflict-' || substr(uuid, 1, 8) || ')';"
            ))?;
            if let Some(seq) = seq {
                tx.execute("DELETE FROM sqlite_sequence WHERE name = ?1", [table])?;
                tx.execute("INSERT INTO sqlite_sequence (name, seq) VALUES (?1, ?2)", rusqlite::params![table, seq])?;
            }
        }
        tx.commit()
    })();
    conn.execute_batch("PRAGMA foreign_keys=ON")?;
    rebuilt.map(|()| true)
}

/// Build the SQL schema string with the seed UUID constants
/// substituted in. Called once per `Database::open`. The cost is one
/// allocation; the gain is a single source of truth for bundled
/// row UUIDs — schema defaults and `crate::seeds::*` agree by
/// construction.
pub(super) fn schema() -> String {
    format!("
    CREATE TABLE IF NOT EXISTS labels ({LABELS});
    -- Audio-file library referenced by every bell-fire site (starting
    -- bell, interval bells, completion sound). is_bundled rows ship
    -- with the app and use a GResource path in file_path; user-
    -- imported custom rows (B.5) point at $XDG_DATA_HOME/.../sounds/
    -- and ride sync as actual files (B.6). The seed-on-first-run
    -- path inserts bundled rows with stable hardcoded UUIDs so a
    -- peer device that already has the bundle doesn't end up with
    -- duplicate rows after a sync round-trip.
    CREATE TABLE IF NOT EXISTS bell_sounds (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        uuid        TEXT NOT NULL UNIQUE,
        name        TEXT NOT NULL,
        file_path   TEXT NOT NULL,
        is_bundled  INTEGER NOT NULL DEFAULT 0,
        mime_type   TEXT NOT NULL,
        category    TEXT NOT NULL DEFAULT 'general'
                    CHECK (category IN ('general', 'box_breath')),
        created_iso TEXT NOT NULL
    );
    -- User-managed library of bells fired during a Timer-mode session.
    -- Three kinds (see IntervalBellKind): periodic with jitter, fixed
    -- offset from start, fixed offset from end. `enabled` is the
    -- per-row checkmark — disabled rows stay in the library but don't
    -- ring. `sound_uuid` names a row of the bell-sound library.
    -- `created_iso` is captured at insert and never updated; it lets
    -- list views sort newest-first or oldest-first without an extra
    -- column on the row.
    CREATE TABLE IF NOT EXISTS interval_bells (
        id                     INTEGER PRIMARY KEY AUTOINCREMENT,
        uuid                   TEXT NOT NULL UNIQUE,
        kind                   TEXT NOT NULL CHECK (kind IN ('interval', 'fixed_from_start', 'fixed_from_end')),
        minutes                INTEGER NOT NULL,
        jitter_pct             INTEGER NOT NULL DEFAULT 0,
        sound_uuid             TEXT NOT NULL DEFAULT '{BUNDLED_BOWL_UUID}',
        -- The bundled Pulse pattern, substituted from crate::seeds.
        vibration_pattern_uuid TEXT NOT NULL DEFAULT '{BUNDLED_PATTERN_PULSE_UUID}',
        signal_mode            TEXT NOT NULL DEFAULT 'sound'
                               CHECK (signal_mode IN ('sound', 'vibration', 'both')),
        enabled                INTEGER NOT NULL DEFAULT 1,
        created_iso            TEXT NOT NULL
        -- volume_pct and the seconds columns: ADDED_COLUMNS.
    );
    CREATE TABLE IF NOT EXISTS sessions (
        id INTEGER PRIMARY KEY AUTOINCREMENT,
        start_iso TEXT NOT NULL,
        duration_secs INTEGER NOT NULL,
        label_id INTEGER REFERENCES labels(id) ON DELETE SET NULL,
        notes TEXT,
        mode TEXT NOT NULL CHECK (mode IN ('timer', 'box_breath', 'guided')),
        uuid TEXT NOT NULL UNIQUE,
        -- Guided meditation rows that played a library-stored file
        -- (an entry in guided_files) carry the file uuid here so
        -- per-file stats can resolve later. NULL for non-Guided rows
        -- AND for transient one-off guided sessions where the user
        -- played a file without importing it into the library.
        guided_file_uuid TEXT
        -- guided_file_name: ADDED_COLUMNS.
    );
    -- Sessions are queried in two hot shapes that scan the table
    -- without these indexes: `ORDER BY start_iso DESC` (the log
    -- feed) and `WHERE label_id = ?1` (per-label stats). Linear
    -- scan is in the ms-budget for a few thousand rows but degrades
    -- linearly; an index keeps the cost flat for a long-term user.
    -- Partial index on label_id excludes the NULL rows (un-labelled
    -- sessions) which the WHERE clause never matches anyway.
    CREATE INDEX IF NOT EXISTS sessions_start_idx
        ON sessions(start_iso DESC);
    CREATE INDEX IF NOT EXISTS sessions_label_idx
        ON sessions(label_id) WHERE label_id IS NOT NULL;
    -- Named, full-fidelity session templates. `config_json` is opaque
    -- to core (the shell defines its schema). `mode` is mirrored out
    -- of the JSON into a column so the visible-list query can filter
    -- by mode without JSON parsing. `is_starred` is the per-preset
    -- pin into the home-screen chip list. Both bundled rows (seeded
    -- by the shell on first open) and user-created rows live here
    -- with no `is_bundled` distinction — every preset is fully
    -- editable (rename / restar / delete) per the design spec.
    CREATE TABLE IF NOT EXISTS presets ({PRESETS});
    CREATE INDEX IF NOT EXISTS presets_mode_idx ON presets(mode);
    -- Guided-meditation audio library. Each row is a user-imported
    -- track that the app transcoded to OGG and stored under the
    -- per-device data dir. `is_starred` is the per-row pin into the
    -- home-screen list; the chooser shows every row regardless.
    -- `duration_secs` is
    -- denormalised here so the home-screen subtitle and the hero
    -- countdown can render without re-probing the file.
    CREATE TABLE IF NOT EXISTS guided_files ({GUIDED_FILES});
    -- User-managed library of vibration patterns. Each row is a full
    -- envelope (duration + N equally-spaced amplitude samples + chart
    -- kind) referenced by per-bell signal config and box-breath phase
    -- rows. Bundled rows ship with the app under stable UUIDs so peer
    -- devices with the bundle don't end up with duplicate rows after a
    -- sync round-trip. `chart_kind` is
    -- persisted because Line and Bar describe two different playback
    -- semantics (linear interpolation vs. sample-and-hold step) — same
    -- intensities, different output curve.
    CREATE TABLE IF NOT EXISTS vibration_patterns ({VIBRATION_PATTERNS});
    -- Per-phase cue config for Box Breath. Always exactly four rows
    -- (one per phase id), seeded on first open. Shape mirrors
    -- per-bell signal config: enabled + signal_mode + sound_uuid +
    -- pattern_uuid. No insert / delete operations — only updates.
    -- The DEFAULTs point at the bundled bowl + pulse-pattern UUIDs,
    -- substituted in at `schema()` build time so the schema text and
    -- `crate::seeds::*` constants can't drift apart.
    CREATE TABLE IF NOT EXISTS box_breath_phases (
        phase        TEXT PRIMARY KEY
                     CHECK (phase IN ('in', 'holdin', 'out', 'holdout')),
        enabled      INTEGER NOT NULL DEFAULT 0,
        signal_mode  TEXT NOT NULL DEFAULT 'sound'
                     CHECK (signal_mode IN ('sound', 'vibration', 'both')),
        sound_uuid   TEXT NOT NULL DEFAULT '{BUNDLED_BOWL_UUID}',
        pattern_uuid TEXT NOT NULL DEFAULT '{BUNDLED_PATTERN_PULSE_UUID}'
        -- volume_pct: ADDED_COLUMNS.
    );
    CREATE TABLE IF NOT EXISTS settings (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    -- Single-row per database. Holds the stable per-device UUID that
    -- tags every locally-authored event in the sync log, plus the
    -- monotonic Lamport counter used to order events across devices.
    -- `lamport_clock` defaults to 0 and is bumped on local writes /
    -- max-merged on remote observations.
    CREATE TABLE IF NOT EXISTS device (
        device_id     TEXT PRIMARY KEY,
        lamport_clock INTEGER NOT NULL DEFAULT 0
    );
    -- The one row, held by a trigger: a CHECK would need a table rebuild.
    CREATE TRIGGER IF NOT EXISTS device_single_row BEFORE INSERT ON device
        WHEN EXISTS (SELECT 1 FROM device)
        BEGIN SELECT RAISE(ABORT, 'one device row'); END;
    -- A label row that is made (also back after a delete; an upsert's
    -- update side doesn't fire this) takes the sessions whose newest
    -- event names it, also those that arrived before it.
    CREATE TRIGGER IF NOT EXISTS labels_link_sessions AFTER INSERT ON labels
        BEGIN UPDATE sessions SET label_id = NEW.id WHERE uuid IN (
            SELECT e1.target_id FROM events e1
            WHERE e1.kind IN ('session_insert', 'session_update')
              AND json_extract(e1.payload, '$.label_uuid') = NEW.uuid
              AND NOT EXISTS (
                  SELECT 1 FROM events e2
                  WHERE e2.target_id = e1.target_id
                    AND e2.kind IN ('session_insert', 'session_update')
                    AND (e2.lamport_ts > e1.lamport_ts
                         OR (e2.lamport_ts = e1.lamport_ts AND e2.device_id > e1.device_id))));
        END;
    -- Append-only event log for Nextcloud sync. Every row is a
    -- self-contained description of a state-changing operation. Reads
    -- (replay, push) sort by `lamport_ts` for causal ordering;
    -- `event_uuid` UNIQUE makes append idempotent against retries and
    -- peer-forwarded duplicates. `synced` is the push-queue gate.
    -- `target_id` denormalises the affected row identity (session or
    -- label uuid, or setting key) so replay queries can scan all
    -- events for one target via an index instead of JSON parsing.
    CREATE TABLE IF NOT EXISTS events (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        event_uuid  TEXT NOT NULL UNIQUE,
        lamport_ts  INTEGER NOT NULL,
        device_id   TEXT NOT NULL,
        kind        TEXT NOT NULL,
        target_id   TEXT NOT NULL,
        payload     TEXT NOT NULL,
        synced      INTEGER NOT NULL DEFAULT 0
    );
    -- Index on (lamport_ts, device_id) supports the canonical
    -- replay-order scan; SQLite tie-breaks on device_id so the order is
    -- deterministic across peers.
    CREATE INDEX IF NOT EXISTS events_lamport_idx
        ON events(lamport_ts, device_id);
    -- Partial index on `synced = 0` makes `pending_events` (the
    -- only scanner of this column) cheap. Steady-state ~99% of rows
    -- are synced=1, so a partial index is one-to-two orders of
    -- magnitude smaller than a full one. Same lookup speed, less
    -- write amplification on every event append.
    CREATE INDEX IF NOT EXISTS events_pending_idx
        ON events(synced) WHERE synced = 0;
    -- The events of one uuid/key in winner order: the recompute's
    -- newest event is one index seek. Replaces `events_target_idx`,
    -- which the last release creates again when it opens the file.
    CREATE INDEX IF NOT EXISTS events_target_ts_idx
        ON events(target_id, lamport_ts, device_id);
    DROP INDEX IF EXISTS events_target_idx;
    -- Sync-loop bookkeeping: server URL, last-pull cursor, last
    -- successful sync timestamp, etc. Separate namespace from `settings`
    -- so user-facing prefs and sync internals don't share a key space.
    -- Sensitive values (app password) belong in libsecret/Keystore, not
    -- here.
    CREATE TABLE IF NOT EXISTS sync_state (
        key   TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );
    -- Filename-level dedup for the bulk-file sync layout. Each remote
    -- file has a `batch_uuid` baked into its name; the puller records
    -- batch_uuids it has already ingested here so a subsequent pull
    -- can skip GET on files it already replayed (events themselves are
    -- still dedup'd by event_uuid via `events`, but this avoids the
    -- per-file GET round-trip). The pusher records its own batch_uuid
    -- here on success so we don't re-fetch our own uploads.
    CREATE TABLE IF NOT EXISTS known_remote_files (
        file_uuid TEXT PRIMARY KEY
    );
    -- Per-bell tracker for the bell-sound audio files synced over
    -- WebDAV (B.6). Mirrors known_remote_files but keyed on the
    -- bell_sounds.uuid rather than the bulk-file batch_uuid — each
    -- bell sound is its own remote file, with its own PUT/GET cycle.
    -- The push side INSERT-OR-IGNOREs into this table after a
    -- successful PUT; the pull side checks membership before
    -- issuing a GET to skip files this device already pulled or
    -- pushed itself.
    CREATE TABLE IF NOT EXISTS known_remote_sounds (
        bell_uuid TEXT PRIMARY KEY
    );
    -- Per-guided-file tracker for the guided-meditation audio files
    -- synced over WebDAV. Same pattern as known_remote_sounds but
    -- keyed on guided_files.uuid — each imported guided file is its
    -- own remote audio file with its own PUT/GET cycle. The DB row
    -- syncs via the event log; the .ogg bytes ride this separate
    -- transport so a peer that only has the row can fetch the audio
    -- on next sync. Unlike bell sounds, no rows are bundled —
    -- every guided file is custom by definition.
    CREATE TABLE IF NOT EXISTS known_remote_guided_files (
        guided_uuid TEXT PRIMARY KEY
    );
    -- An audio file (bell sound or guided file, by its row's uuid) whose
    -- upload failed. Local only; `sync/uploads.rs` owns the rules.
    -- status: the server's answer, 0 for over the size sync carries;
    -- syncs: how many syncs it failed in; last_sync: the number of the
    -- last one (`sync_state` key sync_no).
    CREATE TABLE IF NOT EXISTS upload_failures (
        uuid      TEXT    PRIMARY KEY,
        status    INTEGER NOT NULL,
        syncs     INTEGER NOT NULL,
        last_sync INTEGER NOT NULL
    );
    -- Singleton table holding the current in-flight meditation
    -- session's running state so a crash / OOM / battery-death
    -- mid-session doesn't lose the work the user already did.
    -- Lives OUTSIDE the event log: writes here do not call
    -- emit_event, so sync sees nothing while a session is in
    -- progress. The shell upserts on session start + tick boundaries
    -- (~60s cadence); on the next launch core's finalize_session_in_progress
    -- reads the row, emits one session_insert event with the
    -- captured accumulated_secs, and clears the row — same code
    -- path a normal end-of-session takes. Single-row CHECK keeps
    -- the table honest about the at-most-one-in-flight-session
    -- invariant. mode_payload is JSON holding the guided file name.
    CREATE TABLE IF NOT EXISTS session_in_progress (
        id               INTEGER PRIMARY KEY CHECK (id = 1),
        start_iso        TEXT    NOT NULL,
        accumulated_secs INTEGER NOT NULL,
        mode             TEXT    NOT NULL
                         CHECK (mode IN ('timer', 'box_breath', 'guided')),
        mode_payload     TEXT    NOT NULL,
        label_id         INTEGER REFERENCES labels(id) ON DELETE SET NULL,
        guided_file_uuid TEXT
    );
    -- Guided audio in a folder the user manages outside the app.
    -- Device-local: no events, kept by Wipe Local, rows never deleted
    -- (a missing file keeps its star and plays until it returns).
    CREATE TABLE IF NOT EXISTS local_guided_files (
        id            INTEGER PRIMARY KEY AUTOINCREMENT,
        root          TEXT    NOT NULL,
        rel_path      TEXT    NOT NULL,
        size          INTEGER NOT NULL,
        mtime         INTEGER NOT NULL,
        duration_secs INTEGER,
        is_starred    INTEGER NOT NULL DEFAULT 0,
        play_count    INTEGER NOT NULL DEFAULT 0,
        missing       INTEGER NOT NULL DEFAULT 0,
        UNIQUE (root, rel_path)
    );
")
}
