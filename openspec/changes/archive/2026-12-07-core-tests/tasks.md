# Tasks: core-tests (P16 part a)

Base: a601e86bafa98e902dd94d10b1318f67805c718a. Suites on it: core 1747 + 18 integration (run 2026-12-07); GTK 250, android lib 373 (same commit, run at its hand-over).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded; not needed, no Android code)
- [x] 1 Understand (said back, Janek "Go": three parts, core first)
- [x] 2 Propose (approved: Janek "Go" 2026-12-07; pre-build agent: seven questions, answered below)
- [x] 3 Build (core 1731 + 18, was 1747 + 18: 16 tests merged or deleted as listed; clippy core all-targets and CI `-D warnings` clean; check-specs green)
- [x] 4 Review (round 1; its fixes test-only, so no fix re-review), then `/simplify` (four angles, applied below)
- [x] 5 Specs, docs, list (no spec delta; check-specs green; REFACTORING.md: slices 1 to 7 and their seven items out, P16 row notes part a; OPEN-ISSUES untouched)
- [x] 6 Verify and hand over (see Hand-over)
- [x] 7 Ship (no deltas to merge; folder archived; check-specs green; Janek "go" on the message 2026-12-07)

## Pre-build questions (agent), answered (my calls)
1. 5.2: assert the end bell, not `stopwatch_on()` (in 5.2). 2. 7.2: arrays plus the constants in no array, distinct across families (in 7.2). 3. 6.2: keep `Sound` (in 6.2); `session/mod.rs`'s own helpers are 5.4's. 4. 2.5: count-only uses outside `events.rs` (in 2.5). 5. Proof list is 4.2, 5.2, 7.2. 6. `insert_sip` returns the `Result`. 7. Twelve callers, uuid return stays.

## How each task is proved
No behaviour changes, so there is no failing test first. Each task: the whole core suite stays green, and the test count changes only by the merges and deletions listed. A test that is made stricter (4.2, 5.2, 7.2) is proved by breaking the code it guards for one run (named in the task) and seeing it fail, then restoring.

## Review Focus
- **A merged test that lost an assert:** each merge keeps the union of the asserts of both tests → read the pairs side by side.
- **A literal shortened with `..base` that silently took a different value from the base** (start time, mode, label, note): the asserts of that test still pass only if the value did not matter; where a test reads a field, the field stays spelled out.
- **A living spec naming a test:** none of the deleted or renamed tests is named (`check-specs.sh`).
- **The fuzz tests' speed:** the counted events come from `COUNT(*)`, so the assert reads the same number.

## 1. Sessions and events (#224)
- [x] 1.1 `db/sessions.rs`: the full `Session { … }` literals (97, two of them helper bodies) become `Session { <fields the test reads>, ..sit(…) }` or `..guided_named(…)`; `session_on` builds on `sit`. Done as a new local base `at(start_iso, secs)` (Timer, no label, note or file), since `sit` takes unix time and the literals hold ISO strings; 94 literals use it, `session_on` too.
- [x] 1.2 Merge the pairs, keeping both sets of asserts: `update_session_unknown_id_is_noop` into `update_session_unknown_id_emits_no_event`; `delete_session_unknown_id_is_noop` into `delete_session_unknown_id_emits_no_event`; `delete_all_sessions_on_empty_db_returns_zero` into `delete_all_sessions_on_empty_database_emits_no_events`; the four `SessionMode` string tests into one table test. The unknown-string test stays apart (it pins what is rejected); the other three are `session_mode_db_strings_are_canonical_and_round_trip`.
- [x] 1.3 `db/events.rs` `apply_event_with_unknown_kind_records_but_skips_dispatch`: the `Event` from `synth_event`.

## 2. Test helpers and events (#233)
- [x] 2.1 `test_helpers.rs`: `synth_session_insert`/`_update` and `synth_label_insert`/`_rename` each share one private body taking the kind; `drain_events` marks every pending id in one transaction; `sample_event` uses `DEVICE_A`; `looks_like_uuid_v4` is `Uuid::parse_str(s).is_ok_and(|u| u.get_version_num() == 4)` plus the lowercase-hyphenated form check it has today; the module doc says what is `pub(crate)`. Update and rename are the insert with another `kind` (`Event { kind, ..insert }`), no third body.
- [x] 2.2 New `test_helpers::events_of(db) -> Vec<Event>`; the 16 `pending_events()…map(|(_, e)| e)` sites use it (`.find`/`.next` on its result), and a collect followed by `replay_events` becomes `push(from, to)`. `audio_files.rs`'s local `fn events` goes.
- [x] 2.3 `labels.rs` `make_conflict` and `error.rs:227`: `synth_event`; `presets.rs:423`: `event_payload`.
- [x] 2.4 `db/mod.rs`: one `insert_sip(db, id, accumulated, mode) -> rusqlite::Result<usize>` for the three `session_in_progress` INSERTs. Without `accumulated`: no test reads it.
- [x] 2.5 `presets.rs` fuzz loops (948-960, 1052-1061, 1101-1108) and the count-only `pending_events().unwrap().len()` uses outside `db/events.rs`: `sent(db)` (`COUNT(*)`). Tests of `pending_events` itself keep calling it.

