# Core: fewer statements per sync event (P15 part 2a)

## Why
Every recorded event runs about five statements for the device row alone, a push marks its events one UPDATE each, an import scans the sessions table twice and the transaction statements are parsed on every write. On a wipe-and-pull or an import of thousands of sessions that is tens of thousands of statements on the phone's storage. A session edit that clears the guided file name would bring the old name back. REFACTORING #219, #221 (without the reclaim part), #232 (the device row), #494, #503, and the #223 cleanups that don't touch the rebuild.

Part 2a of the plan in `lessons.md`: statements only. The rebuild (#227, #238, the conflict names, bundled items) is part 2b, after its own design.

## What Changes
- An edit that clears a session's guided file name clears it on every device on this release; an edit with no name at all (a release before file names) keeps the stored one, also after a clear (#219). No editor clears it today, so nobody sees a difference yet.
- No other visible change:
  - Device row (#221, #232): seeded once when the database opens; two rows left by an older build become one; a trigger refuses a second row; a clock step or an observation is one `UPDATE ... RETURNING`; the device id is read once per open and kept on the `Database`.
  - Index (#494): `events(target_id, lamport_ts, device_id)` replaces `events(target_id)`.
  - `mark_events_synced`: one statement (`id IN (SELECT value FROM json_each(?1))`), still inside `tx()`.
  - Import: one scan reads the stored uuids and start/length pairs; `session_start_duration_pairs` folds into it.
  - Transactions (#503): BEGIN, SAVEPOINT, RELEASE, ROLLBACK and COMMIT through the statement cache.
  - Smaller ones (#223): `mint_uuid()` in `emit_event`; the wipe and the seed share one Box Breath seed; `query_sessions_from_db` two fixed SQL strings (one would lose the label index); `winning_mutate` one statement instead of two (the `EntityKind` argument tried and left for part 2b, see tasks.md round 2); stale and misplaced docs.
- Left out, to part 2b: everything in the rebuild (`from_payload`, the generic upsert, `prepare_cached` in the `recompute_*`, `latest_mutate`), the name-conflict code and `reclaim_suffixed_names`' statements (they go with conflict names as a read), #227 and #223's two-pass check.
- Left out, already gone on the base: #223's `data_io.rs` note check, the `best_streak`/`daily_totals`/`streak` forwarding pairs, the `uuid` calls in `sessions.rs`.

## Decisions
- Part 2a scope as said back (Janek, "Go" 2026-12-06).
- #219 stays as built although released data can trip it (both reviewers, round 1): 26.11.0 and 26.11.1 send `null` for a name their row lacks, which happens only on a device that went back to 26.10.1, pulled a session there and came forward again; an edit of that session on 26.11.x then clears its name everywhere on this release. Janek, 2026-12-06: "Es ist mir ganz egal, was bei diesem seltenen Fall passiert, wir lassen das so und erledigen 219".
- The single device row is held by a trigger, additive, no migration (Janek, 2026-12-06, attempt 1).
- #219: `update_session` drops its own fallback; `None` clears. Both editors pass the stored name on (GTK `log/imp.rs:999`, Android `ui.rs:6578`, "Mode and guided file stay as they were") (my call).
- #219's rebuild falls back to the newest event that carries the key at all (`json_type(payload, '$.guided_file_name') IS NOT NULL`), so a cleared name stays cleared when an older app edits the session later (my call; found in attempt 1).
- Two device rows from an older build: keep the id that build's `SELECT device_id FROM device LIMIT 1` returns (the same query, so the id its events carry) with the larger clock of the two, so the clock never goes back; a fold that fails logs and waits for the next open (my call).
- The device id is read at open, after the seed, and kept on the `Database`; `device_id()` returns `&str` (my call).

## Capabilities
### Modified Capabilities
- `log`: a cleared guided file name stays cleared on every device.

## Impact
- Core: `db/device.rs`, `events.rs`, `sessions.rs`, `seeds.rs`, `schema.rs`, `mod.rs`, the `winning_mutate` callers (`labels.rs`, `presets.rs`, `interval_bells.rs`, `bell_sounds.rs`, `guided_files.rs`, `vibration_patterns.rs`), `device_id()` callers (`sync/orchestrator.rs` test, `examples/sync_smoke.rs`, tests)
- GTK: none
- Android: none
- Translations: none
- Data: an index swapped and a trigger added, both `IF NOT EXISTS`, read fine by the last release; two device rows folded to one (design.md); no event or payload change
- Android build environment: untouched
- Docs: ARCHITECTURE.md (device row), EVENTS.md (the `guided_file_name` exception: no key, not no name), REFACTORING.md, OPEN-ISSUES.md
