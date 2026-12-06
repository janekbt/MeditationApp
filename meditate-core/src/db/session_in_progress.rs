//! `session_in_progress` table — singleton row holding the running
//! state of the current in-flight meditation. Crash-recovery primitive:
//! a battery-death / OOM / panic mid-session leaves the row behind, and
//! the next launch finalises it (commits one `session_insert` event for
//! the captured `accumulated_secs`, clears the row) so the user's work
//! is preserved.
//!
//! Lives OUTSIDE the event log: writes here do NOT emit_event, so sync
//! sees nothing while a session is in progress. The trade-off is
//! device-local in-progress state (we don't sync "I am meditating
//! right now" across devices) — acceptable since the recovery
//! scenario is local-process death anyway.

use rusqlite::{params, OptionalExtension};

use super::{Database, DbError, Result, Session, SessionMode};

/// What `finalize_session_in_progress` returns when it actually
/// committed a session. The shell uses `duration_secs` for the
/// "Saved your previous session of MM min — Undo?" toast title
/// and `session_uuid` to wire the toast's Undo button (which calls
/// `delete_session_by_uuid(&session_uuid)`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinalizedSession {
    pub session_uuid: String,
    pub duration_secs: u32,
}

/// Single-row snapshot of the in-flight meditation. The shell writes
/// this on session start + on a ~60s tick cadence + on state
/// transitions (pause/resume/mode-specific changes), then clears it
/// on normal completion inside the same transaction that records
/// the session (`insert_session_clearing_snapshot`). A crash between two writes preserves the latest
/// snapshot; the next launch finalises from that.
///
/// `start_iso` is when the session began (already-formatted local
/// ISO 8601). `accumulated_secs` is the elapsed-time counter that
/// freezes on pause and grows on resume — the only timing fact the
/// recovery flow needs. `guided_file_name` is the played file's
/// title, so a recovered session keeps it in the Log. `label_id` is the local rowid
/// (device-local table, no cross-device translation needed at
/// snapshot time); finalize re-resolves it through `insert_session`
/// which emits a session_insert event with the corresponding
/// label_uuid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionInProgress {
    pub start_iso: String,
    pub accumulated_secs: u32,
    pub mode: SessionMode,
    pub guided_file_name: Option<String>,
    pub label_id: Option<i64>,
    pub guided_file_uuid: Option<super::GuidedFileUuid>,
}