## 3. Bell sounds and interval bells (#240)
- [x] 3.1 The five `synth_*` helpers in `bell_sounds.rs` (283, 301) and `interval_bells.rs` (359, 386, 411) wrap `synth_event`. Their fixed `event_uuid`s stay (`Event { event_uuid, ..synth_event(..) }`), so a replay of the same synth stays a duplicate.
- [x] 3.2 `orchestrator.rs` `seed_custom_bell_sound`: takes the MIME (`"audio/ogg"`, `"audio/wav"`) instead of the extension and reads the file extension from the inserted row's `BellSound::extension()`; the hand table goes. Its twelve callers pass the MIME; it still returns the uuid.

## 4. Sync (#262)
- [x] 4.1 `ManifestGetFails` becomes `Scripted::gets(..).on(..)`; the other three wrappers stay (proposal).
- [x] 4.2 `push_on_empty_pending_uploads_zero_files_but_creates_events_dir` runs on `Scripted` and asserts the `MKCOL` of the events folder in `take_requests()`. Proof: delete the `ensure_events_dir_exists()` call for one run: the test fails. The path is `Meditate/events`; the call is `ensure_dir(&self.events_dir())` in `push`. Proof done: the test failed with it removed.
- [x] 4.3 `coordinator.rs`: `full_drain_loop_two_passes` and the two stochastic tests call `drain` with a pass closure instead of their hand-written loop; `release_no_op_when_in_flight_was_already_taken_by_a_racing_request` is deleted (it re-implements `release` inline).

## 5. Session settings and cues (#276)
- [x] 5.1 `session/settings.rs`: delete `by_hand`, `same` and `from_db_builds_what_the_shells_built`.
- [x] 5.2 `from_db_gates_prep_starting_bell_and_cues_by_mode` checks the stopwatch flag where it acts: with the end bell switched on in `configured_db`, the stopwatch shapes get no end bell and the countdown shapes get one (`stopwatch_on()` itself depends only on the shape, so asserting it could not fail). Proof: make `from_db` keep the end bell for a stopwatch for one run: the test fails. Proof done: `from_db` with `from_stopwatch_flag(false)` failed the test.
- [x] 5.3 `session/mod.rs`: `timer_countdown_settings`, `timer_stopwatch_settings`, `box_breath_settings` and `timer_prep_settings` use `..SessionSettings::default()`; `timer_settings_with_prep(p)` goes, its 14 callers call `timer_prep_settings(p, 600)`.
- [x] 5.4 The seven full `BellCue` literals (990, 1026, 1039, 2134, 2591, 2638, 2658) become `BellCue { <fields read>, ..starting_cue() }` or `cue_at`.

## 6. Bells and volumes (#290)
- [x] 6.1 The three `fn pct` go; callers use `BellVolume::from_percent`.
- [x] 6.2 `bells.rs`: `interval_row` becomes `row(kind, m, j, true)` (asserts that read its uuid strings follow); `fixed_bell`/`interval_bell` share one literal (`signal_mode: Sound` stays; `cue` is `Both` and would add vibration effects).

