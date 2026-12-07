# Tasks: core-kept-items (P15 part 3c)

Base: 396839952e3e48dbb02b307b589b962b325c5fa3. Suites on it: core 1744 + 18 integration, GTK 249, android lib 372, all green (run 2026-12-07).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Android glue `ui.rs` touched, no `.slint` change)
- [x] 1 Understand (said back, Janek "Go"; decisions in the proposal)
- [x] 2 Propose (approved: Janek "Go" 2026-12-07; pre-build agent: eight questions, answered in Notes)
- [x] 3 Build (core 1747 + 18, GTK 249, android lib 373; clippy core+GTK all-targets, CI -D warnings, Android aarch64 clean)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review (rounds 1 to 3; `/simplify` after round 1 and again after round 3)
- [x] 5 Specs, docs, list (REFACTORING #289, #303, #487 out, P15 ticked, hardware line; OPEN-ISSUES #309, its HH row entry and the #487 sync bullet out; check-specs green)
- [x] 6 Verify and hand over (core 1747 + 18, GTK 250, android lib 373; clippy core+GTK all-targets, CI -D warnings, Android aarch64 clean; non-test lines -51 against the base. Refactor package: the hardware-only check is in REFACTORING.md "Hardware tests after the refactoring")
- [x] 7 Ship (deltas merged, folder archived, check-specs green; Janek "Go" on the message 2026-12-07)

## Review Focus
- **A status write that fails on a pass that also failed:** the pass's own error wins → 1.2.
- **A database refused for the success write only** (busy, full disk): the status keeps showing what it showed before (the old error, if any, rolls back with the success time) until the next pass writes it; a background job that mends itself, so only the log changes → 1.1, no message.
- **An export started just before midnight:** the name takes the moment the dialog opens, as GTK today → 2.1 fixes `now`.
- **A lead-in length at the float edge** (1.235 is 1.23499… as f64): still 1240 → 3.1 keeps the existing scenario.
- **A lead-in length changed between two bells on Android:** the cache is keyed by length, a new length builds new samples → 4.1.
- **A sound deleted while a sync downloads it:** its `.part` stays for the startup sweep, so the download's rename doesn't fail → 5.8.
- **An old Android preset Undo after the JSON round trip is gone:** Undo keeps the `PresetConfig` itself → existing Undo source tests and 6.3.
- **Another language:** no strings change; the week start on Linux reads the same libc value → existing stats tests.

## 1. Sync outcome (#487 sync bullet, claim 1)
No spec delta: both apps only log the pass's result. The refusal is a `BEFORE INSERT ON sync_state WHEN NEW.key = '…'` trigger as in `db/test_helpers.rs` (the write is an upsert, so it fires on an existing row too); a blanket trigger would stop the pass before the server call.
- [x] 1.1 `runner.rs::a_failed_status_write_keeps_a_successful_pass`: trigger on `nextcloud_last_sync_unix_ts`, a pass that succeeds returns Ok. Expected: FAIL (Db) then PASS. Fix: `record_outcome` logs its error (`diag::log("sync.status", …)`) and the pass returns `result`.
- [x] 1.2 `runner.rs::a_failed_status_write_keeps_the_passs_own_error`: no stored error, trigger on `nextcloud_last_sync_error`, a 500 returns `RunError::Sync`. Expected: FAIL then PASS.

## 2. Export name (#487)
- [x] 2.1 Core `data_io::export_file_name(now: NaiveDateTime) -> String` and `time::now_local_naive()` (callers pass it; GTK's chrono has no clock of its own); test `the_export_file_is_named_after_its_moment` (14:20:30 on 2026-12-07 → `meditate-backup-2026-12-07_142030.csv`). Expected: compile stub, FAIL, PASS.
- [x] 2.2 GTK `suggested_export_filename` goes, `preferences.rs` calls core with `now_local_naive()`; Android `ui.rs` export calls core. Source test `app.rs::the_export_takes_its_name_from_core` (names `export_file_name(`, no `meditate-sessions-`). Kotlin fallback `meditate-backup.csv`. Expected: FAIL then PASS.

## 3. Lead-in length (#303, #309)
- [x] 3.1 `settings_keys.rs::a_typed_lead_in_length_is_rounded_once` (0.1049 → 100, 0.105 → 110, 1.005 → 1010; the last one fails without the guard). `lead_in_ms` rounds hundredths once with `+ 1e-9` before `round`, NaN → `lead_in::MIN_MS`; the reader clamps the stored ms without the trip through seconds; no literal `100`. Existing `the_lead_in_is_off_and_a_tenth_of_a_second_until_set` stays green. Expected: FAIL then PASS.

## 4. Android lead-in noise (#487, #303)
- [x] 4.1 `ui.rs` `lead_in()`: still reads `bluetooth_wake_lead_in` on every bell (switch and length, synced changes count at once); off returns empty and leaves the cache; a `thread_local` `(ms, Rc<Vec<i16>>)` builds `lead_in::samples` only when the length changed (both callers are on the UI thread). Source tests that pin the old body (`app.rs` around 6845, `alarm_volume.rs:317`) follow the new code. Proof: the source tests updated first and failing, then green. Hardware check to REFACTORING.md "Hardware tests": phone, Bluetooth headphones, lead-in on, a session with interval bells and a bell preview: every bell has its noise; change the length, the next bell's noise has the new length.

## 5. Core code only, nothing visible (#303, #289)
Each proven by the existing tests of that module staying green; a task that deletes a test says so.
- [x] 5.1 Chart period: `ChartPeriod` gets its unit; `aggregate_for_chart_period` and `chart_unit_for_days` share it, the "lockstep" pair goes; the smoke loop that asserts nothing is deleted. GTK `stats/imp.rs` and Android call the unit.
- [x] 5.2 Time helpers: one `time::local_dt(unix)` for the six `timestamp_opt(..).single()`; one local ISO parse with the year check for `time.rs` and `data_io.rs` (only the `T` form is shared; the space fallback stays in `time.rs`, so no backup line imports differently); one named `fixed_offset` fn; `ISO_DATE` const for `"%Y-%m-%d"`.
- [x] 5.3 `local_folder.rs`: `sort_by_cached_key` for the folder sort and `by_name`; `folder_title`/`folder_label` share the path display; `ListSort` mapping from one table.
- [x] 5.4 `goal.rs`: `GoalStatus`'s early return goes, status derived (goal 0 stays not reached: existing goal tests).
- [x] 5.5 `seeds.rs`: the end bell built once.
- [x] 5.6 Docs: `preview.rs` names every preview on both apps; `contrib.rs` says daily goal.
- [x] 5.7 Private or merged: `lead_in::is_bluetooth_sink` private; `prep_target_duration` folded into `prep_plan_from_db` (its tests move to the reader); one `parse_hms_duration` arm; `format_time`/`format_duration_brief` share one split.
- [x] 5.8 `audio_files.rs`: one id rule (the part before the first `.`) for both walkers. Test `remove_sound_files_takes_only_that_uuids_files` gains a `<uuid>.ogg.part` that stays (R2.1; first built as one that goes).
- [x] 5.9 `preset_config.rs` (#289): `edit_interval_bell` converts by reference, no clones; `bells_summary` and `session_summary` become one call that reads the stopwatch flag once, GTK `timer/imp.rs` and Android `ui.rs` call it; the summary tests follow.

## 6. Both apps decide once (#487)
- [x] 6.1 CSV format: core `CsvFormat { Backup, InsightTimer, MeditationAssistant }` with `parse` ("meditate", "insight", "meditation-assistant"; anything else is `Backup`, as Android reads it today), the reader and its log tag (`import.csv`, `import.insighttimer`, `import.meditation_assistant`); GTK's import and Android's pick call it (S4: no GTK wrapper). The Android test `each_picked_csv_kind_reads_with_its_own_format` reads through core (see Notes). Expected: compile stub, FAIL, PASS.
- [x] 6.2 Media anchor: core `MediaStatus::anchor(now)`; GTK `mpris.rs` and Android `app.rs` (two places) use it. Core test `the_media_anchor_is_the_start_while_running_and_the_position_while_standing`. Expected: compile stub, FAIL, PASS.
- [x] 6.3 Android preset snapshot: `snapshot_setup -> PresetConfig`, Undo keeps the config, `.to_json()` only where stored; the source tests naming `apply_preset_json` follow.
- [x] 6.4 Android Log grouping parses each start once (`app.rs` card and `log_days`); existing log grouping tests stay green.
- [x] 6.5 Week start: `locale_week_start_dow` moves to GTK `format.rs`; core keeps `week_start_from_sunday_one`; the doc references in `date_math.rs`, `contrib.rs`, `insights.rs` follow; the Android guard test (`app.rs` around 1925) is deleted, it can no longer happen.

## 7. Docs
- [x] 7.1 REFACTORING.md: #289, #303, #487 out, the P15 row ticked with part 3c; the hardware line from 4.1. OPEN-ISSUES.md: #309 out (section and the HH row of the batch table), the #487 sync bullet out.

## Review round 1 (our reviewer and `/code-review` high, 2026-12-07)
Both: no behaviour bug; spec compliance PASS. Fixed (all minor, comments, docs and one test; no behaviour, so no fix review):
- R1.1 (both) doc comments left on the wrong item: `export_csv`'s on `CsvFormat`, GTK's `Parse` doc on `refresh_after_job`, the Bluetooth test's doc on the export test.
- R1.2 (both) comments naming removed names: `time.rs` module doc (`now_local`), `main.slint` (`chart_unit_for_days`), `app.rs` (`read_picked_csv`); REFACTORING's P17 note (`snapshot_setup_json`).
- R1.3 (both) the export scenario for both apps had only the Android test: split into an Android and a Linux scenario, new GTK source test `preferences.rs::the_export_takes_its_name_from_core`.
- R1.4 (reviewer) task 6.1 named a core test that the Notes replaced: the task line follows the Notes.
Rejected: none.

## /simplify after round 1 (four angles, 2026-12-07)
Done:
- S1 (efficiency, altitude) the interval-bell count was read by both apps beside `setup_summaries` and again inside it: `SetupSummaries.intervals`, read once (with the switch off too); both apps take it from there.
- S2 (altitude) `ListSort`'s table lost the exhaustive match: `ListSort::as_db_str` (a match) and `ListSort::ALL`, as the house `as_db_str` pattern.
- S3 (altitude) the lead-in reader rounded again in integers: every writer stores whole 10 ms, so it only clamps now (the guard on what sync brings).
- S4 (altitude, simplification) GTK's one-line `data_io::parse`: the import calls `format.read(&path)` with the error conversion.
- S5 (simplification) `file_id` takes the name, not the path; the name is read once in `remove_unowned`.
- S6 (altitude, simplification) `media_header` matches `bar.zip(anchor)` like `media_key`.
- S7 (reuse) Android source tests use `ui_code`/`ui_fn` instead of hand slicing.
- S8 (reuse) `format_hhmm` uses `hms`.
- S9 (simplification) `time::local_dt` is `pub`; Android's `local_date` and the edit dialog's start use it.
Skipped:
- S10 (efficiency) a borrowed `name_key`: the owned `unkeyed` list can't take a borrowed key, so it needs a second form; the agent itself advised against it (one small `String` per file on a short list).
- S11 (simplification) `SetupSummaries` as a tuple: with S1 it carries three values, the names now earn their lines.
Suites after: core 1747 + 18, GTK 250, android lib 373; clippy core+GTK all-targets, CI -D warnings, Android aarch64 clean.

## Review round 2 (fix review of S1-S9 and `/code-review` high, 2026-12-07)
Fixed:
- R2.1 (`/code-review`, IMPORTANT) the one id rule made a sound delete remove `<uuid>.ogg.part`, which may be a sync's download in flight: its rename then failed and the pass reported a local-file error for a sound just deleted. The delete leaves `.part` to the startup sweep again (as at the base); the test asserts it stays (failed first with the rule's removal).
- R2.2 (both) `ListSort::ALL` isn't compiler-checked on read: `view_and_sort_are_remembered` maps `ALL` through an exhaustive match (a new order can't build without touching the test, next to the `ALL` it must join) and round-trips every order. A prompt for the editor, not a proof; the base read wasn't checked either.
- R2.3 (reviewer) the touched Android source tests still sliced by hand: `ui_fn` in the breath-pattern and lead-in tests.
- R2.4 (`/code-review`) Notes 5.9 and 6.1 contradicted S1/S4: updated.
Rejected:
- R2.5 (`/code-review`) "files of unknown length mix with 0 s ones in the Length sort": the List view shows only files with a length (`shown` filters `duration_secs.is_some()`), so `unwrap_or(0)` never meets a None.
- R2.6 (`/code-review`) "the lead-in reader no longer snaps to 10 ms": every writer of every released version stores whole 10 ms through `lead_in_ms`, so only a hand-edited database could differ, and then the stored length plays; the clamp still bounds it.
- R2.7 (`/code-review`, pre-existing) "a status write that keeps failing (full disk) never reaches the user": as at the base both apps only log the result; on a full disk every save fails and says so through its own path, the sync status is not the place. Not new, not on OPEN-ISSUES.

## Review round 3 (fix review of R2.1-R2.3 and `/code-review` high, 2026-12-07)
Both PASS, no behaviour finding. Fixed (comments only): R3.1 the `ListSort` test's comment says it is a reminder, not an enforcement (both); R3.2 `remove_sound_files`'s doc names the kept `.part` (`/code-review`).
Rejected: R3.3 (`/code-review`, pre-existing) "a sound deleted during its download leaves the finished `<uuid>.ogg` until the next start": as at the base, the startup sweep removes it; nothing is lost and nothing is said.

## /simplify after round 3 (four angles over R2/R3, 2026-12-07)
Done: S12 (reuse) the breath-pattern test slices its two handlers with the `handler` helper and calls `ui_fn` directly; S13 (reuse) the lead-in test reads `ui_code()`; S14 (simplification) the `ListSort` reminder is a bare exhaustive match, the round trip over `ALL` does the checking. No efficiency or altitude finding (the `.part` exception is the smallest form of the one id rule).

## Notes
- Build (2026-12-07): every new test failed first for its reason (1.1/1.2 the Db error, 2.1 empty name, 2.2 source, 3.1 110 for 0.1049, 4.1 source, 5.8 the `.part` left (reversed in R2.1), 6.1 zero rows for a kind, 6.2 None, 6.3 source).
- 6.1 (my call): no separate core test; the Android test `each_picked_csv_kind_reads_with_its_own_format` (named in the backup-import spec) now reads through `CsvFormat`, so it proves core's parse and reader; GTK's per-format wrappers went; the import calls `format.read` (S4).
- 5.9 went further than the item: `same_settings` compares a preset bell with a library `IntervalBell`, so `ApplyPlan` keeps the library rows as read (no conversion) and `edit_interval_bell`/`rung_by_a_preset` take the library row; one clone left (the edited bell). The summaries are one `setup_summaries`; since S1 it also carries the interval-bell count, read once with the switch off too (the Interval Bells row needs it).
- 5.7: the three `prep_target_duration` tests became one `prep_plan_from_db` test; the 0-second case is gone with it (the stored length is clamped to at least 5 s).
- 2.2: GTK's `time::now_local` had no other caller and went.
- Pre-build agent (2026-12-07), eight questions, all answered from the files and folded into the tasks: the noise cache keeps the settings read (4.1); the guard needs 1.005 to be proven (3.1); the sync fix changes only the log, no delta (1); the trigger per key (1); only the `T` ISO form is shared (5.2); an unknown CSV kind is a backup (6.1); `now` from core (2.1); the OPEN-ISSUES batch row (7.1).
- Struck with Janek's approval: `ModeSetupVisibility` (#289), two devices compacting at once (#487).
- Not true any more, leaves the list: "a push error replaces the pull error" (`orchestrator.rs` returns the pull error).

## Commit message (proposed)
```
core: the kept smaller items, one export name, the lead-in rounded once

The last part of P15 (#303, #487, #289). Both apps suggest the export
file as meditate-backup-YYYY-MM-DD_HHMMSS.csv from core; Android named
it differently. A typed lead-in length is rounded once (#309), and
Android builds the lead-in noise once per length, not for every bell.
A sync whose status write fails keeps its own outcome. The rest moves
decisions into core and drops copies: the chart unit, the CSV format,
the media bar's anchor, the setup summaries, time helpers, the local
folder sort; the week start lookup moves to the Linux app.
```
