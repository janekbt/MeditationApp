//! `events` table — append-only sync event log. Holds the Event
//! struct, the log CRUD (append, pending, known_uuids, mark_synced,
//! flag_unsynced), the local-author emit_event helper, the recovery
//! `wipe_local_event_log`, and the apply/replay dispatch that
//! materialises events into the per-entity cache rows.

use rusqlite::{params, OptionalExtension};

use super::{
    target_id_is_well_formed_for, Database, DbError, Result,
    CACHE_SCHEMA_VERSION, CACHE_SCHEMA_VERSION_KEY,
};

/// Typed variant of `Event.kind`. Replaces the bare string literals
/// that emit_event / apply_event previously passed — a typo
/// on either side is now a compile error rather than a silent sync
/// data-loss bug.
///
/// `as_db_str` produces the canonical wire string stored in
/// `events.kind`; `from_db_str` parses one back. Unknown strings
/// (e.g. an event kind a future build understands but this one
/// doesn't) return `None` and propagate to apply_event_record_only's
/// forward-compat path: record the event, skip dispatch.
///
/// Declares the kinds once: the enum, `ALL` and `as_db_str` come from
/// this one list, so a new kind is one line.
macro_rules! event_kinds {
    ($($kind:ident => $wire:literal,)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub(crate) enum EventKind {
            $($kind,)*
        }

        impl EventKind {
            /// Every kind once; `from_db_str` looks strings up here.
            pub(crate) const ALL: &'static [Self] = &[$(Self::$kind,)*];

            pub(crate) fn as_db_str(self) -> &'static str {
                match self {
                    $(Self::$kind => $wire,)*
                }
            }
        }
    };
}

event_kinds! {
    SessionInsert => "session_insert",
    SessionUpdate => "session_update",
    SessionDelete => "session_delete",
    LabelInsert => "label_insert",
    LabelRename => "label_rename",
    LabelDelete => "label_delete",
    IntervalBellInsert => "interval_bell_insert",
    IntervalBellUpdate => "interval_bell_update",
    IntervalBellDelete => "interval_bell_delete",
    BellSoundInsert => "bell_sound_insert",
    BellSoundUpdate => "bell_sound_update",
    BellSoundDelete => "bell_sound_delete",
    PresetInsert => "preset_insert",
    PresetUpdate => "preset_update",
    PresetDelete => "preset_delete",
    GuidedFileInsert => "guided_file_insert",
    GuidedFileUpdate => "guided_file_update",
    GuidedFileDelete => "guided_file_delete",
    VibrationPatternInsert => "vibration_pattern_insert",
    VibrationPatternUpdate => "vibration_pattern_update",
    VibrationPatternDelete => "vibration_pattern_delete",
    BoxBreathPhaseUpdate => "box_breath_phase_update",
    SettingChanged => "setting_changed",
}

impl EventKind {
    pub(crate) fn from_db_str(s: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.as_db_str() == s)
    }

    /// Which materialised cache table this event kind mutates. Used by
    /// `replay_events` to dedup recomputes: a session edited five
    /// times in the same batch recomputes once.
    pub(crate) fn entity(self) -> EntityKind {
        match self {
            EventKind::SessionInsert
            | EventKind::SessionUpdate
            | EventKind::SessionDelete => EntityKind::Session,
            EventKind::LabelInsert
            | EventKind::LabelRename
            | EventKind::LabelDelete => EntityKind::Label,
            EventKind::IntervalBellInsert
            | EventKind::IntervalBellUpdate
            | EventKind::IntervalBellDelete => EntityKind::IntervalBell,
            EventKind::BellSoundInsert
            | EventKind::BellSoundUpdate
            | EventKind::BellSoundDelete => EntityKind::BellSound,
            EventKind::PresetInsert
            | EventKind::PresetUpdate
            | EventKind::PresetDelete => EntityKind::Preset,
            EventKind::GuidedFileInsert
            | EventKind::GuidedFileUpdate
            | EventKind::GuidedFileDelete => EntityKind::GuidedFile,
            EventKind::VibrationPatternInsert
            | EventKind::VibrationPatternUpdate
            | EventKind::VibrationPatternDelete => EntityKind::VibrationPattern,
            EventKind::BoxBreathPhaseUpdate => EntityKind::BoxBreathPhase,
            EventKind::SettingChanged => EntityKind::Setting,
        }
    }
}

/// Which materialised cache table an event mutates. Sibling of
/// `EventKind` collapsed across the insert/update/delete dimension —
/// the recompute is the same regardless of which CRUD variant fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EntityKind {
    Session,
    Label,
    IntervalBell,
    BellSound,
    Preset,
    GuidedFile,
    VibrationPattern,
    BoxBreathPhase,
    Setting,
}

/// The screens a sync changed, so the apps re-read only those.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Refresh {
    pub log: bool,
    /// Stats and the streak.
    pub stats: bool,
    /// The Setup page and the lists it opens (bells, sounds, presets, patterns).
    pub setup: bool,
    pub guided: bool,
    /// Label lists outside Setup (the Log filter, the label rows).
    pub labels: bool,
}

impl Refresh {
    /// Wipe Local, a new day.
    pub const ALL: Self = Self { log: true, stats: true, setup: true, guided: true, labels: true };
    pub const NONE: Self = Self { log: false, stats: false, setup: false, guided: false, labels: false };
    pub const LOG: Self = Self { log: true, ..Self::NONE };
    pub const STATS: Self = Self { stats: true, ..Self::NONE };
    /// Sessions: the Log, and Stats with the streak.
    pub const SESSIONS: Self = Self { log: true, stats: true, ..Self::NONE };
    /// Setup only (also a downloaded bell sound).
    pub const SETUP: Self = Self { setup: true, ..Self::NONE };
    /// A downloaded guided file.
    pub const GUIDED_FILE: Self = Self { setup: true, guided: true, ..Self::NONE };

    pub fn any(self) -> bool {
        self != Self::NONE
    }

    /// `target` is the row's id, for a setting its key.
    pub(crate) fn of(entity: EntityKind, target: &str) -> Self {
        let none = Self::NONE;
        match entity {
            EntityKind::Session => Self::SESSIONS,
            EntityKind::Label => Self { log: true, stats: true, setup: true, labels: true, ..none },
            // Stats shows one setting, the daily goal.
            EntityKind::Setting => Self { setup: true, stats: target == crate::goal::DAILY_GOAL_KEY, ..none },
            // Log cards name the file.
            EntityKind::GuidedFile => Self { guided: true, setup: true, log: true, ..none },
            EntityKind::IntervalBell
            | EntityKind::BellSound
            | EntityKind::Preset
            | EntityKind::BoxBreathPhase
            | EntityKind::VibrationPattern => Self::SETUP,
        }
    }
}

impl std::ops::BitOr for Refresh {
    type Output = Self;
    fn bitor(self, o: Self) -> Self {
        Self {
            log: self.log | o.log,
            stats: self.stats | o.stats,
            setup: self.setup | o.setup,
            guided: self.guided | o.guided,
            labels: self.labels | o.labels,
        }
    }
}

impl std::ops::BitOrAssign for Refresh {
    fn bitor_assign(&mut self, o: Self) {
        *self = *self | o;
    }
}

/// One entry in the append-only sync event log. A self-contained
/// description of a state-changing operation — sessions inserted /
/// updated / deleted, labels renamed, settings changed. Every field
/// is part of the cross-device identity or ordering contract:
///
/// - `event_uuid` is the dedup key. Receiving the same uuid twice
///   (retry, peer-forwarding) is a silent no-op.
/// - `lamport_ts` orders events; ties break on `device_id` per the
///   conflict-resolution rules.
/// - `device_id` records authorship.
/// - `kind` is the event type (e.g. `"session_insert"`); `payload`
///   is its JSON-encoded specifics. Both opaque at this layer.
/// - `target_id` denormalises the affected row's cross-device identity
///   (session/label uuid, or setting key) so replay queries can scan
///   "all events for X" without parsing JSON in SQL.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Event {
    pub event_uuid: String,
    pub lamport_ts: i64,
    pub device_id: String,
    pub kind: String,
    pub target_id: String,
    /// On-wire format is the JSON-encoded event body (e.g. session
    /// fields). Stored locally as a string so SQLite doesn't need a
    /// JSON-aware projection; the recompute helpers parse it on demand.
    /// Serialising the envelope as JSON gives JSON-in-JSON on the wire,
    /// which is uglier than nesting but trivially round-trips through
    /// `serde_json::to_vec` / `from_slice` without any custom shape.
    pub payload: String,
}

const EVENT_COLUMNS: &str = "id, event_uuid, lamport_ts, device_id, kind, target_id, payload";

fn event_from_row(row: &rusqlite::Row) -> rusqlite::Result<(i64, Event)> {
    Ok((row.get(0)?, Event {
        event_uuid: row.get(1)?,
        lamport_ts: row.get(2)?,
        device_id: row.get(3)?,
        kind: row.get(4)?,
        target_id: row.get(5)?,
        payload: row.get(6)?,
    }))
}

/// A whole number from a peer's payload, clamped into `u32` as a
/// local save clamps (`as` saturates; a fraction is cut; anything
/// else is 0).
pub(super) fn peer_u32(v: &serde_json::Value) -> u32 {
    v.as_f64().unwrap_or(0.0) as u32
}

/// `sync_state` key: the highest `events.id` this build has applied.
/// Events above it were appended by an older build.
pub(super) const LAST_APPLIED_EVENT_ID_KEY: &str = "last_applied_event_id";

/// The entity an event drives, or `None` when it is not applied (the
/// event stays recorded): a kind only a newer build knows, or a
/// target id that isn't well formed. A malicious peer could ship a
/// bell_sound_insert with target_id="../../../etc/passwd", which would
/// land in bell_sounds.uuid and then be used as a path component in
/// pull_custom_sound_files: an arbitrary file-write primitive.
/// Skipping, not failing, keeps one bad event from poisoning a batch,
/// and peers with another validator stay compatible.
fn dispatchable(kind: &str, target_id: &str) -> Option<EntityKind> {
    if !target_id_is_well_formed_for(kind, target_id) {
        crate::diag::log("apply_event.rejected", &format!("kind={kind} target_id={target_id:?} (invalid)"));
        return None;
    }
    EventKind::from_db_str(kind).map(EventKind::entity)
}

/// The payload of a target's newest mutate event (`?2`, `?3`), unless a
/// delete (`?4`) is as new or newer: a tie goes to the delete
/// (`winning_mutate`). The delete is checked once, for the newest only;
/// a NULL `?4` (a kind without deletes) matches no event.
const LATEST_MUTATE: &str = "SELECT payload FROM (
         SELECT payload, lamport_ts FROM events WHERE target_id = ?1 AND kind IN (?2, ?3)
         ORDER BY lamport_ts DESC, device_id DESC LIMIT 1
     ) AS m
     WHERE NOT EXISTS (SELECT 1 FROM events WHERE target_id = ?1 AND kind = ?4 AND lamport_ts >= m.lamport_ts)";

