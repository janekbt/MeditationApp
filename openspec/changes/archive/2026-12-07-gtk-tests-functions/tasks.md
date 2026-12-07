# Tasks: gtk-tests-functions (P16 part b1)

Base: 4431752e483f75e99fb97808cef35961bc17026e. Suites on it: GTK 250 (run 2026-12-07); core 1730 + 18 (16a hand-over, same tree).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded; not needed, no Android code)
- [x] 1 Understand (said back, Janek "Go": b split in three, b1 first)
- [x] 2 Propose (approved: Janek "Go" 2026-12-07; pre-build agent: nine questions, answered below)
- [x] 3 Build (GTK 231, was 250: −8 vibration copies, −7 shape greps, −5 synced-ago, +1 status table; core 1733 + 18, was 1730 + 18; clippy `-p meditate -p meditate-core --all-targets` clean; check-specs green)
- [x] 4 Review (round 1; its fixes test-only, so no fix re-review), then `/simplify` (four angles, applied below)
- [x] 5 Specs, docs, list (no spec delta; check-specs green; REFACTORING.md: the done parts of #322, #339, #361, #380 out, P16 row notes b1; no other doc names the changed helpers; OPEN-ISSUES untouched)
- [x] 6 Verify and hand over (see Hand-over)
- [x] 7 Ship (Janek "Go" 2026-12-07)

## How each task is proved
No behaviour changes. A deleted test is deleted only after the test that covers it is named here. A grep replaced by a function test is proved by breaking the function once (named in the task) and seeing the new test fail, then restoring. A lifted function is a move: the GTK suite stays green, and the test count changes only as listed.

## Pre-build questions (agent), answered (my calls)
1. Loading-writes test: `timer/imp.rs` one stays, only the `timer/mod.rs` one-line copy goes. 2. Synced-ago: rows in 3.1. 3. Core gets the midpoint and 0.5/1.5 s cases too. 4. Sync Now wiring grep stays for b2. 5. `settings_error_text` test dropped from b1 (shared text; its real point is a wiring grep, b2). 6. Lead-in: only the list greps go. 7. Slider: only the decision greps go; outputs include cancel. 8. Four uncovered deletes move to b2/b3. 9. Entry via its inner Text.

## Review Focus
- **A delete whose cover is weaker than claimed** (core tests fewer cases, or test another path) → compare the cases side by side; missing ones move into the covering test or the delete is dropped.
- **A lift that changes behaviour**: `status_title`, `space_toggles`, `inhibit_flags`, `Slider`, `Lead` must do exactly what the inline code did, including order (the slider sets the preview volume before it checks `target()`; a `None` target keeps the waiting save).
- **A living spec naming a test**: names and files kept for every named test (`check-specs.sh`).
- **The lints after the shared walker**: each keeps its own cut (i18n blanks comments; `db/mod.rs` keeps code after the test module) → each lint still fails on its seeded bad case.

## 1. Shared source helper (#322, #339, #380)
- [x] 1.1 `main.rs`: `source_test` becomes `test_src` with `source`, `fn_body`, `method`, `rust_sources()` (OnceLock of (path, text) for `src/**/*.rs`).
- [x] 1.2 Every reader, slicer and `src` walker named in the proposal uses it; the copies go. `body_of`/`log` `body` (up to the next `fn`) map to `method` where the result is the same, else stay as one shared third slicer. Done: all map to `method` (one needle in `log` `a_save_keeps_the_loaded_log` became `ends_with`, the slice stops before the closing line break); `bells.rs` keeps a one-line `production_fn` over the shared two until b3. GTK 250 green.
- [x] 1.3 Proof: each lint (`i18n` six, `db/mod.rs` `no_write_result_is_dropped`, the stray-toast check, `no_message_cuts_or_glues_a_name`, `sound.rs` two) fails once on a seeded bad line, then passes. Done: a seeded file with one bad line per lint failed all ten (i18n five incl. the macro one in a second run, db three, sound two), removed, green.

## 2. Deletes (#339, #380, #322)
- [x] 2.1 `window/imp.rs` `sync_status_tests` (5); cover: core `format.rs` `synced_ago_key` tests.
- [x] 2.2 `vibration_editor.rs` eight tests go; core `vibration.rs` gains the missing cases (in existing tests where one fits, new ones else). Done: 0.5 s and 1.5 s into `max_points_floors_to_min_spacing`, the midpoint into `resample_preserves_endpoints`, three new tests (`resample_shortens_a_curve_by_picking_grid_samples`, `resample_fills_out_a_single_sample`, `resample_to_zero_points_is_empty`).
- [x] 2.3 The shape-only greps listed in the proposal, each with its cover (four restored in review round 1, see there):
  - `application.rs` `stats_inputs_and_day_caption_come_from_core`: core `insights.rs` `stats_page_from_db` tests; the trend translation by `i18n.rs` `every_language_translates_every_text`.
  - `application.rs` `session_settings_come_from_core` and `timer/mod.rs` `every_session_takes_its_bells_from_core`: core `session/settings.rs` `from_db_*` tests (what a session rings is core's; the greps pinned that the old shell builders are gone).
  - `db/mod.rs` `the_app_opens_its_database_with_the_bundled_bells`: `sound.rs` `every_bundled_bell_has_a_built_in_resource` (opens through `open_for_app` with `resource_path`) and core `startup.rs` tests.
  - `timer/mod.rs` `custom_time_takes_its_hours_limit_from_core`: core `format.rs` `custom_time_keeps_an_edited_sessions_hours`.
  - `timer/mod.rs` `every_start_dispatches_what_core_returns`: core `session/mod.rs` start tests; GTK `timer/imp.rs` `a_start_with_unreadable_settings_starts_nothing` drives `on_start`.
  - `timer/mod.rs` `the_cues_toggle_writes_nothing_while_it_loads`: the same line in `timer/imp.rs` `showing_a_saved_signal_mode_writes_nothing`.
  - Not deleted (found while building): the log grep in `sound.rs` `an_unexpected_audio_error_says_import_failed`. The requirement it proves keeps the technical text for Diagnostics, and the process-wide log can't be read back in a test without starting it for the whole test binary; it goes to b3 with the rest of sound.rs.
- [x] 2.4 The sync-status text rows at 90 s, 1 h, 1 day ago (task 3.1) replace what 2.1 drops of `format_synced_ago` (the sign of the age, key to text).

## 3. Function tests
- [x] 3.1 `status_title` lift; table test (with synced rows) of it, `not_synced_line`, `failure_reason_text` in `sync_runner.rs` (names kept). Break: swap two `SyncRefusal` texts. Done: the rows in the two named tests plus one new `the_status_says_what_happened`; `status_title`/`not_synced_line` re-exported for tests only. Breaks seen: `ServerFull` with another's text and the age's sign reversed each failed, restored. GTK 231 (250 − 8 − 7 − 5 + 1).
- [x] 3.2 `space_toggles` lift and test (Entry through its inner `gtk::Text`, as the window sees focus). Break: drop the TextView case. Done: the test moved to `window/imp.rs` (not named in a spec), with the window's other tests; the `timer-toggle` grep went (shape). Break seen failing, restored.
- [x] 3.3 `inhibit_flags` lift and test in `a_running_session_blocks_suspend`. Break: IDLE always. Seen failing, restored. GTK 231.
- [x] 3.4 `Slider` machine and its tests in the two named volume tests. Break: press does not delay (400 ms while held); unmap drops instead of saving. Done: `Slider { pressed, pending }` with `changed` (returns the wait) and `let_go`; the shell holds the timer (`cancel`). Both breaks seen failing, restored. The controller and play-step wiring stays read (GTK can't send pointer events in a test); those greps go with b3.
- [x] 3.5 `Lead` list and tests in `the_lead_in_plays_before_a_bluetooth_bell`. Break: a stale wake takes the newer noise. Done: `Lead<M>` with `join` and `leave`, and `take_lead`; tested with plain values in the named test. Break seen failing, restored.

## 4. Done
- [x] 4.1 GTK suite, core suite, clippy `-p meditate -p meditate-core --all-targets`, check-specs.

## Review round 1 (reviewer agent + /code-review high)
- R1.1 (both) The status texts lost their gettext check: the window/imp.rs gettext grep in `application.rs` `test_toast_and_wording_are_translated` is back, and `a_missing_password_shows_in_the_status` checks its title goes through gettext. An English table can't see a missing gettext.
- R1.2 (code-review) The NotSynced body grep (the status lists the files) is back in `refused_uploads_show_by_name_and_retry_sends_them_again` until b2.
- R1.3 (code-review) The lead-in test checks the shell calls `join`, `take_lead` and `leave`.
- R1.4 (code-review) A "Synced 5 hours ago" row reaches the plural hours text.
- R1.5 (code-review) The inline readers and slicers in `timer/imp.rs`, `sound.rs` and `window/imp.rs` tests use `test_src` (`source`, `method`). The other inline reads (`application.rs`, `guided.rs`, `data_io.rs`, `stats/imp.rs`, `volume_row.rs` reads via `production`) are in greps that b2/b3 replace.
- R1.6 (code-review) `window/imp.rs` `day_tests` is now `tests` (the Space test moved in); a blank line in `bells.rs`.
- R1.7 (reviewer) Four deletes had only a core cover, which can't see the GTK wiring: `the_app_opens_its_database_with_the_bundled_bells` (also named in REFACTORING #510), `every_start_dispatches_what_core_returns`, `custom_time_takes_its_hours_limit_from_core`, `stats_inputs_and_day_caption_come_from_core` restored; they go to b2/b3.
- R1.8 (reviewer) `a_running_session_blocks_suspend` again checks `acquire_screen_awake_lock` uses `inhibit_flags(keep_screen_on)` with the cookie guard as its only early return.
- R1.9 (reviewer) `Slider::changed` is `#[must_use]`, so a shell arming the timer with another delay warns.
- R1.10 (reviewer) The Space test again checks the capture phase and that no app accelerator takes Space.
- Considered: `visible_dialog()` now runs on every Space press (code-review, not reported): it is libadwaita's getter, no side effect.
GTK 235 after the round (231 + 4 restored), no warnings.

## /simplify (four angles), applied
- S1 (efficiency) `test_src::source` serves `src/` files from the cached walk; only other files are read from disk.
- S2 (simplification, reuse, altitude) The volume row's unmap calls `flush` again (`pressed = false; flush();`) instead of a copy of its body.
- S3 (altitude) `Slider` keeps the timer in its pending tuple again (`Slider<T, Id = SourceId>`, `changed(target, volume, arm)` returns the replaced timer), so "a timer is armed exactly when a level waits" is the type's again; `cancel` and the separate timer cell went. Tests use the wait as the id. Breaks seen again: no hold delay fails `letting_go_of_the_slider_plays_at_once`; a flush that doesn't save fails `flush_all_saves_what_waits`. Restored.
- S4 (simplification) The four tests restored in round 1 sit where they were, unchanged against the base.
- S5 (simplification, reuse) `timer/mod.rs` and `preferences.rs` cut with `production` instead of hand-written `split`/`find` (seven places).
- S6 (simplification) `db/mod.rs` `production_sources` keeps the walker's `src/…` paths; `i18n.rs` destructures the walker's pairs.
- S7 (simplification) `inhibit_flags` is `pub(super)`; `the_status_says_what_happened` (not named in a spec) moved to `window/imp.rs` `tests`.
- Skipped: `fn_body` back to a name (simplification). Plainly wrong: `bells.rs` and `labels.rs` name generic functions (`push_bells_page<`, `library_read<`), which `fn {name}(` can't find.

## Hand-over
- Suites: GTK 235 green (base 250: −8 vibration copies in core now, −3 shape greps, −5 synced-ago, +1 status table); core 1733 + 18 green (base 1730 + 18); clippy `-p meditate -p meditate-core --all-targets` no warnings; check-specs green. Android untouched (no file of it changed).
- Non-test lines: +26 against the base, all in the testable lifts the items asked for (`Slider` +14, `status_title`/`space_toggles` +6, `inhibit_flags` +3, `Lead` helpers +1, the test-only re-export +2). Test lines: about −170 (587 added, 730 removed in all).
- No hardware check: nothing a user sees changed.
- Proposed commit message:

```
gtk: tests call functions, not source text (P16 part b1)

One test_src module replaces eight file readers, eight body slicers
and four directory walkers. The sync-status texts, the Space key, the
suspend flags, the volume slider's hold/release decision (#361) and
the Bluetooth lead-in's waiting list are small functions now, tested
directly; five synced-ago tests and eight vibration-editor copies of
core tests go (the missing cases moved to core), as do three greps
that only pinned code shape. Nothing a user sees changes.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
Claude-Session: https://claude.ai/code/session_012WGZUPYHL7TurMz6YSFVJs
```