## 7. Small modules (#304)
- [x] 7.1 `time.rs`: delete `unix_now_is_monotonic_across_a_real_sleep`.
- [x] 7.2 `seeds.rs`: the four uuid-distinctness tests become one: every uuid of the bundled arrays (labels, all `BUNDLED_BELL_SOUNDS` rows, patterns) plus the constants in no array (the preset uuids) is distinct across all families; delete `default_labels_array_aligns_with_uuid_constants` and `bundled_vibration_patterns_array_aligns_with_uuid_constants`. Proof: give one bell row a uuid of another for one run: the test fails. The preset uuids come from `default_presets()`; 22 uuids. Proof done: a doubled bell uuid failed the test.
- [x] 7.3 `format.rs`: delete `parse_prep_secs_constants_have_expected_shape`; its compile-time check (default within min and max) moves next to the constants as `const _: () = assert!(…);`.
- [x] 7.4 `timer.rs`: merge `stopwatch_survives_simulated_process_restart` into `running_stopwatch_round_trips_through_json`, and `stopwatch_elapsed_grows_with_now` into `stopwatch_elapsed_is_now_minus_started_at`. Both duplicates deleted (each repeated its partner's assert with other numbers).

## 8. Wrap-up
- [x] 8.1 Whole core suite, clippy core all-targets and CI `-D warnings`, check-specs; REFACTORING.md: the seven items out, P16 row notes part a.

## Review round 1 (reviewer agent + `/code-review` high)
Fixes are test code only (no behaviour, data or sync), so no fix re-review is needed (`/spec` step 4).
- [x] R1.1 (reviewer, IMPORTANT) The deleted `by_hand` comparison was the only check that `from_db` wires the stored signal mode and the session length: `from_db_gates_…` now stores Vibration for the Timer and asserts it, and adds an end-anchored bell that a countdown gets and a stopwatch doesn't. Proof done: `signal_mode_override: SignalMode::Both` and a stopwatch given 600 s each failed the test.
- [x] R1.2 (`/code-review`, important) The end-bell loop took its expectation from `stopwatch_on()`, the call `from_db` uses: each shape now has its literal expectation.
- [x] R1.3 (`/code-review`, important) `looks_like_uuid_v4` accepted uppercase: rejects it again.
- [x] R1.4 (`/code-review`, nit) The bell-sound seed borrows `extension()`: the table is now pinned with literals where it lives, `bell_sounds.rs::each_audio_type_is_stored_under_its_extension`.
- [x] R1.5 (both, minor) Three filter-then-map `pending_events` sites use `events_of`; one hand-written drain loop in `sessions.rs` uses `drain_events`; the count-only `pending_events().unwrap().is_empty()` asserts outside `db/events.rs` use `sent` (as 2.5).
- [x] R1.6 (`/code-review`, nit) `release_double_check_survives_real_contention` had become a copy of the drain race test after 4.3: merged into `drain_loop_leaves_no_orphan_re_trigger_under_concurrent_requests`, which runs with one racer and with eight.
- [x] R1.7 (reviewer, minor) `test_helpers.rs` module doc named a `pub(super)` helper as `pub(crate)`: says the rule instead of listing groups.
- Not changed: (reviewer) the production `const _` assert in `format.rs` is task 7.3, approved; it is compile-time only.

## /simplify (reuse, simplification, efficiency, altitude)
Applied (test code only; core 1730 + 18 after, clippy clean):
- S1 `at` moved to `test_helpers::timer_session` (`pub(crate)`); `guided_session` builds on it; the hand-written Timer `Session` literals in `labels.rs`, `events.rs`, `local_changes.rs`, `data_io.rs`, `db/mod.rs` and `orchestrator.rs` tests use it.
- S2 `events_of` at the remaining id-less `pending_events()` reads (about 60 sites: kind filters, `[0].1`, `.pop().1`, loops); `pending_events` stays only where ids are used, in `db/events.rs`'s own tests and in production.
- S3 `sent` renamed `unsent` (it counts what is not pushed yet); a local `sent` in `labels.rs` renamed `names`.
- S4 `drain_events` is `pub(crate)`; the four hand-written drains in `sync/settings.rs` use it.
- S5 Two label tests use `exchange`, one session test `push`.
- S6 `coordinator.rs`: `full_drain_loop_two_passes` deleted (a copy of `drain_runs_another_pass_for_a_request_made_during_a_pass` since 4.3); the race loop is two plain nested loops; the invariant is one assert.
- S7 `each_audio_type_is_stored_under_its_extension` builds its row with `new_sound`.
- S8 `looks_like_uuid_v4` compares with the uuid's own lowercase hyphenated text (covers length and case).
- S9 `seeds.rs`: dedup and compare the count instead of a fixed 22 (a new bundled row no longer breaks a test about distinctness).
- S10 `preset_config.rs`: the four-volume lists are `[..].map(BellVolume::from_percent)`.
- S11 `session/mod.rs`: `starting_cue()` inlined as `cue("start-sound")`; `BellCue` spelled one way.
- S12 `bells.rs`: `active()` and the slot-bell cue build on `cue(..)` (Sound kept; the asserted "p1" pattern kept).
Skipped, with reason:
- The `+ ".wav"` at one `seed_custom_bell_sound` caller stays: it is that test's hand-written expectation of the remote name, an oracle independent of `extension()`.
- Efficiency notes (race test's one-racer half spawns a thread; per-step preset lookups in the fuzz loops; `events_of(..).find`): milliseconds on test databases of a few rows; the agent itself advised leaving them.

## Hand-over (step 6)
Core 1730 + 18 integration green (was 1747 + 18: 17 tests merged or deleted, one added); clippy core all-targets and CI `-D warnings` clean; check-specs green. GTK and Android are untouched (the only non-test line is the compile-time `const` assert in `format.rs`). Non-test lines: +1 against the base; tests: about -1530. No hardware check: nothing a device could show.

Proposed commit message:

    core: tests say once what they need (P16 part a)

    The core tests spelled out whole sessions, cues and events where
    helpers existed, repeated each other, compared functions with their
    own copies and constants with themselves, and slept a real second.
    Shared bases (timer_session, events_of, unsent, cue) replace the
    copies, duplicates are merged, and the tests that checked nothing
    either go or now check what their name says: the empty push
    creates the events folder, every bundled uuid is distinct, and a
    session takes the stored signal mode and has no end bell or
    end-anchored bell as a stopwatch.

    REFACTORING #224, #233, #240, #262, #276, #290, #304.