impl Database {
    /// Rebuild what an older build applied: the targets of every event
    /// above the last one this build applied. An older version stores
    /// a row without the fields it doesn't know (a bell's seconds, a
    /// session's file name) while the event keeps them. With no
    /// marker, one past the last event (a database file put back), or
    /// a cache-schema version below this build's (kinds the previous
    /// build skipped), everything is rebuilt once. Nothing is
    /// re-appended and the lamport clock stays as it is.
    pub(super) fn rebuild_events_from_older_builds(&self) -> Result<()> {
        let last: i64 = self.conn.query_row("SELECT COALESCE(MAX(id), 0) FROM events", [], |row| row.get(0))?;
        let cache_current = self.get_sync_state(CACHE_SCHEMA_VERSION_KEY, "0")?
            .parse::<u32>()
            .is_ok_and(|v| v >= CACHE_SCHEMA_VERSION);
        let marker = self.get_sync_state(LAST_APPLIED_EVENT_ID_KEY, "")?
            .parse::<i64>()
            .ok()
            .filter(|m| cache_current && *m <= last)
            .unwrap_or(0);
        if marker == last && cache_current {
            return Ok(());
        }
        let tx = self.tx()?;
        // Each target once, skipping what applying the event skipped.
        let touched: std::collections::HashSet<(EntityKind, String)> = self.conn
            .prepare_cached("SELECT DISTINCT kind, target_id FROM events WHERE id > ?1")?
            .query_map(params![marker], |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?
            .into_iter()
            .filter_map(|(kind, target_id)| dispatchable(&kind, &target_id).map(|e| (e, target_id)))
            .collect();
        self.recompute_touched(&touched)?;
        self.set_sync_state(LAST_APPLIED_EVENT_ID_KEY, &last.to_string())?;
        self.set_sync_state(CACHE_SCHEMA_VERSION_KEY, &CACHE_SCHEMA_VERSION.to_string())?;
        tx.commit()?;
        let count = touched.len();
        if count > 0 {
            crate::diag::log("cache.older_build", &format!("rebuilt targets={count} after_event={marker}"));
        }
        Ok(())
    }

    /// Every event in the log is now applied by this build.
    fn mark_events_applied(&self) -> Result<()> {
        let last: i64 = self.conn.query_row("SELECT COALESCE(MAX(id), 0) FROM events", [], |row| row.get(0))?;
        self.set_sync_state(LAST_APPLIED_EVENT_ID_KEY, &last.to_string())
    }

    /// Append an event to the sync log. Returns the local rowid (the
    /// cache key inside this device — distinct from `event.event_uuid`,
    /// the cross-device identity). A second append with an
    /// `event_uuid` already present is a silent no-op; this makes
    /// delivery at-most-once on the local cache regardless of retries
    /// or peer forwarding.
    pub(crate) fn append_event(&self, event: &Event) -> Result<i64> {
        Ok(self.append_event_returning_newness(event, false)?.0)
    }

    /// Like `append_event` but also tells the caller whether the row
    /// was actually new (vs. silently ignored as a dup). `apply_event`
    /// uses this to avoid re-bumping the Lamport clock on a duplicate
    /// observation — the Lamport rule fires once per *new* observation,
    /// not once per call.
    /// `synced`: a pulled event is on the server already (#92); only
    /// this device's own events wait for upload.
    fn append_event_returning_newness(&self, event: &Event, synced: bool) -> Result<(i64, bool)> {
        // INSERT OR IGNORE handles the dedup case without raising the
        // UNIQUE-constraint error to the caller. The number of rows
        // changed tells us which branch SQLite took: 1 = inserted,
        // 0 = ignored due to existing UNIQUE event_uuid.
        let rows_changed = self.conn.execute(
            "INSERT OR IGNORE INTO events
                (event_uuid, lamport_ts, device_id, kind, target_id, payload, synced)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                event.event_uuid,
                event.lamport_ts,
                event.device_id,
                event.kind,
                event.target_id,
                event.payload,
                synced,
            ],
        )?;
        let was_new = rows_changed > 0;
        // On the new-row path `last_insert_rowid()` already knows the
        // id — saves a SELECT round-trip on the common path. Only the
        // dup-ignore path needs to look up the existing rowid.
        let rowid = if was_new {
            self.conn.last_insert_rowid()
        } else {
            self.conn.query_row(
                "SELECT id FROM events WHERE event_uuid = ?1",
                params![event.event_uuid],
                |row| row.get::<_, i64>(0),
            )?
        };
        Ok((rowid, was_new))
    }

    /// All events not yet pushed to remote, ordered by `lamport_ts` ASC
    /// (then by local `id` as a stable tie-break). Sync's push phase
    /// drains this list in order; mark each entry with `mark_events_synced`
    /// once the WebDAV PUT succeeds.
    /// Every event in the log, synced or not, in replay order.
    /// Compaction serialises this as the consolidated remote batch —
    /// after a successful pull it is a superset of the remote union,
    /// so the consolidated file can never drop a peer's events.
    pub fn all_events(&self) -> Result<Vec<Event>> {
        self.query_rows(
            &format!("SELECT {EVENT_COLUMNS} FROM events ORDER BY lamport_ts ASC, id ASC"),
            [],
            |row| event_from_row(row).map(|(_, e)| e),
        )
    }

    pub fn pending_events(&self) -> Result<Vec<(i64, Event)>> {
        self.query_rows(
            &format!("SELECT {EVENT_COLUMNS} FROM events WHERE synced = 0 ORDER BY lamport_ts ASC, id ASC"),
            [],
            event_from_row,
        )
    }

    /// Events a pulled batch holds are on the server: none of them
    /// waits for upload any more.
    pub(crate) fn mark_events_on_server(&self, uuids: &[String]) -> Result<()> {
        // Nearly always nothing waits: no lookup per pulled event then.
        if self.pending_event_count()? == 0 {
            return Ok(());
        }
        let mut stmt = self.conn.prepare_cached("UPDATE events SET synced = 1 WHERE event_uuid = ?1 AND synced = 0")?;
        for uuid in uuids {
            stmt.execute([uuid])?;
        }
        Ok(())
    }

    /// How many events wait for upload.
    pub(crate) fn pending_event_count(&self) -> Result<usize> {
        Ok(self.conn.query_row("SELECT COUNT(*) FROM events WHERE synced = 0", [], |row| row.get::<_, i64>(0))? as usize)
    }

    /// Every `event_uuid` we've seen, in a HashSet for fast existence
    /// checks. Sync's pull phase uses this to diff against a remote
    /// listing — only events we don't have get GETted. Cheap up to
    /// the order of (event count) — fine for personal use sizes.
    pub(crate) fn known_event_uuids(&self) -> Result<std::collections::HashSet<String>> {
        self.query_rows("SELECT event_uuid FROM events", [], |row| row.get(0))
    }

    /// Reset the synced flag on every event row to 0, putting all of
    /// them back into `pending_events`. Used by the "push local up"
    /// recovery path when the user has resolved a remote-data-lost
    /// prompt by re-uploading their local state — the next push must
    /// see every authored event as pending so it can bundle them all
    /// into a fresh batch file.
    ///
    /// Scoped to the events table only. The caller also wipes the
    /// `Known` trackers (`wipe_known_remote`), so they don't claim the
    /// freshly-emptied remote already has them.
    pub(crate) fn flag_all_events_unsynced(&self) -> Result<()> {
        self.conn.execute("UPDATE events SET synced = 0", [])?;
        Ok(())
    }

