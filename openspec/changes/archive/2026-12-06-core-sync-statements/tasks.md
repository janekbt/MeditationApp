# Tasks: core-sync-statements (part 2a)

Base: a857f26a17492ed87ba57fc39af8a7941fb4aea5; suites on it: meditate-core 1718 + 18 integration green (run 2026-12-06, after the revert of attempt 1); meditate-android 370 and meditate (GTK) 243 green at this commit at part 1's hand-over. Attempt 1 and its lessons: `lessons.md`.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded; no Android UI touched)
- [x] 1 Understand (said back; Janek "Go" 2026-12-06)
- [x] 2 Propose (approved: Janek "Go" 2026-12-06; pre-build agent: three questions, answered as my calls in Notes)
- [x] 3 Build (core 1722 green)
- [x] 4 Review (four rounds, see below), `/simplify` after round 1 and after round 4
- [x] 5 Specs, docs, list (check-specs green; ARCHITECTURE.md, EVENTS.md, REFACTORING.md; OPEN-ISSUES.md had nothing)
- [x] 6 Verify and hand over (core 1724, android 370, GTK 243 green; clippy core clean; refactor package: no hardware-only check, nothing added to REFACTORING's hardware list)
- [ ] 7 Ship

## Review Focus
- A database from the last release (no seed at open, old index, no trigger): open seeds nothing new, swaps the index, adds the trigger -> 2.3.
- Two device rows from an older build: one row after open, the id the older build used, the larger clock -> 2.2.
- A fresh database opened twice at once: one row, no trigger error -> the seed's `WHERE NOT EXISTS` (2.1); not testable without two processes racing, reason: one statement.
- A device row already there (every existing database): the id stays -> existing `device_id_is_stable_across_database_reopens`.
- Wipe Local: keeps the device row, clock to 0, the kept id stays right -> existing `wipe_local_event_log_preserves_device_id`, `..._resets_lamport_clock_to_zero`.
- A replayed or duplicate event: no clock step, as before -> existing `replay_events_idempotent_under_repeat_application`.
- A session edit from 26.10.1 (no name key), before and after a clear -> existing `an_edit_without_a_file_name_keeps_the_stored_one`, 1.2.
- A peer on 26.11.x receiving a clear: reads it as missing (design.md, Risks); no test, that release's code.
- An empty id list to mark synced; ids of unknown events; a failure halfway -> existing `mark_events_synced_*`.
- An import with a session already here by id or by start and length, and a repeated row in one file -> existing data_io and `insert_imported` tests.
- A nested write that fails (savepoint through the cache) -> existing tx tests in mod.rs and `an_undone_write_reports_nothing`.
- An empty list (no sessions, no events): every statement here works on empty tables -> existing fresh-database tests.
- Strings: none.

## 1. #219 cleared file name
- [x] 1.1 Replace `an_edit_without_a_file_name_keeps_it_here_as_on_a_peer` by `sessions.rs::a_cleared_file_name_stays_cleared_on_every_device` (edit to `None`, `exchange`, both rows `None`). Expected: FAIL (old name back), then PASS after `update_session` drops its `or_else` and `recompute_session` falls back only when the winning payload has no key.
- [x] 1.2 `sessions.rs::an_older_apps_edit_after_a_clear_keeps_it_cleared`: insert "Body Scan", clear it, then apply a `session_update` with a higher clock and no `guided_file_name` key; row `None`. Expected: FAIL (the fallback finds the insert's name), then PASS when the fallback query takes the newest event with `json_type(payload, '$.guided_file_name') IS NOT NULL` and returns its value (null included).

## 2. Device row and events (#221, #232, #494)
- [x] 2.1 `device.rs::a_second_device_row_is_refused` (open, raw `INSERT INTO device`: Err). Expected: FAIL, then PASS with `seed_device` at open and the trigger (design.md). `device_id()` returns the id kept at open; `bump_lamport_clock` and `observe_remote_lamport` one `UPDATE ... RETURNING`. Callers of `device_id()` adapt. `lamport_clock_starts_at_zero_even_before_device_id_is_minted` goes (no database is without its row now; `lamport_clock_is_zero_on_a_fresh_database` keeps the rest). Proof: existing `device.rs` tests, the core suite.
- [x] 2.2 `device.rs::two_device_rows_from_an_older_build_become_one`: `release_v26_11_1_database` with two device rows (`'b'` clock 7, `'a'` clock 3), then the same reopened through `Database::init`: one row, id `'a'` (the test first asserts the raw `SELECT device_id FROM device LIMIT 1` gives `'a'` on that fixture, so the expectation is the older build's answer), clock 7. Expected: FAIL (the trigger alone keeps two rows), then PASS with the fold.
- [x] 2.3 Index swap and trigger on an old database: `mod.rs::a_database_from_the_last_release_gets_the_new_index_and_the_trigger` (26.11.1 fixture: `events_target_ts_idx` and `device_single_row` in `sqlite_master`, `events_target_idx` gone). And `events.rs::the_winner_of_a_target_is_found_without_sorting` (`EXPLAIN QUERY PLAN` of `winning_mutate`'s mutate query names `events_target_ts_idx` and no `TEMP B-TREE`). Expected: both FAIL, then PASS.
- [x] 2.4 `mark_events_synced` one statement inside `tx()`. Proof: existing `mark_events_synced_*` (refactor).
- [x] 2.5 `insert_imported`: one scan `SELECT uuid, start_iso, duration_secs FROM sessions` fills both sets; `session_start_duration_pairs` goes (callers checked: only `insert_imported` and tests). Proof: existing import tests (refactor).

## 3. Smaller ones (#223, #503)
- [x] 3.1 `tx()`, `commit`, `Drop` and `snapshot` through `prepare_cached` (the two-statement undo as two). Proof: tx tests in mod.rs (refactor).
- [x] 3.2 The Box Breath seed rows in one helper (`insert_box_breath_defaults`), used by `seed_box_breath_phases` and `wipe_local_event_log`; `query_sessions_from_db` one SQL whose label clause is `label_id = ?1` or `?1 IS NULL`, the notes clause `?2 = 0 OR notes != ''` (see Notes); `emit_event` uses `mint_uuid()`; `winning_mutate(target, EntityKind)` with the kinds from `EventKind::ALL` filtered by entity (no second table to keep in step), `row_should_exist` as a guard; stale docs (`session_start_duration_pairs`' leftovers, `mark_events_synced`'s, `device.rs`'). Proof: existing filter, wipe, seed and replay tests (refactor).

## Notes
- Pre-build agent, answered as my calls:
  - A fold that fails at open (a sync holds the lock past the wait): log and go on with the `LIMIT 1` id, retry on the next open, as `adopt_old_list` does; two rows harm nothing more than today (the clock UPDATE touches both). An ordinary open stays read-only (`opening_during_a_sync_write_does_not_wait`).
  - `query_sessions_from_db`: one SQL with `?1 IS NULL OR label_id = ?1` would lose the partial index `sessions_label_idx` (a label filter would walk every session per page). Two fixed strings keep it and still drop the hand-kept clause and param vectors; #223's "one fixed SQL" is done in that form.
  - EVENTS.md's `guided_file_name` exception changes with #219 ("no key", not "no name"); it is in step 5.
- 1.1, 1.2: both failed first (old name back), pass with the change.
- 2.1, 2.2: both failed first (second row stored; two rows kept). On the 26.11.1 fixture the older build's `LIMIT 1` reads `'a'` though `'b'` was inserted first (the primary-key index), which the test pins before the open.
- 2.3: both failed first (`events_target_idx` there; `SEARCH ... USING INDEX events_target_idx` plus `USE TEMP B-TREE FOR ORDER BY`). The winner query is a const (`LATEST_MUTATE`) so the plan test asks about the real string.
- `lamport_clock_starts_at_zero_even_before_device_id_is_minted` removed (2.1).

## Review round 1 (2026-12-06): two reviewers (data/sync, completeness/rules) and `/code-review` high
- Both reviewers, IMPORTANT: 26.11.0/26.11.1 sent `null` for a name their row lacked (after a round trip through 26.10.1), so #219 clears such names at the next rebuild. Checked in `git show v26.11.1` (no fallback in `update_session`, the rebuild skipped `null`; ab256a9f not in the release). Asked: Janek keeps #219 as built ("Es ist mir ganz egal, was bei diesem seltenen Fall passiert"); proposal and design say so.
- Both reviewers, MINOR: the scenario's THEN is the card, the test checks the stored name; true only off the library. Scenario narrowed to a local folder file.
- `/code-review`, nit: the requirement claimed the clear holds although a 26.11.x edit sends the old name back. Requirement worded for 26.11.x.
- Data reviewer, MINOR: no test for a fold that fails at open. Added `mod.rs::two_device_rows_fold_at_the_next_open_when_a_sync_holds_the_lock` (passes; probed by letting the fold's error abort the open: fails, restored). Found writing it: the first open after an upgrade from 26.11.x writes (the new index), so a fold can only fail on a later open; the test builds that state.
- `/code-review`, nit: `winning_mutate` derived its kinds at runtime from `EventKind::ALL` (a Vec per call, order-dependent). Now `EntityKind::row_kinds()`, an exhaustive match.
- `/code-review`, pre-existing: `list_sessions_filtered` used `?1 IS NULL OR label_id = ?1` too; both queries now share `label_clause`.
- `/code-review`, nit: docs (EVENTS.md, ARCHITECTURE.md, REFACTORING.md): step 5.
- No fix changes behaviour beyond what Janek decided on #219 (refactors and a test), so no second review round; `/simplify` next.

## /simplify (2026-12-06), four angles
- Efficiency: `winning_mutate` ran two statements (delete MAX, then the mutate). Now one, `LATEST_MUTATE` with `NOT EXISTS` a delete at the same clock or later (no sentinel value; the index still gives the order, the plan test passes). The tie rule had no test on the base (probe `>=` -> `>` passed the whole suite); added `events.rs::a_delete_with_the_same_clock_as_an_edit_wins` (fails under that probe, passes restored).
- Efficiency: `seed_device` read the id and counted rows in two queries on every open; now one (`SELECT device_id, (SELECT COUNT(*) FROM device) ... LIMIT 1`), the id test still pins `'a'`.
- Efficiency: the four Box Breath rows as one multi-row INSERT.
- Altitude, simplification, reuse: `EntityKind::row_kinds()` was a second kind table with a dead error branch (and the derived form before it depended on declaration order). `winning_mutate` now takes `[insert, update, delete]: [EventKind; 3]`: one argument, checked by the compiler, no table, no error branch. This is #223's item in that form.
- Altitude: `mark_events_synced`'s JSON built with `format!` (no error path that can't happen, no wrong `Decode` label).
- Reuse: the device test counts through `query_one`; `release_v26_11_1_connection` split out of `release_v26_11_1_database` so the fold test doesn't copy the fixture setup.
- Simplification: REFACTORING.md lines on #219, #223 (`winning_mutate`, `session_start_duration_pairs`, its doc) and #494 are stale: step 5.
- Altitude, out of scope: the guided-name fallback in `recompute_session` repeats the winner order of `LATEST_MUTATE`; it belongs to 2b's shared lookup (lessons.md, part 2b).
- Simplification, kept: the raw `LIMIT 1` check in `two_device_rows_from_an_older_build_become_one` documents why `'a'` is the right survivor (the expectation comes from the older build's query, not from the code under test).
- Core 1724 green, clippy clean.
- Step 5, found while updating REFACTORING: #221 also named plain `prepare` in `delete_all_sessions` and the start-up rebuild scan; both now `prepare_cached` (the third, in `reclaim_suffixed_names`, goes with part 2b). Core 1724 green.

## Review round 2 (2026-12-06): fix review of round 1 and /simplify (fresh agent and `/code-review` high)
- Fix reviewer: PASS, no findings.
- `/code-review`, important: the single-statement `LATEST_MUTATE` checked "no delete as new or newer" for every mutate candidate, so a tombstoned target with k edits cost about k² index rows (the base: two seeks). Now the newest mutate is taken first (`LIMIT 1` subquery) and the delete checked once: still one statement, plan test passes, tie test fails under the `>=` -> `>` probe and passes restored.
- `/code-review`, nit: `[insert, update, delete]` as one array lets a caller swap the delete into the wrong place without a compiler error, so the /simplify note above claimed too much. Back to the base shape, the delete a separate argument (`[insert, update], delete`). #223's "take `EntityKind`" is not done: its three forms tried here each lost something (a runtime table in declaration order, a second hand-kept table with a dead branch, an unnamed delete); the base shape is the safest.
- `/code-review`, pre-existing: with two device rows unfolded, the clock reads the first row while the id is `'a'`; suggested `WHERE device_id = ?`. Rejected: older builds stamped their events with the first row's clock, so counting only the kept row could stamp new events below the device's own older ones; both rows count up as on the base until the fold takes the larger.
- `/code-review`, nit: the first open after an upgrade (building the new index; seeding a device row an old database never had) needs the write lock and fails with BUSY if a sync holds it longer than the wait. Set aside: every schema addition opens this way, the apps open before their sync worker starts, and only a re-upgrade after running 26.11.1 drops an index again.
- `/code-review`, nit: a failed fold only reaches the log. Set aside: it mends itself at the next open (AGENTS.md's exception), pinned by `two_device_rows_fold_at_the_next_open_when_a_sync_holds_the_lock`.
- Core 1724 green, clippy clean.

## Review round 3 (2026-12-06): fix review of round 2 (fresh agent and `/code-review` high)
- Fix reviewer: PASS, no findings.
- `/code-review`, important: with two device rows unfolded, `UPDATE ... RETURNING` hands back the rows in no guaranteed order, so a stamp could come from the smaller clock (the round-2 rejection assumed the first row). Now the step sets every row to `MAX(all clocks, remote) + 1` and `lamport_clock()` reads `MAX`, so any row is right. Test: the fold test bumps while the rows are still two (expects 8 over clocks 0 and 7) and checks the folded row keeps 8; failed first (1), passes.
- `/code-review`, nit: the plan test passed on any step naming the new index, so the round-1 k² form passed it too. It now also refuses `SCAN events` and requires every `events` step to be a `SEARCH ... events_target_ts_idx (target_id=?`, which catches a query that walks the whole log. It still can't tell the round-1 per-candidate check from today's single check (both plans are index seeks); that cost is only visible in a timing, which is no unit test.
- `/code-review`, nit: the failed fold only logs; its clock is now pinned by the test above.
- Core 1724 green, clippy clean.

## Review round 4 (2026-12-06): fix review of round 3 (fresh agent and `/code-review` high)
- Fix reviewer: PASS, no findings. `/code-review`: no bug, four nits on the tests, fixed without another round (minor only):
  - The fold test now asserts the two rows are still there after the blocked open, and that `lamport_clock()` reads 7 (the larger) before the bump; `LIMIT 1` would read 0.
  - The plan test now also requires the delete check to seek `(target_id=? AND lamport_ts>?)`.
  - The failed fold only logging: set aside as in round 2.
- Core 1724 green.

## Hand-over
- Refactor package (P15 part 2a): commits after the simulated tests and Janek's go on the message. No device test: nothing a person can see changed; #219 has no editor that clears a name.
- Proposed commit message:

  core: one device row, one winner query, fewer statements per sync

  Recording an event read the device row up to five times, a push
  marked its events one UPDATE each and an import scanned the sessions
  twice. The device row is now seeded at open and kept to one row by a
  trigger (two rows an older build left become one), a clock step is
  one statement, the winner of a target is one index seek, a push marks
  its events in one statement and an import reads the sessions once.
  Transaction statements go through the statement cache (#503).

  A session edit that clears the guided file name now clears it (#219);
  only an edit without the key keeps the stored one.

  Also #494 (the index), #232's device row, most of #221 and #223.