impl Database {
    /// Upsert the single in-flight session row. Overwrites the prior
    /// row if any. Does NOT emit a sync event — the in-progress state
    /// is device-local and the only event sync ever sees for this
    /// session is the one `session_insert` that `finalize_session_in_progress`
    /// emits. A kept row of another session (a crash whose rescue
    /// failed) is saved to the Log first, never overwritten: true then,
    /// so the app shows it. A session already saved gets no backup.
    pub fn set_session_in_progress(&self, snapshot: &SessionInProgress) -> Result<bool> {
        let tx = self.tx()?;
        // A late write (a retry, a window close) for a session Save
        // already stored would bring it back as a second copy.
        // ponytail: the start text is the identity (see below): a session started in the same local second as a saved one (the repeated DST hour, a synced one) gets no backup; store the unix start if that ever matters.
        let saved: bool = self.conn.query_row("SELECT EXISTS(SELECT 1 FROM sessions WHERE start_iso = ?1)", [&snapshot.start_iso], |row| row.get(0))?;
        if saved {
            return Ok(false);
        }
        let mut saved_kept = false;
        // ponytail: the start text (seconds, no offset) is the identity; two sessions starting in the same second of a repeated DST hour, the first kept by a failed rescue, would collide. Store the unix start if that ever matters.
        let kept: Option<String> = self.conn.query_row("SELECT start_iso FROM session_in_progress WHERE id = 1", [], |row| row.get(0)).optional()?;
        if kept.is_some_and(|start| start != snapshot.start_iso) {
            if let Some(saved) = self.finalize_session_in_progress()? {
                crate::diag::log("session.recovery", &format!("saved the kept uuid={} duration_secs={}", saved.session_uuid, saved.duration_secs));
                saved_kept = true;
            }
        }
        self.conn.execute(
            "INSERT INTO session_in_progress
                (id, start_iso, accumulated_secs, mode, mode_payload, label_id, guided_file_uuid)
             VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6)
             ON CONFLICT(id) DO UPDATE SET
                start_iso        = excluded.start_iso,
                accumulated_secs = excluded.accumulated_secs,
                mode             = excluded.mode,
                mode_payload     = excluded.mode_payload,
                label_id         = excluded.label_id,
                guided_file_uuid = excluded.guided_file_uuid",
            params![
                snapshot.start_iso,
                i64::from(snapshot.accumulated_secs),
                snapshot.mode.as_db_str(),
                // The release before this kept `mode_payload` as "{}";
                // it now holds the file name.
                serde_json::json!({ "guided_file_name": snapshot.guided_file_name }).to_string(),
                snapshot.label_id,
                snapshot.guided_file_uuid,
            ],
        )?;
        tx.commit()?;
        Ok(saved_kept)
    }

    /// Read the single in-flight session row, or `None` when no
    /// session is in progress (the common case on a clean shutdown).
    pub fn get_session_in_progress(&self) -> Result<Option<SessionInProgress>> {
        self.conn.query_row(
            "SELECT start_iso, accumulated_secs, mode, mode_payload, label_id, guided_file_uuid
             FROM session_in_progress
             WHERE id = 1",
            [],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, i64>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, Option<i64>>(4)?,
                    row.get::<_, Option<String>>(5)?,
                ))
            },
        )
        .optional()?
        .map(|(start_iso, accumulated_secs, mode_str, mode_payload, label_id, guided_file_uuid)| {
            let mode = SessionMode::from_db_str(&mode_str).ok_or_else(|| {
                DbError::Decode(format!(
                    "session_in_progress.mode has invalid value: {mode_str:?}"
                ))
            })?;
            Ok(SessionInProgress {
                start_iso,
                accumulated_secs: accumulated_secs as u32,
                mode,
                guided_file_name: serde_json::from_str::<serde_json::Value>(&mode_payload)
                    .ok()
                    .and_then(|v| v["guided_file_name"].as_str().map(str::to_string)),
                label_id,
                guided_file_uuid: guided_file_uuid.map(super::GuidedFileUuid::new),
            })
        })
        .transpose()
    }

    /// Drop the in-flight session row of the session that began at
    /// `start_iso`. Idempotent — a no-op when the row is absent. Called
    /// when a session is discarded; Save clears it through
    /// `insert_session_clearing_snapshot` instead.
    pub fn clear_session_in_progress(&self, start_iso: &str) -> Result<()> {
        // Never a session kept from a crash: it waits to be saved.
        self.conn.execute(
            "DELETE FROM session_in_progress WHERE id = 1 AND start_iso = ?1",
            [start_iso],
        )?;
        Ok(())
    }

    /// Keep an ended session recoverable until the user saves or
    /// discards it. Call when a session ends (Stop, Finish, the
    /// natural end) with the FINAL duration; Save and Discard then
    /// call `clear_session_in_progress`. A process killed in between
    /// — the Done screen with the phone in a pocket — leaves this
    /// snapshot for the next launch to finalise.
    ///
    /// A zero-second session is never saved, so it clears the
    /// snapshot instead of holding it. Emits no event, like `set`.
    pub fn hold_ended_session(&self, snapshot: &SessionInProgress) -> Result<bool> {
        if snapshot.accumulated_secs == 0 {
            return self.clear_session_in_progress(&snapshot.start_iso).map(|()| false);
        }
        self.set_session_in_progress(snapshot)
    }

    /// Save an ended session and drop its recovery snapshot in one
    /// transaction, so a kill or a failed insert can neither lose the
    /// session nor leave the snapshot to be recovered a second time.
    /// Only the snapshot of this session (same `start_iso`) goes: one
    /// started meanwhile keeps its own. A note that is only whitespace
    /// is saved as no note. Returns the new rowid and the row as
    /// stored.
    pub fn insert_session_clearing_snapshot(&self, session: &Session) -> Result<(i64, Session)> {
        self.insert_session_counting_local_play(session, None)
    }

    /// `insert_session_clearing_snapshot` that also counts one play
    /// of the local-folder file the session played, in the same
    /// transaction.
    pub fn insert_session_counting_local_play(
        &self,
        session: &Session,
        local_file_id: Option<i64>,
    ) -> Result<(i64, Session)> {
        let notes = super::sessions::note_or_none(&session.notes).map(str::to_owned);
        let session = Session { notes, ..session.clone() };
        let tx = self.tx()?;
        let (rowid, uuid) = self.insert_new_session(&session)?;
        self.conn.execute(
            "DELETE FROM session_in_progress WHERE id = 1 AND start_iso = ?1",
            [&session.start_iso],
        )?;
        if let Some(id) = local_file_id {
            self.conn.execute(
                "UPDATE local_guided_files SET play_count = play_count + 1 WHERE id = ?1",
                [id],
            )?;
        }
        tx.commit()?;
        Ok((rowid, Session { uuid: super::SessionUuid::new(uuid), ..session }))
    }

    /// Undo a session save: delete the session and take back the play
    /// it counted on local file `local_file_id`, together. A session
    /// already gone (deleted in the Log, by a peer) takes nothing back.
    pub fn undo_session_save(&self, uuid: &str, local_file_id: Option<i64>) -> Result<()> {
        let tx = self.tx()?;
        let had = self.delete_synced_row("sessions", uuid, super::EventKind::SessionDelete)?;
        if let (true, Some(id)) = (had, local_file_id) {
            self.conn.execute(
                "UPDATE local_guided_files SET play_count = MAX(play_count - 1, 0) WHERE id = ?1",
                [id],
            )?;
        }
        tx.commit()
    }

    /// Atomic crash-recovery primitive. Reads the in-flight snapshot;
    /// if present, inserts a `sessions` row from it (emitting one
    /// `session_insert` event with the captured `accumulated_secs`)
    /// AND deletes the snapshot — all inside one outer transaction
    /// so a process kill between insert + clear cannot leave the
    /// snapshot dangling to be double-finalised on the next launch.
    ///
    /// Returns `Some(FinalizedSession)` carrying the new session
    /// uuid + duration so the shell can render the toast and wire
    /// its Undo button. `None` on the happy path (no in-flight
    /// session — the typical clean shutdown), and for a 0 s one,
    /// which it drops.
    pub fn finalize_session_in_progress(&self) -> Result<Option<FinalizedSession>> {
        // Nothing to recover (every clean start): a read, no lock.
        if self.get_session_in_progress()?.is_none() {
            return Ok(None);
        }
        let tx = self.tx()?;
        let snapshot = self.get_session_in_progress()?;
        let Some(snapshot) = snapshot else {
            return Ok(None);
        };
        // Killed in its first minute: no time to recover.
        if snapshot.accumulated_secs == 0 {
            self.conn.execute("DELETE FROM session_in_progress WHERE id = 1", [])?;
            tx.commit()?;
            return Ok(None);
        }
        let session = Session {
            start_iso: snapshot.start_iso,
            duration_secs: snapshot.accumulated_secs,
            label_id: snapshot.label_id,
            notes: None,
            mode: snapshot.mode,
            uuid: super::SessionUuid::new(""),
            guided_file_uuid: snapshot.guided_file_uuid,
            guided_file_name: snapshot.guided_file_name,
        };
        let (_rowid, session_uuid) = self.insert_new_session(&session)?;
        self.conn.execute(
            "DELETE FROM session_in_progress WHERE id = 1",
            [],
        )?;
        tx.commit()?;
        Ok(Some(FinalizedSession {
            session_uuid,
            duration_secs: snapshot.accumulated_secs,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The snapshot of the session that began at 10:00:00.
    fn sample(secs: u32) -> SessionInProgress {
        SessionInProgress {
            start_iso: "2026-05-13T10:00:00".into(),
            accumulated_secs: secs,
            mode: SessionMode::Timer,
            guided_file_name: None,
            label_id: None,
            guided_file_uuid: None,
        }
    }

    #[test]
    fn a_saved_session_is_never_backed_up_again() {
        // A late backup write (a retry, a close) after Save stored the
        // session must not bring it back as a recovered second copy.
        let db = Database::open_in_memory().unwrap();
        let saved = crate::db::Session::started("2026-05-13T10:00:00".into(), 300, None, None, SessionMode::Timer, None, None);
        db.insert_session_clearing_snapshot(&saved).unwrap();
        assert!(!db.set_session_in_progress(&sample(300)).unwrap());
        assert!(!db.hold_ended_session(&sample(300)).unwrap());
        assert_eq!(db.get_session_in_progress().unwrap(), None);
        // Another session still is.
        let next = SessionInProgress { start_iso: "2026-05-13T11:00:00".into(), ..sample(60) };
        db.set_session_in_progress(&next).unwrap();
        assert_eq!(db.get_session_in_progress().unwrap(), Some(next));
    }

    #[test]
    fn get_on_a_fresh_db_returns_none() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.get_session_in_progress().unwrap(), None);
    }

    #[test]
    fn set_then_get_round_trips_every_field() {
        let db = Database::open_in_memory().unwrap();
        let snapshot = SessionInProgress {
            start_iso: "2026-05-13T10:00:00".into(),
            accumulated_secs: 420,
            mode: SessionMode::BoxBreath,
            guided_file_name: Some("Body Scan".into()),
            label_id: None,
            guided_file_uuid: None,
        };
        db.set_session_in_progress(&snapshot).unwrap();
        let got = db.get_session_in_progress().unwrap().unwrap();
        assert_eq!(got, snapshot);
    }

    #[test]
    fn a_new_session_saves_a_kept_one_first() {
        let db = Database::open_in_memory().unwrap();
        assert!(!db.set_session_in_progress(&sample(60)).unwrap());
        assert!(!db.set_session_in_progress(&sample(120)).unwrap());
        assert!(super::super::list_sessions_from_db(&db).unwrap().is_empty(), "the same session's heartbeat saves nothing");
        let next = SessionInProgress { start_iso: "2026-05-14T08:00:00".into(), ..sample(5) };
        assert!(db.set_session_in_progress(&next).unwrap(), "says it saved the kept one");
        let saved = super::super::list_sessions_from_db(&db).unwrap();
        assert_eq!(saved.len(), 1, "the kept session lands in the Log");
        assert_eq!(saved[0].1.duration_secs, 120);
        assert_eq!(saved[0].1.start_iso, "2026-05-13T10:00:00");
        assert_eq!(db.get_session_in_progress().unwrap(), Some(next), "the new one is tracked");
    }

    #[test]
    fn a_discard_leaves_a_kept_session() {
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&sample(120)).unwrap();
        let other = SessionInProgress { start_iso: "2026-05-14T08:00:00".into(), ..sample(0) };
        db.clear_session_in_progress(&other.start_iso).unwrap();
        assert!(!db.hold_ended_session(&other).unwrap());
        assert_eq!(db.get_session_in_progress().unwrap(), Some(sample(120)), "another session's Discard or 0 s end keeps it");
        db.clear_session_in_progress(&sample(120).start_iso).unwrap();
        assert_eq!(db.get_session_in_progress().unwrap(), None, "its own Discard clears it");
        db.set_session_in_progress(&sample(120)).unwrap();
        let ended = SessionInProgress { start_iso: other.start_iso.clone(), ..sample(300) };
        assert!(db.hold_ended_session(&ended).unwrap(), "an ended session's hold saves it first and says so");
    }

    #[test]
    fn set_twice_upserts_overwriting_the_first_row() {
        // The CHECK (id = 1) keeps the row singleton; the UPSERT
        // overwrites rather than failing. Critical because the
        // shell calls set every ~60s + on state transitions.
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&sample(60)).unwrap();
        db.set_session_in_progress(&sample(120)).unwrap();
        let got = db.get_session_in_progress().unwrap().unwrap();
        assert_eq!(got.accumulated_secs, 120);
        let count: i64 = db.conn
            .query_row("SELECT COUNT(*) FROM session_in_progress", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 1, "upsert keeps the row singleton");
    }

    #[test]
    fn clear_drops_the_row() {
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&sample(60)).unwrap();
        db.clear_session_in_progress("2026-05-13T10:00:00").unwrap();
        assert_eq!(db.get_session_in_progress().unwrap(), None);
    }

    #[test]
    fn clear_on_an_already_empty_table_is_a_silent_noop() {
        // Called by the shell unconditionally on save/discard, so it
        // must not panic / error when the row is already absent.
        let db = Database::open_in_memory().unwrap();
        db.clear_session_in_progress("2026-05-13T10:00:00")
            .expect("clear on empty is a no-op");
    }

    // ── Critical invariant: writes here do NOT emit events ──────────────────

    #[test]
    fn set_does_not_emit_a_sync_event() {
        // The whole point of the in-progress table living outside
        // the event log is that the ~60s tick cadence does NOT pump
        // sync events. A regression here would push ~one event per
        // minute per active session into pending_events, which the
        // sync layer would then upload — undermining both the
        // privacy posture (peers see "I am currently meditating")
        // and the data-shape contract (one event per completed
        // session, not many).
        let db = Database::open_in_memory().unwrap();
        let before = db.pending_events().unwrap().len();
        db.set_session_in_progress(&sample(60)).unwrap();
        let after = db.pending_events().unwrap().len();
        assert_eq!(before, after,
            "set_session_in_progress must not append to events");
    }

    #[test]
    fn get_does_not_emit_a_sync_event() {
        // Reads are intrinsically side-effect-free, but the test is
        // here so a future refactor that adds bookkeeping (e.g.
        // "track last-seen-at") cannot accidentally start emitting.
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&sample(60)).unwrap();
        let before = db.pending_events().unwrap().len();
        let _ = db.get_session_in_progress().unwrap();
        let after = db.pending_events().unwrap().len();
        assert_eq!(before, after,
            "get_session_in_progress must not append to events");
    }

    #[test]
    fn clear_does_not_emit_a_sync_event() {
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&sample(60)).unwrap();
        let before = db.pending_events().unwrap().len();
        db.clear_session_in_progress("2026-05-13T10:00:00").unwrap();
        let after = db.pending_events().unwrap().len();
        assert_eq!(before, after,
            "clear_session_in_progress must not append to events");
    }

    #[test]
    fn full_set_get_clear_cycle_emits_zero_events() {
        // The composite invariant: nothing in the in-progress
        // lifecycle pumps the event log. Belt-and-braces with the
        // three per-op tests above so a future caller that bundles
        // operations under a wrapper still can't sneak emissions in.
        let db = Database::open_in_memory().unwrap();
        assert!(db.pending_events().unwrap().is_empty());
        db.set_session_in_progress(&sample(60)).unwrap();
        let _ = db.get_session_in_progress().unwrap();
        db.set_session_in_progress(&sample(120)).unwrap();
        let _ = db.get_session_in_progress().unwrap();
        db.clear_session_in_progress("2026-05-13T10:00:00").unwrap();
        assert!(db.pending_events().unwrap().is_empty(),
            "no event must be emitted across the full lifecycle");
    }

    // ── finalize_session_in_progress ────────────────────────────────────────

    #[test]
    fn finalize_on_empty_returns_none_and_emits_no_events() {
        // The common-launch path: no in-flight session exists, finalize
        // is a no-op. Must not synthesise a phantom session.
        let db = Database::open_in_memory().unwrap();
        let result = db.finalize_session_in_progress().unwrap();
        assert_eq!(result, None);
        assert!(db.pending_events().unwrap().is_empty(),
            "finalize-on-empty must not emit anything");
    }

    #[test]
    fn a_zero_second_snapshot_is_dropped_not_saved() {
        // Killed in its first minute, a session left a 0 s snapshot:
        // "Recovered 0 min", synced and exported, and one such row
        // made the whole backup unimportable.
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&sample(0)).unwrap();
        assert_eq!(db.finalize_session_in_progress().unwrap(), None);
        assert_eq!(db.get_session_in_progress().unwrap(), None, "the snapshot is gone");
        assert_eq!(crate::db::count_sessions_from_db(&db).unwrap(), 0);
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn a_start_with_nothing_to_recover_takes_no_lock() {
        // Every start asks; with no snapshot a sync write elsewhere
        // must not hold up the open.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("recover.db");
        let app = Database::open(&path).unwrap();
        let sync = Database::open(&path).unwrap();
        crate::db::test_helpers::sql(&sync, "BEGIN IMMEDIATE; INSERT INTO sync_state (key, value) VALUES ('busy', '1');");
        app.set_busy_timeout(std::time::Duration::ZERO).unwrap();
        assert!(app.finalize_session_in_progress().expect("nothing to recover takes no lock").is_none());
        crate::db::test_helpers::sql(&sync, "COMMIT;");
    }

    #[test]
    fn finalize_persists_the_session_and_clears_the_snapshot() {
        // The recovery happy path: a crash-leftover snapshot becomes
        // one session row in the cache and one session_insert event
        // in the log. The in-progress row goes away.
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&SessionInProgress {
            start_iso: "2026-05-13T09:30:00".into(),
            accumulated_secs: 1800,
            mode: SessionMode::Timer,
            guided_file_name: None,
            label_id: None,
            guided_file_uuid: None,
        }).unwrap();
        let pending_before = db.pending_events().unwrap().len();

        let finalized = db.finalize_session_in_progress().unwrap()
            .expect("finalize returns Some for an in-flight session");
        assert_eq!(finalized.duration_secs, 1800);
        assert!(!finalized.session_uuid.is_empty(),
            "the finalized session has a usable uuid for the Undo button");

        // In-progress row is gone.
        assert_eq!(db.get_session_in_progress().unwrap(), None,
            "finalize must clear the snapshot");

        // Sessions cache has the new row.
        let sessions = crate::db::list_sessions_from_db(&db).unwrap();
        assert_eq!(sessions.len(), 1);
        let saved = &sessions[0].1;
        assert_eq!(saved.uuid, finalized.session_uuid,
            "the cache row uuid matches the returned uuid");
        assert_eq!(saved.start_iso, "2026-05-13T09:30:00");
        assert_eq!(saved.duration_secs, 1800);
        assert_eq!(saved.mode, SessionMode::Timer);
        assert_eq!(saved.label_id, None);

        // Exactly one session_insert event was emitted.
        let pending_after = db.pending_events().unwrap().len();
        assert_eq!(pending_after, pending_before + 1,
            "finalize emits exactly one event");
        let event = db.pending_events().unwrap().pop().unwrap().1;
        assert_eq!(event.kind, "session_insert");
        assert_eq!(event.target_id, finalized.session_uuid);
    }

    #[test]
    fn finalize_resolves_label_id_into_event_payload_label_uuid() {
        // The snapshot stored a local rowid; the event must carry the
        // cross-device label_uuid for peers to dereference.
        let db = Database::open_in_memory().unwrap();
        db.conn.execute(
            "INSERT INTO labels (name, uuid) VALUES (?1, ?2)",
            params!["Morning", "22222222-2222-4222-8222-222222222222"],
        ).unwrap();
        let label_id: i64 = db.conn
            .query_row(
                "SELECT id FROM labels WHERE uuid = ?1",
                params!["22222222-2222-4222-8222-222222222222"],
                |r| r.get(0),
            )
            .unwrap();
        db.set_session_in_progress(&SessionInProgress {
            start_iso: "2026-05-13T10:00:00".into(),
            accumulated_secs: 600,
            mode: SessionMode::Timer,
            guided_file_name: None,
            label_id: Some(label_id),
            guided_file_uuid: None,
        }).unwrap();

        let finalized = db.finalize_session_in_progress().unwrap().unwrap();
        let event = db.pending_events().unwrap().pop().unwrap().1;
        let payload: serde_json::Value = serde_json::from_str(&event.payload).unwrap();
        assert_eq!(
            payload["label_uuid"].as_str(),
            Some("22222222-2222-4222-8222-222222222222"),
            "event must carry the cross-device label_uuid, not the local rowid",
        );
        // Also confirm the cache row resolved label_id locally.
        let sessions = crate::db::list_sessions_from_db(&db).unwrap();
        assert_eq!(sessions[0].1.label_id, Some(label_id));
        assert_eq!(sessions[0].1.uuid, finalized.session_uuid);
    }

    #[test]
    fn finalize_preserves_guided_file_uuid_through_to_the_event() {
        // Guided sessions need the file uuid on the recovered row so
        // per-file stats resolve later.
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&SessionInProgress {
            start_iso: "2026-05-13T10:00:00".into(),
            accumulated_secs: 900,
            mode: SessionMode::Guided,
            guided_file_name: None,
            label_id: None,
            guided_file_uuid: Some("ffffffff-ffff-4fff-8fff-ffffffffffff".into()),
        }).unwrap();

        db.finalize_session_in_progress().unwrap().unwrap();

        let event = db.pending_events().unwrap().pop().unwrap().1;
        let payload: serde_json::Value = serde_json::from_str(&event.payload).unwrap();
        assert_eq!(
            payload["guided_file_uuid"].as_str(),
            Some("ffffffff-ffff-4fff-8fff-ffffffffffff"),
        );
        let sessions = crate::db::list_sessions_from_db(&db).unwrap();
        assert_eq!(
            sessions[0].1.guided_file_uuid.as_ref().map(super::super::uuids::GuidedFileUuid::as_str),
            Some("ffffffff-ffff-4fff-8fff-ffffffffffff"),
        );
        assert_eq!(sessions[0].1.mode, SessionMode::Guided);
    }

    #[test]
    fn a_recovered_session_keeps_its_file_name() {
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&SessionInProgress {
            mode: SessionMode::Guided,
            guided_file_name: Some("Body Scan".into()),
            ..sample(300)
        })
        .unwrap();
        db.finalize_session_in_progress().unwrap();
        let sessions = super::super::list_sessions_from_db(&db).unwrap();
        assert_eq!(sessions[0].1.guided_file_name.as_deref(), Some("Body Scan"));
    }

    #[test]
    fn finalize_then_finalize_again_is_a_silent_noop() {
        // Defensive: a future caller that doesn't check the Option
        // and calls finalize twice in a row gets None on the second
        // call, not a duplicate session.
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&sample(60)).unwrap();
        let first = db.finalize_session_in_progress().unwrap();
        let second = db.finalize_session_in_progress().unwrap();
        assert!(first.is_some());
        assert_eq!(second, None,
            "second finalize must be a no-op, not duplicate the session");
        assert_eq!(crate::db::list_sessions_from_db(&db).unwrap().len(), 1,
            "exactly one session row was inserted");
    }

    // ── hold_ended_session ──────────────────────────────────────────────────

    #[test]
    fn hold_ended_session_keeps_the_final_duration_for_recovery() {
        // The Done screen: the session has ended, the user hasn't
        // saved or discarded yet. The snapshot must hold the final
        // duration, not the last heartbeat's.
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&sample(60)).unwrap();
        db.hold_ended_session(&sample(95)).unwrap();
        assert_eq!(db.get_session_in_progress().unwrap(), Some(sample(95)));
    }

    #[test]
    fn hold_ended_session_works_without_an_earlier_heartbeat() {
        // A session shorter than the heartbeat interval has no
        // snapshot yet when it ends; holding it must create one.
        let db = Database::open_in_memory().unwrap();
        db.hold_ended_session(&sample(42)).unwrap();
        assert_eq!(db.get_session_in_progress().unwrap(), Some(sample(42)));
    }

    #[test]
    fn hold_ended_session_of_zero_seconds_clears_the_snapshot() {
        // A zero-length session is never saved, so there is nothing
        // to recover — a stale heartbeat row must not survive either.
        let db = Database::open_in_memory().unwrap();
        db.set_session_in_progress(&sample(60)).unwrap();
        db.hold_ended_session(&sample(0)).unwrap();
        assert_eq!(db.get_session_in_progress().unwrap(), None);
    }

    #[test]
    fn a_held_session_is_recovered_with_every_field_after_a_kill() {
        // Process killed on the Done screen: the next launch
        // finalises the held snapshot into a session row.
        let db = Database::open_in_memory().unwrap();
        db.conn.execute(
            "INSERT INTO labels (name, uuid) VALUES (?1, ?2)",
            params!["Evening", "33333333-3333-4333-8333-333333333333"],
        ).unwrap();
        let label_id: i64 = db.conn
            .query_row("SELECT id FROM labels WHERE name = 'Evening'", [], |r| r.get(0))
            .unwrap();
        db.hold_ended_session(&SessionInProgress {
            start_iso: "2026-10-03T21:00:00".into(),
            accumulated_secs: 1234,
            mode: SessionMode::Guided,
            guided_file_name: None,
            label_id: Some(label_id),
            guided_file_uuid: Some("eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee".into()),
        }).unwrap();

        let finalized = db.finalize_session_in_progress().unwrap().unwrap();
        assert_eq!(finalized.duration_secs, 1234);
        let sessions = crate::db::list_sessions_from_db(&db).unwrap();
        assert_eq!(sessions.len(), 1);
        let saved = &sessions[0].1;
        assert_eq!(saved.start_iso, "2026-10-03T21:00:00");
        assert_eq!(saved.duration_secs, 1234);
        assert_eq!(saved.mode, SessionMode::Guided);
        assert_eq!(saved.label_id, Some(label_id));
        assert_eq!(
            saved.guided_file_uuid.as_ref().map(super::super::uuids::GuidedFileUuid::as_str),
            Some("eeeeeeee-eeee-4eee-8eee-eeeeeeeeeeee"),
        );
    }

    #[test]
    fn save_or_discard_after_hold_leaves_nothing_to_recover() {
        // Save and Discard both end the Done screen by clearing; the
        // next launch must not resurrect the session.
        let db = Database::open_in_memory().unwrap();
        db.hold_ended_session(&sample(300)).unwrap();
        db.clear_session_in_progress("2026-05-13T10:00:00").unwrap();
        assert_eq!(db.finalize_session_in_progress().unwrap(), None);
        assert!(crate::db::list_sessions_from_db(&db).unwrap().is_empty());
    }

    #[test]
    fn hold_ended_session_does_not_emit_a_sync_event() {
        let db = Database::open_in_memory().unwrap();
        db.hold_ended_session(&sample(300)).unwrap();
        db.set_session_in_progress(&sample(60)).unwrap();
        db.hold_ended_session(&sample(0)).unwrap();
        assert!(db.pending_events().unwrap().is_empty(),
            "holding or dropping the snapshot must not append to events");
    }

    #[test]
    fn label_id_set_null_when_label_is_deleted() {
        // The schema declares REFERENCES labels(id) ON DELETE SET
        // NULL — a label tombstone arriving via sync while a session
        // is in progress mustn't leave the in-progress row pointing
        // at a dead rowid. PRAGMA foreign_keys=ON is set in
        // Database::open so this fires.
        let db = Database::open_in_memory().unwrap();
        // Insert a label directly (bypassing the public API which
        // would emit_event) so we have a rowid to reference.
        db.conn.execute(
            "INSERT INTO labels (name, uuid) VALUES (?1, ?2)",
            params!["Morning", "22222222-2222-4222-8222-222222222222"],
        ).unwrap();
        let label_id: i64 = db.conn
            .query_row(
                "SELECT id FROM labels WHERE uuid = ?1",
                params!["22222222-2222-4222-8222-222222222222"],
                |r| r.get(0),
            )
            .unwrap();
        let snapshot = SessionInProgress {
            label_id: Some(label_id),
            ..sample(60)
        };
        db.set_session_in_progress(&snapshot).unwrap();

        // Delete the label row directly; FK with SET NULL clears
        // the snapshot's label_id without touching anything else.
        db.conn.execute("DELETE FROM labels WHERE id = ?1", params![label_id]).unwrap();
        let got = db.get_session_in_progress().unwrap().unwrap();
        assert_eq!(got.label_id, None,
            "ON DELETE SET NULL must blank the dangling reference");
        assert_eq!(got.accumulated_secs, 60,
            "the rest of the row stays intact");
    }

    fn ended(start_iso: &str, notes: Option<&str>, label_id: Option<i64>) -> Session {
        Session {
            start_iso: start_iso.into(),
            duration_secs: 600,
            label_id,
            notes: notes.map(str::to_string),
            mode: SessionMode::Timer,
            uuid: super::super::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }
    }

    #[test]
    fn saving_a_session_clears_its_snapshot_in_the_same_write() {
        let db = Database::open_in_memory().unwrap();
        db.hold_ended_session(&sample(600)).unwrap();
        db.insert_session_clearing_snapshot(&ended("2026-05-13T10:00:00", None, None))
            .unwrap();
        assert_eq!(db.get_session_in_progress().unwrap(), None);
        assert_eq!(crate::db::list_sessions_from_db(&db).unwrap().len(), 1);
    }

    #[test]
    fn saving_leaves_the_snapshot_of_a_newer_session_alone() {
        // Save runs in the background on GTK; a session started right
        // after has already written its own snapshot.
        let db = Database::open_in_memory().unwrap();
        let newer = SessionInProgress { start_iso: "2026-05-13T11:00:00".into(), ..sample(5) };
        db.set_session_in_progress(&newer).unwrap();
        db.insert_session_clearing_snapshot(&ended("2026-05-13T10:00:00", None, None))
            .unwrap();
        assert_eq!(db.get_session_in_progress().unwrap(), Some(newer));
    }

    #[test]
    fn a_failed_save_keeps_the_snapshot_for_recovery() {
        let db = Database::open_in_memory().unwrap();
        db.hold_ended_session(&sample(600)).unwrap();
        // The write itself fails, as on a full disk.
        db.conn.execute_batch(
            "CREATE TEMP TRIGGER fail BEFORE INSERT ON sessions BEGIN SELECT RAISE(ABORT, 'disk full'); END;",
        ).unwrap();
        let r = db.insert_session_clearing_snapshot(&ended("2026-05-13T10:00:00", None, None));
        assert!(r.is_err());
        assert_eq!(db.get_session_in_progress().unwrap(), Some(sample(600)));
        assert!(crate::db::list_sessions_from_db(&db).unwrap().is_empty());
    }

    #[test]
    fn a_note_of_only_whitespace_is_saved_as_no_note() {
        let db = Database::open_in_memory().unwrap();
        db.insert_session_clearing_snapshot(&ended("2026-05-13T10:00:00", Some(" \n\t"), None))
            .unwrap();
        db.insert_session_clearing_snapshot(&ended("2026-05-13T12:00:00", Some(" kept as typed "), None))
            .unwrap();
        let notes: Vec<Option<String>> = crate::db::list_sessions_from_db(&db)
            .unwrap()
            .into_iter()
            .map(|(_, s)| s.notes)
            .collect();
        assert_eq!(notes, vec![None, Some(" kept as typed ".to_string())]);
    }
}