    /// Erase every user-content row plus the dedup tracker, preserving
    /// settings, sync_state, and the device row (id + lamport clock).
    /// Used by the "wipe local to match remote" recovery path: the
    /// user has resolved a remote-data-lost prompt by saying "the
    /// authoritative state is the empty remote — drop my local copy."
    ///
    /// All DELETEs run inside one transaction so the wipe is atomic.
    /// box_breath_phases goes back to its 4 default rows: Box-Breath
    /// mode needs them to render.
    pub(crate) fn wipe_local_event_log(&self) -> Result<()> {
        let tx = self.tx()?;
        // The trackers and failed uploads go with the log they describe.
        self.reset_remote_trackers()?;
        // The in-flight snapshot is device-local state derived from
        // local activity. If we kept it across a "throw away local,
        // pull from remote" recovery, the next launch would auto-
        // finalise it into a phantom session no peer authored.
        tx.execute("DELETE FROM session_in_progress", [])?;
        // The bundled rows stay, so their history stays with them.
        tx.execute(
            "DELETE FROM events WHERE target_id NOT IN (
                 SELECT uuid FROM bell_sounds WHERE is_bundled = 1
                 UNION ALL SELECT uuid FROM vibration_patterns WHERE is_bundled = 1)",
            [],
        )?;
        tx.execute("DELETE FROM sessions", [])?;
        tx.execute("DELETE FROM labels", [])?;
        // Bundled sounds and patterns are seeded once per install;
        // deleting them here would leave the app without them for good.
        tx.execute("DELETE FROM bell_sounds WHERE is_bundled = 0", [])?;
        tx.execute("DELETE FROM interval_bells", [])?;
        tx.execute("DELETE FROM presets", [])?;
        tx.execute("DELETE FROM guided_files", [])?;
        tx.execute("DELETE FROM vibration_patterns WHERE is_bundled = 0", [])?;
        tx.execute("DELETE FROM box_breath_phases", [])?;
        self.insert_box_breath_defaults()?;
        // The clock goes back to the newest kept event: what the log
        // still justifies, and an edit of a kept row still beats its
        // history. A pull from a peer advances it past the peer's max.
        tx.execute("UPDATE device SET lamport_clock = (SELECT COALESCE(MAX(lamport_ts), 0) FROM events)", [])?;
        tx.commit()?;
        Ok(())
    }

    /// Flip the `synced` flag on every event with one of the given local
    /// rowids so they drop out of `pending_events`: after one PUT covers
    /// all pending events, one statement marks them. Unknown ids are
    /// no-ops, so a stale id from a partial sync doesn't escalate.
    pub fn mark_events_synced(&self, ids: &[i64]) -> Result<()> {
        if ids.is_empty() { return Ok(()); }
        let ids = format!("[{}]", ids.iter().map(i64::to_string).collect::<Vec<_>>().join(","));
        let tx = self.tx()?;
        tx.prepare_cached("UPDATE events SET synced = 1 WHERE id IN (SELECT value FROM json_each(?1))")?
            .execute(params![ids])?;
        tx.commit()
    }

    /// Emit a locally-authored event: bumps the Lamport clock, mints a
    /// fresh `event_uuid`, tags with this device's id, and appends to the
    /// log. Mutation methods call this AFTER the data write inside a
    /// shared transaction so the cache row and its event commit atomically.
    /// `target_id` is the affected row's cross-device identity (session
    /// or label uuid, or setting key) — denormalised onto the event so
    /// replay queries don't need to parse the JSON payload.
    ///
    /// # Precondition
    ///
    /// **Every caller must already be inside a write (`Database::tx`).** Three steps run in sequence on `self.conn`
    /// (Lamport bump, event append, the caller's own data write), and
    /// a partial failure between any pair is corrupting:
    ///
    /// - A bumped Lamport without an appended event leaves the clock
    ///   one step ahead of any actual event — fine in isolation, but
    ///   the same clock value can never be reused, so a future event
    ///   that happens to land on it would diverge from a peer's view.
    /// - An appended event without the matching cache-row write means
    ///   the next `recompute_*` reads stale cache state but sees the
    ///   new event — the row in the cache table no longer matches the
    ///   event log.
    ///
    /// The `tx` parameter is the type-level witness for that
    /// precondition: you cannot call this without having opened a
    /// transaction. The handle wraps the same connection, so the three writes
    /// commit or roll back together with the caller's data write.
    pub(super) fn emit_event(
        &self,
        tx: &super::Tx<'_>,
        kind: EventKind,
        target_id: &str,
        payload: String,
    ) -> Result<()> {
        // Witness only — same underlying connection as self.conn.
        let _ = tx;
        let device_id = self.device_id().to_string();
        let lamport_ts = self.bump_lamport_clock()?;
        let event = Event {
            event_uuid: super::mint_uuid(),
            lamport_ts,
            device_id,
            kind: kind.as_db_str().to_string(),
            target_id: target_id.to_string(),
            payload,
        };
        let id = self.append_event(&event)?;
        self.set_sync_state(LAST_APPLIED_EVENT_ID_KEY, &id.to_string())?;
        // Counted when the outermost write commits (`Tx::commit`).
        self.changed.set(self.changed.get() | Refresh::of(kind.entity(), target_id));
        Ok(())
    }

    /// Record a local write as `kind` and build its row from the log,
    /// the way every peer builds it.
    pub(super) fn emit_and_rebuild_in(
        &self,
        tx: &super::Tx<'_>,
        kind: EventKind,
        target_id: &str,
        payload: serde_json::Value,
    ) -> Result<()> {
        self.emit_event(tx, kind, target_id, payload.to_string())?;
        self.recompute_for(kind.entity(), target_id)?;
        Ok(())
    }

    /// The screens the local writes committed since the last call
    /// touch; clears them.
    pub fn take_committed(&self) -> Refresh {
        self.committed.take()
    }

    /// Handle to this database's local-change count (see
    /// `local_changes.rs`). Cheap to clone; readable without the DB.
    pub fn local_changes(&self) -> super::LocalChanges {
        self.local_changes.clone()
    }

    /// Apply a single event to the materialized cache. Idempotent on
    /// `event.event_uuid` (a duplicate is a silent no-op). Order-
    /// independent: out-of-order delivery converges because the cache
    /// is recomputed from MAX-lamport queries against the events table,
    /// not from incremental application of just-this-event's payload.
    ///
    /// Conflict-resolution rules (see "Conflict resolution" in EVENTS.md):
    /// - Same event observed twice → idempotent.
    /// - Two devices update same target → higher `lamport_ts` wins;
    ///   tie breaks on lex-larger `device_id`.
    /// - Update + delete on same target → delete wins on tie (≥).
    /// - Insert + delete out of order → tombstone wins if its lamport
    ///   ≥ the mutate's, regardless of arrival sequence.
    ///
    /// Production goes through `replay_events`; this single-event
    /// wrapper is gated to test builds because it has no production
    /// callers — tests that need the simpler "one event in, one row
    /// out" entry point use it.
    #[cfg(test)]
    pub(crate) fn apply_event(&self, event: &Event) -> Result<()> {
        self.replay_events(std::slice::from_ref(event)).map(drop)
    }

    /// Record + validate the event without firing its recompute_*.
    /// Returns `Some(entity)` if the caller should follow up with a
    /// `recompute_for(entity, target_id)`. Returns `None` when the
    /// event is rejected (invalid target_id) or unknown (kind a
    /// future build understands but this one doesn't) — both are
    /// soft-fail / record-but-skip-dispatch paths.
    ///
    /// Split from the recompute so `replay_events` can
    /// record N events first, then dedup their recomputes per
    /// `(EntityKind, target_id)` — a session edited five times in
    /// the same batch recomputes once.
    fn apply_event_record_only(&self, event: &Event) -> Result<Option<EntityKind>> {
        // A clock this far out would overflow a few writes later and
        // block every local save; skip without recording it.
        if !(0..=i64::MAX / 2).contains(&event.lamport_ts) {
            crate::diag::log(
                "apply_event.rejected",
                &format!("kind={} lamport_ts={} (out of range)", event.kind, event.lamport_ts),
            );
            return Ok(None);
        }

        // Record first — the recompute query reads from events, so the
        // freshly-arrived event needs to be visible.
        let (_, was_new) = self.append_event_returning_newness(event, true)?;

        // Lamport's observation rule: when we accept a fresh event,
        // advance our local clock to `max(local, remote) + 1` so any
        // event we author next strictly orders after it. That includes
        // our own events coming back after Wipe Local or a DB restore.
        // Duplicates don't bump (we already observed them).
        if was_new {
            self.observe_remote_lamport(event.lamport_ts)?;
        }

        Ok(dispatchable(&event.kind, &event.target_id))
    }

    /// Materialise the named entity's cache row from the events table.
    /// Each `recompute_X` is a pure function of `events.*` filtered
    /// by `target_id`, so it can run at any point after the events
    /// are recorded — `replay_events` batches them at the end of
    /// the apply loop.
    fn recompute_for(&self, entity: EntityKind, target_id: &str) -> Result<()> {
        match entity {
            EntityKind::Session => self.recompute_session(target_id),
            EntityKind::Label => self.rebuild::<super::Label>(target_id),
            EntityKind::IntervalBell => self.rebuild::<super::IntervalBell>(target_id),
            EntityKind::BellSound => self.rebuild::<super::BellSound>(target_id),
            EntityKind::Preset => self.rebuild::<super::Preset>(target_id),
            EntityKind::GuidedFile => self.rebuild::<super::GuidedFile>(target_id),
            EntityKind::VibrationPattern => self.rebuild::<super::VibrationPattern>(target_id),
            EntityKind::BoxBreathPhase => self.recompute_box_breath_phase(target_id),
            EntityKind::Setting => self.recompute_setting(target_id),
        }
    }

    /// Whether any event, a delete included, ever named `target_id`.
    pub(crate) fn has_events_for(&self, target_id: &str) -> Result<bool> {
        Ok(self.conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM events WHERE target_id = ?1)",
            params![target_id],
            |row| row.get(0),
        )?)
    }

    /// Resolve which mutate event (if any) currently drives the cache
    /// row for `target_id`, returning its JSON payload. `None` means
    /// the row should be absent — either no mutate events exist for
    /// the target, or a delete event with `lamport_ts >= mutate_ts`
    /// has tombstoned it.
    ///
    /// Centralises the LWW + tombstone-tiebreak rule that every
    /// `recompute_X` family member relies on:
    ///
    ///   - highest (lamport_ts, device_id) mutate wins
    ///   - a delete with lamport_ts >= the winning mutate's lamport_ts
    ///     wins over the mutate (tombstones break ties in the delete's
    ///     favour, so insert+delete arriving out of order still
    ///     converges to deleted)
    ///
    /// Returns `Some(payload)` when the row should exist; the caller
    /// destructures the JSON into its entity-specific column set and
    /// UPSERTs. Returns `Ok(None)` when the row should be absent;
    /// the caller issues a DELETE.
    pub(super) fn winning_mutate(
        &self,
        target_id: &str,
        [insert, update]: [EventKind; 2],
        delete: Option<EventKind>,
    ) -> Result<Option<serde_json::Value>> {
        // Cached: replay runs this once per event (~30k on a wipe-and-pull).
        let payload: Option<String> = self.conn
            .prepare_cached(LATEST_MUTATE)?
            .query_row(params![target_id, insert.as_db_str(), update.as_db_str(), delete.map(EventKind::as_db_str)], |row| row.get(0))
            .optional()?;
        payload
            .map(|p| serde_json::from_str(&p).map_err(|e| DbError::Decode(format!("event payload not valid JSON: {e}"))))
            .transpose()
    }

    /// Apply a batch of events to the materialized cache. Events are
    /// sorted by `(lamport_ts, device_id, event_uuid)` for a stable
    /// deterministic order before dispatch — this matches the canonical
    /// replay order across peers (the plan's tie-break rule). The whole
    /// batch runs inside one transaction so a partial failure rolls back.
    /// Idempotent on `event_uuid`: repeat calls with the same input are
    /// no-ops on the cache.
    ///
    /// Recompute dedup: each `recompute_X(target_id)` is a pure function
    /// of the events table contents, so calling it once at the end of
    /// the batch produces the same row as calling it after every event
    /// for that target. We record every event first, collect the set
    /// of `(EntityKind, target_id)` pairs touched, then recompute each
    /// pair once. A session edited five times in one batch recomputes
    /// once; on the wipe-and-pull recovery path (~30k events across
    /// ~10k targets) this drops the 2–3× duplicate-recompute factor.
    /// Returns the screens the batch changed.
    pub fn replay_events(&self, events: &[Event]) -> Result<Refresh> {
        if events.is_empty() { return Ok(Refresh::default()); }
        let tx = self.tx()?;
        let mut sorted: Vec<&Event> = events.iter().collect();
        sorted.sort_by(|a, b| {
            a.lamport_ts.cmp(&b.lamport_ts)
                .then_with(|| a.device_id.cmp(&b.device_id))
                .then_with(|| a.event_uuid.cmp(&b.event_uuid))
        });
        let mut touched: std::collections::HashSet<(EntityKind, String)> =
            std::collections::HashSet::new();
        for event in sorted {
            if let Some(entity) = self.apply_event_record_only(event)? {
                touched.insert((entity, event.target_id.clone()));
            }
        }
        self.recompute_touched(&touched)?;
        self.mark_events_applied()?;
        tx.commit()?;
        Ok(touched.iter().fold(Refresh::default(), |refresh, (entity, target)| refresh | Refresh::of(*entity, target)))
    }

    /// Recompute each touched target once, in any order: a session
    /// rebuilt before its label is linked when the label's row is made.
    fn recompute_touched(&self, touched: &std::collections::HashSet<(EntityKind, String)>) -> Result<()> {
        touched.iter().try_for_each(|(entity, target_id)| self.recompute_for(*entity, target_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{
        test_helpers::*, BellSoundCategory, Phase, ChartKind,
        IntervalBellKind, Known, Session, SessionMode, SignalMode,
    };
    use crate::seeds::{BUNDLED_BOWL_UUID, BUNDLED_PATTERN_PULSE_UUID};

    /// A value this version doesn't know is refused whole, as an older
    /// build's CHECK constraint refused it: the pull stops, nothing lands.
    #[test]
    fn a_peers_unknown_value_stops_the_pull_and_stores_nothing() {
        let id = "d0000000-0000-4000-8000-00000000000d";
        let created = "2026-10-01T00:00:00Z";
        let unknown = [
            ("bell_sound_insert", "bell_sounds", serde_json::json!({ "name": "Chime", "file_path": "c.wav", "category": "chime", "created_iso": created })),
            ("preset_insert", "presets", serde_json::json!({ "name": "Calm", "mode": "breathwork", "created_iso": created })),
            ("interval_bell_insert", "interval_bells", serde_json::json!({ "kind": "every_breath", "minutes": 5, "created_iso": created })),
            ("interval_bell_insert", "interval_bells", serde_json::json!({ "kind": "interval", "signal_mode": "light", "minutes": 5, "created_iso": created })),
            ("vibration_pattern_insert", "vibration_patterns", serde_json::json!({ "name": "Wave", "chart_kind": "curve", "intensities_json": "[0.5]", "created_iso": created })),
        ];
        for (kind, table, mut payload) in unknown {
            let db = Database::open_in_memory().unwrap();
            payload["uuid"] = id.into();
            let item = synth_event(kind, id, 1, DEVICE_B, payload);
            assert!(db.replay_events(&[synth_label_insert(LABEL_X, 1, DEVICE_B, "Walk"), item]).is_err(), "{kind}");
            assert!(db.existing_rowid_by_uuid(table, id).unwrap().is_none(), "{kind}");
            assert!(crate::db::list_labels_from_db(&db).unwrap().is_empty(), "{kind}");
        }
    }

    #[test]
    fn a_session_and_its_label_link_in_either_order() {
        let db = Database::open_in_memory().unwrap();
        let label = synth_label_insert(LABEL_X, 1, DEVICE_B, "Walk");
        let session = synth_session_insert(SESSION_X, 2, DEVICE_B, "2026-05-01T10:00:00", 600, Some(LABEL_X), None, SessionMode::Timer);
        let tx = db.tx().unwrap();
        for event in [&label, &session] {
            db.apply_event_record_only(event).unwrap();
        }
        db.recompute_for(EntityKind::Session, SESSION_X).unwrap();
        db.recompute_for(EntityKind::Label, LABEL_X).unwrap();
        tx.commit().unwrap();
        assert_eq!(session_labels(&db), [("2026-05-01T10:00:00".to_string(), LABEL_X.to_string())]);
    }

    // ── What a committed local write touches ─────────────────────────────────

    #[test]
    fn a_write_that_changes_nothing_reports_nothing() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("k", "v").unwrap();
        assert_eq!(db.take_committed(), Refresh::SETUP);
        db.set_setting("k", "v").unwrap();
        assert_eq!(db.take_committed(), Refresh::NONE);
    }

    #[test]
    fn a_committed_write_reports_the_screens_it_touches() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Yoga").unwrap().id;
        db.take_committed();
        db.update_label(id, "Zen").unwrap();
        let label = Refresh { log: true, stats: true, setup: true, labels: true, guided: false };
        assert_eq!(db.take_committed(), label);
        assert_eq!(db.take_committed(), Refresh::NONE, "taken once");
    }

    #[test]
    fn an_undone_write_reports_nothing() {
        let db = Database::open_in_memory().unwrap();
        let failed = db.tx().unwrap();
        db.set_setting("k", "v").unwrap();
        drop(failed);
        assert_eq!(db.take_committed(), Refresh::NONE);
        // A nested write undone inside a kept one: only the kept part.
        let outer = db.tx().unwrap();
        db.set_setting("k", "w").unwrap();
        let inner = db.tx().unwrap();
        db.insert_label("Yoga").unwrap();
        drop(inner);
        outer.commit().unwrap();
        assert_eq!(db.take_committed(), Refresh::SETUP);
    }

    // ── EventKind wire-format round trip ─────────────────────────────────────
    //
    // The typed EventKind enum is the in-process API; the wire format
    // is still the string stored in `events.kind`. as_db_str/from_db_str
    // must be inverses for every variant — drift between them is a
    // silent sync-data-loss bug exactly the EventKind enum was added
    // to prevent.

    #[test]
    fn event_kinds_keep_their_wire_strings() {
        let wire = [
            (EventKind::SessionInsert, "session_insert"),
            (EventKind::SessionUpdate, "session_update"),
            (EventKind::SessionDelete, "session_delete"),
            (EventKind::LabelInsert, "label_insert"),
            (EventKind::LabelRename, "label_rename"),
            (EventKind::LabelDelete, "label_delete"),
            (EventKind::IntervalBellInsert, "interval_bell_insert"),
            (EventKind::IntervalBellUpdate, "interval_bell_update"),
            (EventKind::IntervalBellDelete, "interval_bell_delete"),
            (EventKind::BellSoundInsert, "bell_sound_insert"),
            (EventKind::BellSoundUpdate, "bell_sound_update"),
            (EventKind::BellSoundDelete, "bell_sound_delete"),
            (EventKind::PresetInsert, "preset_insert"),
            (EventKind::PresetUpdate, "preset_update"),
            (EventKind::PresetDelete, "preset_delete"),
            (EventKind::GuidedFileInsert, "guided_file_insert"),
            (EventKind::GuidedFileUpdate, "guided_file_update"),
            (EventKind::GuidedFileDelete, "guided_file_delete"),
            (EventKind::VibrationPatternInsert, "vibration_pattern_insert"),
            (EventKind::VibrationPatternUpdate, "vibration_pattern_update"),
            (EventKind::VibrationPatternDelete, "vibration_pattern_delete"),
            (EventKind::BoxBreathPhaseUpdate, "box_breath_phase_update"),
            (EventKind::SettingChanged, "setting_changed"),
        ];
        assert_eq!(EventKind::ALL.to_vec(), wire.map(|(kind, _)| kind).to_vec());
        for (kind, text) in wire {
            assert_eq!(kind.as_db_str(), text);
            assert_eq!(EventKind::from_db_str(text), Some(kind), "{text}");
        }
    }

    #[test]
    fn event_kind_from_db_str_returns_none_on_unknown_string() {
        // Forward-compat: an event kind a future build understands
        // but this one doesn't must parse as None, so apply_event_record_only
        // records the row and skips dispatch instead of mis-routing it.
        assert_eq!(EventKind::from_db_str("session_archive"), None);
        assert_eq!(EventKind::from_db_str(""), None);
        assert_eq!(EventKind::from_db_str("SESSION_INSERT"), None);
    }

    #[test]
    fn apply_event_with_unknown_kind_records_but_skips_dispatch() {
        // The forward-compat invariant: a kind this build doesn't
        // recognise still lands in the events table (so a later build
        // that knows it can pick it up on cache-schema replay) but
        // doesn't mutate any cache row.
        let db = Database::open_in_memory().unwrap();
        let event = Event {
            event_uuid: "00000000-0000-0000-0000-000000000099".into(),
            lamport_ts: 1,
            device_id: DEVICE_A.into(),
            kind: "session_archive".into(),
            target_id: SESSION_X.into(),
            payload: "{}".into(),
        };
        db.apply_event(&event).unwrap();
        // Row landed in events table.
        let events = db.all_events().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].kind, "session_archive");
        // sessions cache stayed empty.
        assert!(crate::db::list_sessions_from_db(&db).unwrap().is_empty());
    }

    // ── Event log: append + pending + mark_synced (A2.3) ─────────────────────
    //
    // The append-only event log is the single source of truth for all
    // mutations. `append_event` is idempotent on `event_uuid`: receiving
    // the same event twice (e.g. on retry, or from a peer that already
    // forwarded it) is a no-op rather than a constraint error escalated
    // to the caller. `pending_events` is the push-queue contract — sorted
    // by `lamport_ts` so peers see events in causal order.

    #[test]
    fn pending_events_is_empty_on_a_fresh_database() {
        let db = Database::open_in_memory().unwrap();
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn append_event_then_read_back_via_pending_events() {
        let db = Database::open_in_memory().unwrap();
        let event = sample_event(7);
        db.append_event(&event).unwrap();
        let rows = db.pending_events().unwrap();
        assert_eq!(rows.len(), 1);
        let (_, got) = &rows[0];
        assert_eq!(got, &event,
            "appended event must round-trip every field unchanged");
    }

    #[test]
    fn append_event_returns_a_distinct_local_rowid_per_call() {
        // The local rowid is the cache key inside this device — distinct
        // from `event_uuid` (the cross-device identity). Two appends must
        // get two different rowids so callers can address them locally.
        let db = Database::open_in_memory().unwrap();
        let id_a = db.append_event(&sample_event(1)).unwrap();
        let id_b = db.append_event(&sample_event(2)).unwrap();
        assert_ne!(id_a, id_b);
    }

    #[test]
    fn append_event_with_duplicate_uuid_is_idempotent_no_op() {
        // `event_uuid` is UNIQUE — a second insert of the same uuid must
        // succeed silently and NOT create a second row. This makes
        // event delivery at-most-once on the local cache regardless of
        // how often the caller (or a sync retry) submits it.
        let db = Database::open_in_memory().unwrap();
        let event = sample_event(1);
        db.append_event(&event).unwrap();
        let res = db.append_event(&event);
        assert!(res.is_ok(),
            "duplicate-event_uuid append must be a silent no-op, got: {res:?}");
        assert_eq!(db.pending_events().unwrap().len(), 1,
            "duplicate append must not create a second row");
    }

    #[test]
    fn pending_events_orders_by_lamport_ts_ascending() {
        // Peers replay in lamport order to converge on a consistent
        // state. The push queue must hand events out in that same order
        // so a peer with a slow-then-fast connection still gets them
        // monotonically.
        let db = Database::open_in_memory().unwrap();
        // Insert out of order — ts 5, then 1, then 3.
        db.append_event(&sample_event(5)).unwrap();
        db.append_event(&sample_event(1)).unwrap();
        db.append_event(&sample_event(3)).unwrap();
        let timestamps: Vec<i64> = db.pending_events().unwrap()
            .iter().map(|(_, e)| e.lamport_ts).collect();
        assert_eq!(timestamps, vec![1, 3, 5]);
    }

    #[test]
    fn the_winner_of_a_target_is_found_without_sorting() {
        let db = Database::open_in_memory().unwrap();
        let plan: Vec<String> = db
            .query_rows(&format!("EXPLAIN QUERY PLAN {LATEST_MUTATE}"), params!["t", "a", "b", "c"], |r| r.get(3))
            .unwrap();
        assert!(!plan.iter().any(|step| step.contains("TEMP B-TREE")), "{plan:?}");
        assert!(
            plan.iter().filter(|step| step.contains("events")).all(|step| step.contains("SEARCH events USING INDEX events_target_ts_idx (target_id=?")),
            "{plan:?}",
        );
        // The delete check reads only the events at the winner's clock or later.
        assert!(plan.iter().any(|step| step.contains("(target_id=? AND lamport_ts>?)")), "{plan:?}");
    }

    #[test]
    fn a_delete_with_the_same_clock_as_an_edit_wins() {
        // Either order, and the edit from the larger device id.
        for events in [
            [synth_label_delete("l-1", 5, DEVICE_A), synth_label_insert("l-1", 5, DEVICE_B, "Zen")],
            [synth_label_insert("l-1", 5, DEVICE_B, "Zen"), synth_label_delete("l-1", 5, DEVICE_A)],
        ] {
            let db = Database::open_in_memory().unwrap();
            for event in &events {
                db.apply_event(event).unwrap();
            }
            assert!(crate::db::list_labels_from_db(&db).unwrap().is_empty());
        }
    }

    #[test]
    fn mark_events_synced_marks_a_single_id() {
        let db = Database::open_in_memory().unwrap();
        let id_a = db.append_event(&sample_event(1)).unwrap();
        let _id_b = db.append_event(&sample_event(2)).unwrap();
        db.mark_events_synced(&[id_a]).unwrap();
        let pending: Vec<i64> = db.pending_events().unwrap()
            .iter().map(|(_, e)| e.lamport_ts).collect();
        assert_eq!(pending, vec![2],
            "synced event must drop out of the pending list");
    }

    #[test]
    fn mark_events_synced_unknown_id_is_a_silent_no_op() {
        // Defensive: a stale id from a partial sync attempt must not
        // panic or surface an error. SQLite UPDATE on no-match is
        // already a no-op; the wrapper preserves that.
        let db = Database::open_in_memory().unwrap();
        db.append_event(&sample_event(1)).unwrap();
        let res = db.mark_events_synced(&[999]);
        assert!(res.is_ok());
        assert_eq!(db.pending_events().unwrap().len(), 1,
            "the existing event must still be pending — nothing was marked");
    }

    #[test]
    fn mark_events_synced_batch_marks_every_provided_id() {
        // The batch variant must produce the same end state as a
        // single-id mark — exercised by the bulk-push path to flip
        // every event in a successful batch in a single transaction.
        let db = Database::open_in_memory().unwrap();
        let id_a = db.append_event(&sample_event(1)).unwrap();
        let id_b = db.append_event(&sample_event(2)).unwrap();
        let id_c = db.append_event(&sample_event(3)).unwrap();
        db.mark_events_synced(&[id_a, id_c]).unwrap();
        let pending = db.pending_events().unwrap();
        assert_eq!(pending.len(), 1, "only the un-marked event remains pending");
        assert_eq!(pending[0].0, id_b,
            "the un-marked event is the one whose id wasn't in the batch");
    }

    #[test]
    fn mark_events_synced_empty_slice_is_a_silent_no_op() {
        // Don't crash on the no-work path. The bulk push only calls
        // this when at least one event was pushed, but defending
        // against the empty input is cheap and removes a footgun.
        let db = Database::open_in_memory().unwrap();
        db.append_event(&sample_event(1)).unwrap();
        db.mark_events_synced(&[]).unwrap();
        assert_eq!(db.pending_events().unwrap().len(), 1,
            "the existing event must remain pending — nothing was asked of us");
    }

    #[test]
    fn mark_events_synced_is_atomic_across_the_batch() {
        // The batch runs inside one transaction. Verifies that the
        // mid-batch state isn't visible to a concurrent reader: either
        // all rows are marked or none. Hard to test fully without a
        // second connection — we check the post-condition.
        let db = Database::open_in_memory().unwrap();
        let ids: Vec<i64> = (1..=10)
            .map(|i| db.append_event(&sample_event(i)).unwrap())
            .collect();
        db.mark_events_synced(&ids).unwrap();
        assert!(db.pending_events().unwrap().is_empty(),
            "every event in the batch must be marked synced");
    }

    #[test]
    fn mark_events_synced_ignores_unknown_ids_among_known_ones() {
        // Same defensive shape as the single-id variant: a stale id
        // mixed in with valid ones doesn't poison the batch.
        let db = Database::open_in_memory().unwrap();
        let id_real = db.append_event(&sample_event(1)).unwrap();
        let result = db.mark_events_synced(&[id_real, 99_999]);
        assert!(result.is_ok());
        assert!(db.pending_events().unwrap().is_empty(),
            "the real event must still be marked synced");
    }

    // ── flag_all_events_unsynced — "push local" recovery primitive ─────

    #[test]
    fn flag_all_events_unsynced_marks_every_synced_event_pending() {
        // The "push local up" recovery path needs every authored
        // event to be re-pushed as a single fresh batch. Flipping
        // synced=0 across the table puts them all back into
        // pending_events.
        let db = Database::open_in_memory().unwrap();
        let id_a = db.append_event(&sample_event(1)).unwrap();
        let id_b = db.append_event(&sample_event(2)).unwrap();
        db.mark_events_synced(&[id_a, id_b]).unwrap();
        assert!(db.pending_events().unwrap().is_empty());

        db.flag_all_events_unsynced().unwrap();
        let pending = db.pending_events().unwrap();
        assert_eq!(pending.len(), 2,
            "every authored event must be back in pending");
    }

    #[test]
    fn flag_all_events_unsynced_is_a_no_op_on_already_pending_events() {
        // Already-pending rows must stay pending — the operation is
        // idempotent. (SQLite UPDATE WHERE matches no rows is fine,
        // but we shouldn't accidentally clobber other state.)
        let db = Database::open_in_memory().unwrap();
        let _ = db.append_event(&sample_event(1)).unwrap();
        let _ = db.append_event(&sample_event(2)).unwrap();
        let count_before = db.pending_events().unwrap().len();
        db.flag_all_events_unsynced().unwrap();
        assert_eq!(db.pending_events().unwrap().len(), count_before);
    }

    #[test]
    fn flag_all_events_unsynced_on_an_empty_log_is_a_silent_no_op() {
        // Defensive: never-synced device, empty events table. Don't
        // crash; subsequent assertions about pending_events stay valid.
        let db = Database::open_in_memory().unwrap();
        db.flag_all_events_unsynced().unwrap();
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn flag_all_events_unsynced_does_not_touch_other_tables() {
        // Defensive: the operation is scoped to the synced flag.
        // Sessions, labels, settings, and known_remote_files must
        // survive untouched — only the events table changes.
        let db = Database::open_in_memory().unwrap();
        db.append_event(&sample_event(1)).unwrap();
        let label_id = db.insert_label("focus").unwrap().id;
        db.set_setting("k", "v").unwrap();
        db.record_known_remote(Known::Files, "a").unwrap();
        let labels_before = crate::db::list_labels_from_db(&db).unwrap().len();

        db.flag_all_events_unsynced().unwrap();

        assert_eq!(crate::db::list_labels_from_db(&db).unwrap().len(), labels_before);
        assert!(crate::db::list_labels_from_db(&db).unwrap().iter().any(|l| l.id == label_id));
        assert_eq!(db.get_setting("k", "default").unwrap(), "v");
        assert!(db.known_remote(Known::Files).unwrap().contains("a"),
            "known_remote_files must be left alone — the caller wipes it \
             explicitly when needed");
    }

    // ── wipe_local_event_log — "wipe local" recovery primitive ─────────

    #[test]
    fn wipe_local_event_log_clears_user_content_but_keeps_bundled_rows() {
        // The "wipe local to match remote" recovery deletes every
        // user-content table whose source-of-truth is the event log,
        // plus both dedup trackers. After the wipe, the local DB
        // looks like a freshly-initialised one minus settings/device.
        let db = Database::open_in_memory().unwrap();
        db.append_event(&sample_event(1)).unwrap();
        db.insert_label("focus").unwrap();
        db.insert_session(&Session {
            start_iso: "2026-04-30T10:00:00".into(),
            duration_secs: 600,
            label_id: None,
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        db.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::Interval, time: crate::bells::BellTime::new(5, crate::bells::TimeUnit::Min), ..crate::db::IntervalBell::new_default() }).unwrap();
        db.insert_bell_sound("Custom", "/p/c.wav", false, "audio/wav", BellSoundCategory::General).unwrap();
        db.insert_preset("Sitting", SessionMode::Timer, r#"{}"#).unwrap();
        db.insert_guided_file_with_uuid("gf-1", "Track", "/p/t.ogg", 300, false).unwrap();
        db.insert_vibration_pattern("Custom Pulse", 200, &[1.0, 0.0], ChartKind::Bar, false).unwrap();
        db.insert_bell_sound("Bundled", "/p/b.wav", true, "audio/wav", BellSoundCategory::General).unwrap();
        db.insert_vibration_pattern("Bundled Pulse", 200, &[1.0, 0.0], ChartKind::Bar, true).unwrap();
        db.set_box_breath_phase(Phase::In, false, SignalMode::Sound, "x", "y", crate::bell_volume::BellVolume::default()).unwrap();
        db.record_known_remote(Known::Files, "a").unwrap();
        db.record_known_remote(Known::Sounds, "bs-1").unwrap();
        // Sanity: rows present before wipe.
        assert!(!db.pending_events().unwrap().is_empty());
        assert!(!crate::db::list_labels_from_db(&db).unwrap().is_empty());
        assert!(!crate::db::list_sessions_from_db(&db).unwrap().is_empty());
        assert!(!db.list_interval_bells().unwrap().is_empty());
        assert!(!db.list_bell_sounds().unwrap().is_empty());
        assert!(!crate::db::list_presets_from_db(&db).unwrap().is_empty());
        assert!(!crate::db::list_guided_files_from_db(&db).unwrap().is_empty());
        assert!(!crate::db::list_vibration_patterns_from_db(&db).unwrap().is_empty());
        assert!(!db.known_remote(Known::Files).unwrap().is_empty());
        assert!(!db.known_remote(Known::Sounds).unwrap().is_empty());

        db.wipe_local_event_log().unwrap();

        let kept: Vec<String> = db.query_rows("SELECT DISTINCT target_id FROM events", [], |r| r.get(0)).unwrap();
        let bundled: Vec<String> = db.query_rows(
            "SELECT uuid FROM bell_sounds UNION ALL SELECT uuid FROM vibration_patterns", [], |r| r.get(0)).unwrap();
        assert!(kept.iter().all(|t| bundled.contains(t)), "only the kept rows' events stay: {kept:?}");
        assert!(crate::db::list_labels_from_db(&db).unwrap().is_empty(),
            "labels table must be empty");
        assert!(crate::db::list_sessions_from_db(&db).unwrap().is_empty(),
            "sessions table must be empty");
        assert!(db.list_interval_bells().unwrap().is_empty(),
            "interval_bells table must be empty");
        // Bundled rows ship with the app and are seeded only once, so
        // the wipe keeps them; only the user's own ones go.
        let sounds: Vec<_> = db.list_bell_sounds().unwrap().into_iter().map(|b| b.name).collect();
        assert_eq!(sounds, ["Bundled"]);
        assert!(crate::db::list_presets_from_db(&db).unwrap().is_empty(),
            "presets table must be empty");
        assert!(crate::db::list_guided_files_from_db(&db).unwrap().is_empty(),
            "guided_files table must be empty");
        let patterns: Vec<_> = crate::db::list_vibration_patterns_from_db(&db).unwrap()
            .into_iter().map(|p| p.name).collect();
        assert_eq!(patterns, ["Bundled Pulse"]);
        assert!(db.known_remote(Known::Files).unwrap().is_empty(),
            "file dedup tracker must be empty");
        assert!(db.known_remote(Known::Sounds).unwrap().is_empty(),
            "sound dedup tracker must be empty");
    }

    /// Every column of every sound and pattern row, one string a row.
    fn bundled_snapshot(db: &Database) -> Vec<String> {
        let mut rows = Vec::new();
        for table in ["bell_sounds", "vibration_patterns"] {
            let mut stmt = db.conn.prepare(&format!("SELECT * FROM {table} ORDER BY uuid")).unwrap();
            let n = stmt.column_count();
            let mut found = stmt.query([]).unwrap();
            while let Some(row) = found.next().unwrap() {
                let cells: Vec<String> = (0..n).map(|i| format!("{:?}", row.get::<_, rusqlite::types::Value>(i).unwrap())).collect();
                rows.push(cells.join("|"));
            }
        }
        rows
    }

    #[test]
    fn after_wipe_local_every_row_is_the_rebuild_of_its_events() {
        let db = Database::open_in_memory().unwrap();
        db.seed_bundled_bell_sounds(|file| format!("/bundled/{file}")).unwrap();
        db.seed_bundled_vibration_patterns().unwrap();
        db.update_vibration_pattern(BUNDLED_PATTERN_PULSE_UUID, "Pulse Slow", 900, &[1.0, 0.0], ChartKind::Line).unwrap();
        db.insert_vibration_pattern("Mine", 200, &[1.0], ChartKind::Bar, false).unwrap();
        db.wipe_local_event_log().unwrap();
        let before = bundled_snapshot(&db);
        assert!(before.iter().any(|row| row.contains("Pulse Slow")), "{before:?}");
        let sounds: Vec<String> = db.query_rows("SELECT uuid FROM bell_sounds", [], |r| r.get(0)).unwrap();
        let patterns: Vec<String> = db.query_rows("SELECT uuid FROM vibration_patterns", [], |r| r.get(0)).unwrap();
        for uuid in &sounds { db.recompute_for(EntityKind::BellSound, uuid).unwrap(); }
        for uuid in &patterns { db.recompute_for(EntityKind::VibrationPattern, uuid).unwrap(); }
        assert_eq!(bundled_snapshot(&db), before);
    }

    #[test]
    fn an_edit_after_wipe_local_beats_the_kept_history() {
        let (db, peer) = (Database::open_in_memory().unwrap(), Database::open_in_memory().unwrap());
        db.seed_bundled_vibration_patterns().unwrap();
        for _ in 0..5 { db.bump_lamport_clock().unwrap(); }
        db.update_vibration_pattern(BUNDLED_PATTERN_PULSE_UUID, "Pulse Slow", 900, &[1.0, 0.0], ChartKind::Line).unwrap();
        push(&db, &peer);
        db.wipe_local_event_log().unwrap();
        db.update_vibration_pattern(BUNDLED_PATTERN_PULSE_UUID, "Pulse Fast", 300, &[1.0, 0.0], ChartKind::Line).unwrap();
        push(&db, &peer);
        for d in [&db, &peer] {
            let name: String = d.conn.query_row("SELECT name FROM vibration_patterns WHERE uuid = ?1", [BUNDLED_PATTERN_PULSE_UUID], |r| r.get(0)).unwrap();
            assert_eq!(name, "Pulse Fast");
        }
    }

    #[test]
    fn after_wipe_local_a_peers_same_named_pattern_stays_beside_the_bundled_one() {
        let (db, peer) = (Database::open_in_memory().unwrap(), Database::open_in_memory().unwrap());
        db.seed_bundled_vibration_patterns().unwrap();
        db.wipe_local_event_log().unwrap();
        let before = bundled_snapshot(&db);
        peer.insert_vibration_pattern("Pulse", 100, &[0.5], ChartKind::Bar, false).unwrap();
        push(&peer, &db);
        let pulses: Vec<bool> = db.query_rows("SELECT is_bundled FROM vibration_patterns WHERE name = 'Pulse' ORDER BY is_bundled", [], |r| r.get(0)).unwrap();
        assert_eq!(pulses, [false, true]);
        let after: Vec<String> = bundled_snapshot(&db).into_iter().filter(|row| before.contains(row)).collect();
        assert_eq!(after, before, "the bundled rows are unchanged");
    }

    #[test]
    fn wipe_local_event_log_keeps_box_breath_phases_seeded_at_defaults() {
        // Box-Breath mode requires the 4 phase rows to render. Wipe
        // clears any user-customised rows but the seed re-runs inline
        // so the mode stays usable post-wipe even before sync replay.
        let db = Database::open_in_memory().unwrap();
        db.seed_box_breath_phases().unwrap();
        db.set_box_breath_phase(
            Phase::In, true, SignalMode::Vibration, "u-x", "u-y",
            crate::bell_volume::BellVolume::default(),
        ).unwrap();

        db.wipe_local_event_log().unwrap();

        let phases = db.list_box_breath_phases().unwrap();
        assert_eq!(phases.len(), 4,
            "all four phases re-seeded with defaults after wipe");
        let in_phase = phases.iter()
            .find(|p| p.phase == Phase::In).unwrap();
        assert!(!in_phase.enabled,
            "default enabled=false overwrote user's customised enabled=true");
        assert_eq!(in_phase.signal_mode, SignalMode::Sound,
            "default signal_mode overwrote user's customisation");
    }

    #[test]
    fn wipe_local_event_log_preserves_settings() {
        // User preferences (end_sound, weekly_goal, vibrate, etc.) are
        // independent of the event log we're discarding. The user
        // explicitly chose "wipe content"; their UI prefs should not
        // surprise-reset.
        let db = Database::open_in_memory().unwrap();
        db.set_setting("end_sound", "bowl").unwrap();
        db.set_setting("weekly_goal_mins", "150").unwrap();

        db.wipe_local_event_log().unwrap();

        assert_eq!(db.get_setting("end_sound", "fallback").unwrap(), "bowl");
        assert_eq!(db.get_setting("weekly_goal_mins", "0").unwrap(), "150");
    }

    #[test]
    fn wipe_local_event_log_keeps_the_local_folder() {
        // Nothing can pull local-folder rows back from the server.
        let db = Database::open_in_memory().unwrap();
        db.set_local_folder("/music").unwrap();
        db.apply_local_scan(
            "/music",
            &crate::db::test_helpers::found(&["a.ogg"]),
        )
        .unwrap();
        let id = crate::db::list_local_files_from_db(&db, "/music").unwrap()[0].id;
        db.set_local_file_starred(id, true).unwrap();
        db.conn.execute("UPDATE local_guided_files SET play_count = 4", []).unwrap();

        db.wipe_local_event_log().unwrap();

        assert_eq!(crate::db::local_folder_from_db(&db).unwrap().as_deref(), Some("/music"));
        let files = crate::db::list_local_files_from_db(&db, "/music").unwrap();
        assert_eq!(files.len(), 1);
        assert!(files[0].is_starred);
        assert_eq!(files[0].play_count, 4);
    }

    #[test]
    fn wipe_local_event_log_preserves_sync_state() {
        // The configured Nextcloud account (URL, username) must
        // survive — the user is wiping local state to converge with
        // the same remote. Re-entering the URL would be a friction
        // surprise.
        let db = Database::open_in_memory().unwrap();
        db.set_sync_state("nextcloud_url", "https://nc.example/").unwrap();
        db.set_sync_state("nextcloud_username", "alice").unwrap();

        db.wipe_local_event_log().unwrap();

        assert_eq!(
            db.get_sync_state("nextcloud_url", "").unwrap(),
            "https://nc.example/");
        assert_eq!(
            db.get_sync_state("nextcloud_username", "").unwrap(),
            "alice");
    }

    #[test]
    fn wipe_local_event_log_preserves_device_id() {
        // Device identity persists across wipes. Resetting device_id
        // would create a new identity for the same physical device,
        // confusing peers' replay.
        let db = Database::open_in_memory().unwrap();
        let device_before = db.device_id().to_string();

        db.wipe_local_event_log().unwrap();

        assert_eq!(db.device_id(), device_before,
            "device_id must survive wipe — it's this device's identity");
    }

    #[test]
    fn wipe_local_event_log_resets_lamport_clock_to_zero() {
        // The wipe is the "remote data lost — restart from blank"
        // recovery primitive. Lamport-causal ordering says a value
        // of N means "this happened after observing N prior events";
        // after wipe those events are gone locally. Leaving the clock
        // at N would have the next emit author lamport N+1 with no
        // preceding events to justify the timestamp, growing drift
        // forever. A re-pull from a peer advances the clock past the
        // peer's max via observe_remote_lamport anyway, so resetting
        // costs nothing in the typical recovery flow.
        let db = Database::open_in_memory().unwrap();
        for _ in 0..5 { db.bump_lamport_clock().unwrap(); }
        assert!(db.lamport_clock().unwrap() > 0,
            "precondition: clock is non-zero before wipe");

        db.wipe_local_event_log().unwrap();

        assert_eq!(db.lamport_clock().unwrap(), 0,
            "lamport_clock must reset to 0 — events justifying its value are gone");
    }

    #[test]
    fn wipe_local_event_log_is_idempotent_on_an_empty_database() {
        // Defensive: never-authored device, fresh DB. Don't crash.
        let db = Database::open_in_memory().unwrap();
        db.wipe_local_event_log().unwrap();
        db.wipe_local_event_log().unwrap();
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn wipe_local_event_log_clears_session_in_progress() {
        // Wipe is the "local copy is wrong, throw it away and pull
        // from remote" recovery. An in-progress snapshot is device-
        // local state derived from local activity; if we keep it
        // around, the next launch would auto-finalise it into a
        // phantom session that no peer ever saw, polluting the
        // post-recovery sync state. Wipe must take it.
        let db = Database::open_in_memory().unwrap();
        let snapshot = crate::db::SessionInProgress {
            start_iso: "2026-05-13T10:00:00".into(),
            accumulated_secs: 600,
            mode: SessionMode::Timer,
            guided_file_name: None,
            label_id: None,
            guided_file_uuid: None,
        };
        db.set_session_in_progress(&snapshot).unwrap();
        assert!(db.get_session_in_progress().unwrap().is_some());

        db.wipe_local_event_log().unwrap();
        assert!(db.get_session_in_progress().unwrap().is_none(),
            "wipe must drop the in-progress snapshot");
    }

    #[test]
    fn wipe_local_event_log_followed_by_authoring_creates_a_fresh_event() {
        // After wipe, normal authoring must work. The empty events
        // table accepts new inserts; pending_events sees the new row.
        let db = Database::open_in_memory().unwrap();
        db.append_event(&sample_event(1)).unwrap();
        db.wipe_local_event_log().unwrap();

        db.insert_session(&Session {
            start_iso: "2026-04-30T11:00:00".into(),
            duration_secs: 300,
            label_id: None,
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        assert_eq!(crate::db::list_sessions_from_db(&db).unwrap().len(), 1);
        assert!(!db.pending_events().unwrap().is_empty(),
            "the new authoring must produce a pending event");
    }

    #[test]
    fn pending_events_excludes_synced_rows() {
        // After every event has been synced, pending_events is empty
        // again. Documents the boundary case of "fully caught up".
        let db = Database::open_in_memory().unwrap();
        let id_a = db.append_event(&sample_event(1)).unwrap();
        let id_b = db.append_event(&sample_event(2)).unwrap();
        db.mark_events_synced(&[id_a]).unwrap();
        db.mark_events_synced(&[id_b]).unwrap();
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn append_event_persists_across_database_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("events.db");
        let event = sample_event(42);
        {
            let db = Database::open(&path).unwrap();
            db.append_event(&event).unwrap();
        }
        let db = Database::open(&path).unwrap();
        let rows = db.pending_events().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(&rows[0].1, &event);
    }

    // ── B1.0: events carry target_id for fast lookup ─────────────────────────
    //
    // Replay queries need to find "all events affecting target X" cheaply.
    // Parsing the JSON payload in SQL is awkward, so each event also
    // stores the affected row's identity in a denormalised `target_id`
    // column — for sessions/labels the cross-device uuid, for settings
    // the key.

    #[test]
    fn session_insert_event_target_id_is_the_session_uuid() {
        let db = Database::open_in_memory().unwrap();
        db.insert_session(&Session {
            start_iso: "2026-04-30T10:00:00".to_string(),
            duration_secs: 600,
            label_id: None,
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        let row_uuid = crate::db::list_sessions_from_db(&db).unwrap()[0].1.uuid.clone();
        let events = db.pending_events().unwrap();
        assert_eq!(events[0].1.target_id, row_uuid);
    }

    #[test]
    fn session_delete_event_target_id_is_the_session_uuid() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_session(&Session {
            start_iso: "2026-04-30T10:00:00".to_string(),
            duration_secs: 600,
            label_id: None,
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        let row_uuid = crate::db::list_sessions_from_db(&db).unwrap()[0].1.uuid.clone();
        drain_events(&db);
        db.delete_sessions(&[id]).unwrap();
        let events = db.pending_events().unwrap();
        assert_eq!(events[0].1.target_id, row_uuid);
    }

    #[test]
    fn label_insert_event_target_id_is_the_label_uuid() {
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Morning").unwrap();
        let row_uuid = crate::db::list_labels_from_db(&db).unwrap()[0].uuid.clone();
        let events = db.pending_events().unwrap();
        assert_eq!(events[0].1.target_id, row_uuid);
    }

    #[test]
    fn setting_changed_event_target_id_is_the_setting_key() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("daily_goal_minutes", "20").unwrap();
        let events = db.pending_events().unwrap();
        assert_eq!(events[0].1.target_id, "daily_goal_minutes",
            "settings have no uuid; the key acts as cross-device identity");
    }

    // ── B2: replay_events ─────────────────────────────────────────────────────
    //
    // Bulk applier for incoming sync batches. Sorts the slice by
    // (lamport_ts ASC, device_id ASC, event_uuid ASC) for a stable
    // deterministic order, then dispatches each through apply_event's
    // recompute path. Idempotent on event_uuid, order-independent
    // because apply_event itself is.

    #[test]
    fn replay_events_with_empty_slice_is_a_noop() {
        let db = Database::open_in_memory().unwrap();
        db.replay_events(&[]).unwrap();
        assert!(crate::db::list_sessions_from_db(&db).unwrap().is_empty());
        assert!(crate::db::list_labels_from_db(&db).unwrap().is_empty());
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn replay_events_with_one_event_matches_apply_event_alone() {
        let db = Database::open_in_memory().unwrap();
        let event = synth_session_insert(
            SESSION_X, 5, DEVICE_A,
            "2026-04-30T10:00:00", 600,
            None, None, SessionMode::Timer,
        );
        db.replay_events(std::slice::from_ref(&event)).unwrap();
        let rows = crate::db::list_sessions_from_db(&db).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].1.uuid, SESSION_X);
    }

    #[test]
    fn replay_events_converges_regardless_of_input_order() {
        // The same event set in two different orders must produce the
        // same final cache state. This is the core convergence property.
        let session_b = "33333333-3333-4333-8333-333333333333";
        let events = vec![
            synth_session_insert(SESSION_X, 1, DEVICE_A,
                "S-X", 100, None, None, SessionMode::Timer),
            synth_session_insert(session_b, 2, DEVICE_A,
                "S-B", 200, None, None, SessionMode::Timer),
            synth_session_update(SESSION_X, 5, DEVICE_A,
                "S-X-edited", 150, None, Some("edit"), SessionMode::Timer),
            synth_session_delete(session_b, 6, DEVICE_A),
        ];

        let db_in_order = Database::open_in_memory().unwrap();
        db_in_order.replay_events(&events).unwrap();

        let mut shuffled = events.clone();
        shuffled.reverse();
        let db_reversed = Database::open_in_memory().unwrap();
        db_reversed.replay_events(&shuffled).unwrap();

        let in_order = crate::db::list_sessions_from_db(&db_in_order).unwrap();
        let reversed = crate::db::list_sessions_from_db(&db_reversed).unwrap();
        assert_eq!(in_order.len(), 1, "session_b must be tombstoned away");
        assert_eq!(in_order.len(), reversed.len(),
            "convergence: same event set yields same row count regardless of order");
        assert_eq!(in_order[0].1.uuid, reversed[0].1.uuid);
        assert_eq!(in_order[0].1.start_iso, reversed[0].1.start_iso);
        assert_eq!(in_order[0].1.duration_secs, reversed[0].1.duration_secs);
        assert_eq!(in_order[0].1.notes, reversed[0].1.notes);
    }

    #[test]
    fn replay_events_dedups_duplicate_event_uuids() {
        // Same Event present twice in the input slice must be applied
        // only once — no double row, no error. Real-world cause:
        // overlapping pull windows or peer-forwarded duplicates.
        let db = Database::open_in_memory().unwrap();
        let event = synth_session_insert(
            SESSION_X, 5, DEVICE_A,
            "2026-04-30T10:00:00", 600,
            None, None, SessionMode::Timer,
        );
        db.replay_events(&[event.clone(), event]).unwrap();
        assert_eq!(crate::db::list_sessions_from_db(&db).unwrap().len(), 1);
    }

    #[test]
    fn replay_events_two_devices_authoring_independently_merges_both() {
        // Realistic scenario: two devices author concurrently, then each
        // pulls the other's events. After cross-replay both DBs have the
        // union of both devices' inserts.
        let device_a = Database::open_in_memory().unwrap();
        let device_b = Database::open_in_memory().unwrap();

        device_a.insert_session(&Session {
            start_iso: "2026-04-30T10:00:00".to_string(),
            duration_secs: 600, label_id: None, notes: Some("from A".to_string()),
            mode: SessionMode::Timer, uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        device_b.insert_session(&Session {
            start_iso: "2026-04-30T18:00:00".to_string(),
            duration_secs: 1200, label_id: None, notes: Some("from B".to_string()),
            mode: SessionMode::Timer, uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();

        let events_a: Vec<Event> = device_a.pending_events().unwrap()
            .into_iter().map(|(_, e)| e).collect();
        let events_b: Vec<Event> = device_b.pending_events().unwrap()
            .into_iter().map(|(_, e)| e).collect();

        device_a.replay_events(&events_b).unwrap();
        device_b.replay_events(&events_a).unwrap();

        let sessions_a = crate::db::list_sessions_from_db(&device_a).unwrap();
        let sessions_b = crate::db::list_sessions_from_db(&device_b).unwrap();
        assert_eq!(sessions_a.len(), 2);
        assert_eq!(sessions_b.len(), 2);

        let notes_a: std::collections::HashSet<_> = sessions_a.iter()
            .filter_map(|(_, s)| s.notes.clone()).collect();
        let notes_b: std::collections::HashSet<_> = sessions_b.iter()
            .filter_map(|(_, s)| s.notes.clone()).collect();
        let expected: std::collections::HashSet<_> = ["from A", "from B"]
            .iter().map(std::string::ToString::to_string).collect();
        assert_eq!(notes_a, expected);
        assert_eq!(notes_b, expected,
            "after cross-replay, both devices must hold the same union of events");
    }

    #[test]
    fn replay_events_idempotent_under_repeat_application() {
        // Replaying the same batch twice produces the same state as
        // replaying it once. Important for sync reliability — a partial
        // sync that retries the whole batch must not corrupt state.
        let device_a = Database::open_in_memory().unwrap();
        let device_b = Database::open_in_memory().unwrap();
        for i in 0..3 {
            device_a.insert_session(&Session {
                start_iso: format!("2026-04-3{i}T10:00:00"),
                duration_secs: 600, label_id: None, notes: None,
                mode: SessionMode::Timer, uuid: crate::db::SessionUuid::new(""),
                guided_file_uuid: None,
                guided_file_name: None,
            }).unwrap();
        }
        let events: Vec<Event> = device_a.pending_events().unwrap()
            .into_iter().map(|(_, e)| e).collect();
        device_b.replay_events(&events).unwrap();
        let after_first = crate::db::list_sessions_from_db(&device_b).unwrap();
        device_b.replay_events(&events).unwrap();
        let after_second = crate::db::list_sessions_from_db(&device_b).unwrap();
        assert_eq!(after_first.len(), after_second.len());
        assert_eq!(after_first, after_second,
            "second replay of the same batch must be a no-op on the cache");
    }

    // ── Lamport observation rule on apply_event (regression) ────────────────
    //
    // Lamport observation rule (see "Implementation pointers" in
    // EVENTS.md): lamport = max(lamport, remote.lamport) + 1.
    // apply_event must advance the local clock for fresh events so a
    // follow-up local write strictly orders after what we just
    // observed. Skipped for duplicates (only first observation counts).

    #[test]
    fn apply_event_advances_local_lamport_when_observing_a_higher_remote_event() {
        // Local clock starts at 0. We see a remote event tagged
        // lamport=10 from a different device. After applying, our
        // local clock must be max(0,10)+1 = 11 — so any event we
        // author next will sort strictly after the observed one.
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.lamport_clock().unwrap(), 0);
        db.apply_event(&synth_session_insert(
            SESSION_X, 10, DEVICE_A,
            "2026-04-30T10:00:00", 600,
            None, None, SessionMode::Timer,
        )).unwrap();
        assert_eq!(db.lamport_clock().unwrap(), 11,
            "observation rule: local must jump to max(local, remote)+1");
    }

    #[test]
    fn apply_event_advances_local_lamport_even_when_local_is_already_ahead() {
        // Local has done lots of work (clock at 50). Remote observation
        // at lamport=10 must still advance to max(50,10)+1=51 — every
        // observation strictly increases the clock so no two events
        // ever share a (lamport, device_id) pair on the same device.
        let db = Database::open_in_memory().unwrap();
        for _ in 0..50 { db.bump_lamport_clock().unwrap(); }
        assert_eq!(db.lamport_clock().unwrap(), 50);
        db.apply_event(&synth_session_insert(
            SESSION_X, 10, DEVICE_A,
            "_", 1, None, None, SessionMode::Timer,
        )).unwrap();
        assert_eq!(db.lamport_clock().unwrap(), 51);
    }

    #[test]
    fn pulling_back_our_own_lost_events_advances_the_clock_past_them() {
        // After Wipe Local (clock reset to 0) or an old DB backup, the
        // pull brings back events this device authored at a higher
        // lamport. The next local edit must still order after them,
        // or it loses to our own stale edit on every device.
        let db = Database::open_in_memory().unwrap();
        let our_device_id = db.device_id().to_string();
        let our_event = synth_session_insert(
            SESSION_X, 999, &our_device_id,
            "_", 1, None, None, SessionMode::Timer,
        );
        db.apply_event(&our_event).unwrap();
        assert!(db.lamport_clock().unwrap() > 999,
            "a newly seen event of ours must advance the clock past it");
        let after_first = db.lamport_clock().unwrap();
        db.apply_event(&our_event).unwrap();
        assert_eq!(db.lamport_clock().unwrap(), after_first,
            "re-applying the same event must not bump again");
    }

    #[test]
    fn a_remote_event_with_an_absurd_lamport_is_skipped_not_recorded() {
        // One corrupt or hostile batch must not push the clock to the
        // edge of i64: a few writes later it would overflow and every
        // local save would fail on every device that pulled it.
        let db = Database::open_in_memory().unwrap();
        let before = db.lamport_clock().unwrap();
        let event = synth_session_insert(
            SESSION_X, 9_223_372_036_854_775_800, DEVICE_A,
            "_", 1, None, None, SessionMode::Timer,
        );
        db.apply_event(&event).unwrap();
        assert_eq!(db.lamport_clock().unwrap(), before);
        assert!(!db.known_event_uuids().unwrap().contains(&event.event_uuid));
        for _ in 0..10 {
            db.bump_lamport_clock().unwrap();
        }
    }

    #[test]
    fn apply_event_does_not_advance_local_lamport_on_duplicate_remote_observation() {
        // Receiving the same event twice — e.g. overlapping pull
        // windows or peer-forwarded duplicates — must only bump the
        // clock once. The bump is per *new observation*, not per call.
        let db = Database::open_in_memory().unwrap();
        let event = synth_session_insert(
            SESSION_X, 10, DEVICE_A,
            "_", 1, None, None, SessionMode::Timer,
        );
        db.apply_event(&event).unwrap();
        let after_first = db.lamport_clock().unwrap();
        db.apply_event(&event).unwrap();
        let after_second = db.lamport_clock().unwrap();
        assert_eq!(after_first, after_second,
            "second observation of the same event_uuid must not bump");
    }

    #[test]
    fn local_writes_after_observing_a_remote_event_strictly_order_after_it() {
        // The end-to-end correctness property: a write authored after
        // observing a remote event must have a strictly larger
        // lamport_ts than the remote event. Without the observation
        // rule, a slow local clock would author "in the past" and
        // peers would resolve it as the older write — wrong.
        let db = Database::open_in_memory().unwrap();
        // Remote event at lamport=20 lands on a fresh local DB.
        db.apply_event(&synth_session_insert(
            SESSION_X, 20, DEVICE_A,
            "remote", 100, None, None, SessionMode::Timer,
        )).unwrap();
        // Now author a local session. Its event must have lamport > 20.
        db.insert_session(&Session {
            start_iso: "local".into(),
            duration_secs: 200,
            label_id: None,
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap();
        let local_event = db.pending_events().unwrap()
            .into_iter()
            .find(|(_, e)| e.kind == "session_insert" && e.device_id == db.device_id())
            .map(|(_, e)| e)
            .expect("local session_insert must be in pending events");
        assert!(local_event.lamport_ts > 20,
            "local event at lamport {} must order strictly after observed remote at 20",
            local_event.lamport_ts);
    }

    #[test]
    fn replay_events_advances_lamport_through_the_observation_rule() {
        // replay_events processes a batch via apply_event_record_only, which
        // includes the observation step. After replaying a batch from
        // a peer whose highest lamport was N, our local clock must be
        // ≥ N+1 so subsequent local writes order after the batch.
        let db = Database::open_in_memory().unwrap();
        let batch = vec![
            synth_session_insert(SESSION_X, 5, DEVICE_A,
                "_", 1, None, None, SessionMode::Timer),
            synth_session_update(SESSION_X, 12, DEVICE_A,
                "_", 1, None, None, SessionMode::Timer),
        ];
        db.replay_events(&batch).unwrap();
        assert!(db.lamport_clock().unwrap() >= 13,
            "after replaying a batch up to lamport 12, local clock must be >= 13, got {}",
            db.lamport_clock().unwrap());
    }

    #[test]
    fn replay_events_handles_mixed_kinds_in_one_batch() {
        // A realistic batch: an insert label, an insert session that
        // references the label, an update session, a delete label, and
        // a settings change. Apply all together and the final cache
        // reflects every conflict-resolution rule.
        let db = Database::open_in_memory().unwrap();
        let events = vec![
            synth_label_insert(LABEL_X, 1, DEVICE_A, "Morning"),
            synth_session_insert(
                SESSION_X, 2, DEVICE_A,
                "10:00", 600, Some(LABEL_X), None, SessionMode::Timer,
            ),
            synth_session_update(
                SESSION_X, 3, DEVICE_A,
                "10:00", 900, Some(LABEL_X), Some("longer"), SessionMode::Timer,
            ),
            synth_label_delete(LABEL_X, 4, DEVICE_A),
            synth_setting_changed("daily_goal", "20", 5, DEVICE_A),
        ];
        db.replay_events(&events).unwrap();

        // Label is gone (deleted at lamport 4 after insert at 1).
        assert!(crate::db::list_labels_from_db(&db).unwrap().is_empty());
        // Session is present with the lamport-3 update's values, but
        // its label_id is NULL because the label has been deleted.
        let s = &crate::db::list_sessions_from_db(&db).unwrap()[0].1;
        assert_eq!(s.duration_secs, 900);
        assert_eq!(s.notes.as_deref(), Some("longer"));
        assert_eq!(s.label_id, None,
            "session keeps its data but loses the label link when the label tombstones");
        assert_eq!(db.get_setting("daily_goal", "x").unwrap(), "20");
    }

    #[test]
    fn all_events_returns_synced_and_pending_in_replay_order() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("some_key", "a").unwrap(); // authors event 1
        let pending = db.pending_events().unwrap();
        assert!(!pending.is_empty());
        db.mark_events_synced(&[pending[0].0]).unwrap();
        db.set_setting("some_key", "b").unwrap(); // authors event 2
        let all = db.all_events().unwrap();
        assert!(all.len() >= 2, "synced AND pending must both appear");
        let ts: Vec<i64> = all.iter().map(|e| e.lamport_ts).collect();
        let mut sorted = ts.clone();
        sorted.sort_unstable();
        assert_eq!(ts, sorted, "replay order");
    }

    #[test]
    fn same_names_from_two_devices_all_stay() {
        use crate::db::{list_guided_files_from_db, list_labels_from_db, list_presets_from_db,
            list_vibration_patterns_from_db};
        let (a, b) = (Database::open_in_memory().unwrap(), Database::open_in_memory().unwrap());
        let mut want: Vec<(String, String)> = Vec::new();
        for (db, n) in [(&a, 1u32), (&b, 2)] {
            let label = db.insert_label("Walking").unwrap();
            let start = format!("2026-10-0{n}T07:00:00");
            want.push((start.clone(), label.uuid.to_string()));
            db.insert_session(&Session { label_id: Some(label.id), start_iso: start, ..guided_session() }).unwrap();
            db.insert_preset("Calm", SessionMode::Timer, &format!(r#"{{"n":{n}}}"#)).unwrap();
            db.insert_guided_file_with_uuid(&crate::db::mint_uuid(), "Body Scan", "/p/b.ogg", n, false).unwrap();
            db.insert_vibration_pattern("Wave", n, &[1.0], ChartKind::Bar, false).unwrap();
        }
        exchange(&a, &b);
        for db in [&a, &b] {
            let labels = list_labels_from_db(db).unwrap();
            assert_eq!(labels.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), ["Walking", "Walking"]);
            // Each session stays on the label of its own device.
            assert_eq!(session_labels(db), want);
            let mut presets: Vec<_> = list_presets_from_db(db).unwrap().into_iter()
                .filter(|p| p.name == "Calm").map(|p| p.config_json).collect();
            presets.sort();
            assert_eq!(presets, [r#"{"n":1}"#, r#"{"n":2}"#]);
            let mut files: Vec<_> = list_guided_files_from_db(db).unwrap().into_iter()
                .map(|f| (f.name, f.duration_secs)).collect();
            files.sort();
            assert_eq!(files, [("Body Scan".to_string(), 1), ("Body Scan".to_string(), 2)]);
            let mut patterns: Vec<_> = list_vibration_patterns_from_db(db).unwrap().into_iter()
                .filter(|p| !p.is_bundled).map(|p| (p.name, p.duration_ms)).collect();
            patterns.sort();
            assert_eq!(patterns, [("Wave".to_string(), 1), ("Wave".to_string(), 2)]);
        }
    }

    #[test]
    fn an_old_peers_suffixed_name_is_stored_plain() {
        use crate::db::{list_guided_files_from_db, list_labels_from_db, list_presets_from_db, list_vibration_patterns_from_db};
        let (a, b) = (Database::open_in_memory().unwrap(), Database::open_in_memory().unwrap());
        a.insert_label("Walking").unwrap();
        a.insert_preset("Calm", SessionMode::Timer, "{}").unwrap();
        a.insert_guided_file_with_uuid(&crate::db::mint_uuid(), "Body Scan", "/p/b.ogg", 1, false).unwrap();
        a.insert_vibration_pattern("Wave", 1, &[1.0], ChartKind::Bar, false).unwrap();
        // 26.11.x sent a row's stored "(conflict-…)" name in its payloads.
        let events: Vec<Event> = a.pending_events().unwrap().into_iter().map(|(_, mut e)| {
            let mut payload: serde_json::Value = serde_json::from_str(&e.payload).unwrap();
            if let Some(name) = payload["name"].as_str() {
                payload["name"] = format!("{name} (conflict-{})", &e.target_id[..8]).into();
            }
            e.payload = payload.to_string();
            e
        }).collect();
        b.replay_events(&events).unwrap();
        assert_eq!(list_labels_from_db(&b).unwrap().into_iter().map(|l| l.name).collect::<Vec<_>>(), ["Walking"]);
        assert_eq!(list_presets_from_db(&b).unwrap().into_iter().map(|p| p.name).collect::<Vec<_>>(), ["Calm"]);
        assert_eq!(list_guided_files_from_db(&b).unwrap().into_iter().map(|f| f.name).collect::<Vec<_>>(), ["Body Scan"]);
        assert_eq!(list_vibration_patterns_from_db(&b).unwrap().into_iter().filter(|p| !p.is_bundled).map(|p| p.name).collect::<Vec<_>>(), ["Wave"]);
    }

    #[test]
    fn a_peers_rename_to_a_used_name_is_stored_as_it_is() {
        let (a, b) = (Database::open_in_memory().unwrap(), Database::open_in_memory().unwrap());
        a.insert_preset("Calm", SessionMode::Timer, "{}").unwrap();
        b.insert_preset("Evening", SessionMode::Timer, "{}").unwrap();
        exchange(&a, &b);
        let evening = crate::db::list_presets_from_db(&b).unwrap().into_iter().find(|p| p.name == "Evening").unwrap();
        b.update_preset_name(evening.uuid.as_str(), "Calm").unwrap_err();
        // A peer on another device renames: forge its event.
        a.replay_events(&[synth_event("preset_update", evening.uuid.as_str(), 1_000, "peer",
            serde_json::json!({ "uuid": evening.uuid.as_str(), "name": "Calm", "mode": "timer",
                "is_starred": false, "config_json": "{}", "created_iso": evening.created_iso, "updated_iso": evening.updated_iso }))]).unwrap();
        let names: Vec<_> = crate::db::list_presets_from_db(&a).unwrap().into_iter().map(|p| p.name).collect();
        assert_eq!(names.iter().filter(|n| *n == "Calm").count(), 2, "{names:?}");
    }

    #[test]
    fn every_local_write_is_stored_as_a_peer_stores_it() {
        use crate::db::{list_guided_files_from_db, list_labels_from_db, list_presets_from_db,
            list_sessions_from_db, list_vibration_patterns_from_db, StarredState};
        use crate::bell_volume::BellVolume;
        use crate::bells::{BellTime, TimeUnit};
        let a = Database::open_in_memory().unwrap();
        a.seed_box_breath_phases().unwrap();
        let label = a.insert_label("Walk").unwrap().id;
        let preset = "a0000000-0000-4000-8000-00000000000a";
        a.insert_preset_with_uuid(preset, "Calm", SessionMode::Timer, false, r#"{"a":1}"#).unwrap();
        a.update_preset_name(preset, "Quiet").unwrap();
        a.update_preset_starred(preset, StarredState::Starred).unwrap();
        a.update_preset_config(preset, r#"{"a":2}"#).unwrap();
        let bell = a.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::Interval, time: BellTime::new(90, TimeUnit::Sec), jitter: BellTime::new(1, TimeUnit::Min), signal_mode: SignalMode::Both, ..crate::db::IntervalBell::new_default() }).unwrap();
        let bell = a.list_interval_bells().unwrap().into_iter().find(|b| b.uuid == bell).unwrap();
        a.update_interval_bell(&crate::db::IntervalBell { volume: BellVolume::from_percent(40.0), ..bell.clone() }).unwrap();
        a.copy_interval_bell(&bell, &bell, "b0000000-0000-4000-8000-00000000000b").unwrap();
        a.set_box_breath_phase(Phase::HoldIn, true, SignalMode::Vibration,
            BUNDLED_BOWL_UUID, BUNDLED_PATTERN_PULSE_UUID, BellVolume::from_percent(70.0)).unwrap();
        let pattern = a.insert_vibration_pattern("Wave", 1200, &[0.25, 0.5, 1.0], ChartKind::Bar, false).unwrap();
        a.update_vibration_pattern(&pattern, "Tide", 1200, &[0.25, 0.5, 1.0], ChartKind::Bar).unwrap();
        let file = "e0000000-0000-4000-8000-00000000000e";
        a.insert_guided_file_with_uuid(file, "Body Scan", "a.ogg", 600, false).unwrap();
        a.rename_guided_file(file, "Scan").unwrap();
        a.set_guided_file_starred(file, StarredState::Starred).unwrap();
        let sound = a.insert_bell_sound("Chime", "chime.ogg", false, "audio/ogg", BellSoundCategory::General).unwrap();
        let sound = a.list_bell_sounds().unwrap().into_iter().find(|s| s.id == sound).unwrap();
        a.rename_bell_sound(sound.uuid.as_str(), "Ding").unwrap();
        let session = a.insert_session(&Session::from_unix(1_790_000_000, 600, Some(label), Some("calm".into()),
            SessionMode::Guided, Some(file.into()), Some("Scan".into()))).unwrap();
        let (_, mut s) = crate::db::list_sessions_from_db(&a).unwrap().remove(0);
        s.duration_secs = 900;
        a.update_session(session, &s).unwrap();

        let b = Database::open_in_memory().unwrap();
        b.seed_box_breath_phases().unwrap();
        crate::db::test_helpers::exchange(&a, &b);

        // Rowids are each device's own; everything else must match.
        let presets = |db: &Database| list_presets_from_db(db).unwrap().into_iter()
            .map(|p| crate::db::Preset { id: 0, ..p }).collect::<Vec<_>>();
        let bells = |db: &Database| db.list_interval_bells().unwrap().into_iter()
            .map(|b| crate::db::IntervalBell { id: 0, ..b }).collect::<Vec<_>>();
        let patterns = |db: &Database| list_vibration_patterns_from_db(db).unwrap().into_iter()
            .map(|p| crate::db::VibrationPattern { id: 0, ..p }).collect::<Vec<_>>();
        let files = |db: &Database| list_guided_files_from_db(db).unwrap().into_iter()
            .map(|f| crate::db::GuidedFile { id: 0, ..f }).collect::<Vec<_>>();
        let sounds = |db: &Database| db.list_bell_sounds().unwrap().into_iter()
            .map(|s| crate::db::BellSound { id: 0, ..s }).collect::<Vec<_>>();
        let sessions = |db: &Database| {
            let labels = list_labels_from_db(db).unwrap();
            list_sessions_from_db(db).unwrap().into_iter().map(|(_, s)| {
                let name = s.label_id.and_then(|id| labels.iter().find(|l| l.id == id)).map(|l| l.name.clone());
                (name, Session { label_id: None, ..s })
            }).collect::<Vec<_>>()
        };
        assert_eq!(presets(&a), presets(&b));
        assert_eq!(bells(&a), bells(&b));
        assert_eq!(a.list_box_breath_phases().unwrap(), b.list_box_breath_phases().unwrap());
        assert_eq!(patterns(&a), patterns(&b));
        assert_eq!(files(&a), files(&b));
        assert_eq!(sounds(&a), sounds(&b));
        assert_eq!(sessions(&a), sessions(&b));
        assert_eq!(sessions(&a)[0].0.as_deref(), Some("Walk"));
    }
    #[test]
    fn a_marker_past_the_last_event_rebuilds_everything() {
        // A database file put back from a backup: its events end below
        // the marker, and a row changed outside the event log.
        let db = Database::open_in_memory().unwrap();
        db.insert_preset_with_uuid("a0000000-0000-4000-8000-00000000000a", "Calm", SessionMode::Timer, false, "{}").unwrap();
        db.set_sync_state(LAST_APPLIED_EVENT_ID_KEY, "999999").unwrap();
        db.conn.execute("UPDATE presets SET name = 'Stale'", []).unwrap();
        let Database { conn, .. } = db;
        let db = Database::init(conn).unwrap();
        assert_eq!(crate::db::list_presets_from_db(&db).unwrap()[0].name, "Calm");
    }

    #[test]
    fn a_rebuild_skips_an_event_with_a_bad_target_id() {
        let db = Database::open_in_memory().unwrap();
        db.conn.execute(
            "INSERT INTO events (event_uuid, lamport_ts, device_id, kind, target_id, payload)
             VALUES ('bad', 1, 'peer', 'bell_sound_insert', '../../etc/passwd', ?1)",
            [serde_json::json!({ "name": "x", "file_path": "x" }).to_string()],
        ).unwrap();
        let Database { conn, .. } = db;
        let db = Database::init(conn).unwrap();
        assert!(db.list_bell_sounds().unwrap().iter().all(|s| s.uuid.as_str() != "../../etc/passwd"));
    }
    #[test]
    fn an_event_an_older_build_skipped_is_applied_when_this_build_returns() {
        // #99: an older build recorded a kind it didn't know and left
        // the newer cache version in place.
        let db = Database::open_in_memory().unwrap();
        db.insert_label("Walk").unwrap();
        db.conn.execute(
            "INSERT INTO events (event_uuid, lamport_ts, device_id, kind, target_id, payload)
             VALUES ('old', 90, 'peer', 'preset_insert', 'a0000000-0000-4000-8000-00000000000a', ?1)",
            [serde_json::json!({ "uuid": "a0000000-0000-4000-8000-00000000000a", "name": "Calm",
                "mode": "timer", "is_starred": true, "config_json": "{}" }).to_string()],
        ).unwrap();
        let Database { conn, .. } = db;
        let db = Database::init(conn).unwrap();
        assert_eq!(crate::db::list_presets_from_db(&db).unwrap()[0].name, "Calm");
    }
}
