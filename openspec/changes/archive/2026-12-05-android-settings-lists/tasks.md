# Tasks: android-settings-lists

Base: f01eb763; suites on it: meditate-core 1689, meditate-android 351, green (2026-12-05); GTK 204 green at 9b1bb77c, only a layout XML changed since.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back, Janek "go" 2026-12-05; split 2a/2b; #411 text "Database unavailable")
- [x] 2 Propose (approved: Janek "go" 2026-12-05; pre-build questions folded into Notes)
- [x] 3 Build (core 1690, android 356; clippy CI form and the Android target clean; emulator checked, see Notes)
- [x] 4 Review (four rounds: reviewer + `/code-review high` each; round 4 minor only, fixed, no more rounds; `/simplify` applied) (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: #399, #401, #405, #421, #468 out, the done Android rests of #58 and #85 out, P13 row, #299 takes the literal keys, two hardware checks; OPEN-ISSUES: #411, #425, #426, #427, #547, the name-dialog paragraph and the already fixed #340 out, #382 keeps its recovery half, FF row)
- [x] 6 Verify and hand over (core 1690, android 358, GTK 205; clippy CI form, GTK form and Android target clean; emulator checked twice; non-test lines -669 vs base)
- [ ] 7 Ship (deltas merged into setup, bells, labels, guided, stats; archived; waiting for Janek's go on the commit message)

## Review Focus
- Switch echo: a row whose switch the user taps while its write fails (the reload puts it back: must not write again); a switch inside `ExpanderRow`/`ExpanderGroup`; the interval bell row (model data, two-way); a switch set from code while the user's tap is animating; a reload during a page slide -> setup scenario "The app sets a switch", emulator check.
- #468: a bell turned on while Stopwatch makes it insensitive (stays as stored); a bell added or deleted (rows shift in place: a switch flips to the next bell's state without a write) -> bells scenario, emulator.
- #426: the conflict dialog opened again by a later sync in the same session (should ask again then) -> labels scenario says "at the next check".
- #427: goal changed twice quickly with the first write failing -> `setting_saved` reloads the stored value each time.
- #411: the tap during a quiet walk at startup (no notice over a recovered session's Undo: use the "when free" notice like `local_save`) -> guided scenario.
- #547: the names readable again, then broken again (logs again) -> bells scenario.
- `find_label_by_id_from_db`: a deleted label, id 0 (no label) -> core test.
- Another language: no new strings; all messages exist in nine languages.

## 1. Switch echo and Interval Bells (#421, #468)
- [x] 1.1 `SwitchRow` emits `toggled` only for a user tap: the inner Switch is two-way bound to a private shown value; a change the Switch reports that differs from `checked` is the user's (set `checked`, emit, then copy `checked` back into the shown value, so a reload inside the handler springs back too); `changed checked` copies the app's value into the shown one. The ten writers' `RELOADING` guard, the end bell's echo guard and the next-turn reset go; `reload_setup` keeps setting rows. Files: `ui/main.slint`, `src/ui.rs`. Proof: `a_switch_reports_only_the_users_tap` (new, source: SwitchRow's handler compares, no `RELOADING` in ui.rs), `a_failed_setting_says_so_and_springs_back` and `stopwatch_drives_the_end_bell_row_and_the_bell_count` updated. Expected: FAIL then PASS.
- [x] 1.2 Interval Bells through `put_rows`; the row binds `checked <=> item.enabled`. Files: `src/ui.rs`, `ui/main.slint`. Proof: `interval_bells_have_an_on_off_switch` (asserts `put_rows` in `populate_interval_bells`). Expected: FAIL then PASS. Emulator: toggle a bell, toggle Stopwatch: states stay.

## 2. Settings (#399)
- [x] 2.1 `read_signal_mode_for_mode`, `read_stopwatch_for_mode`, `read_global_setting` go; callers use core's readers; the cue flag through `read_bool`; the accent read keeps one helper. Files: `src/ui.rs`. Proof: existing suite; `only_a_pick_writes_the_accent` updated to the new reader.

## 3. Labels and presets (#401)
- [x] 3.1 Core `find_label_by_id_from_db(db, id) -> Result<Option<Label>>`. Files: `meditate-core/src/db/labels.rs`. Proof: `a_label_is_found_by_its_id` (found, deleted -> None, unknown id -> None). Expected: FAIL (stub) then PASS.
- [x] 3.2 `lookup_label_uuid`, `lookup_label_name`, `first_label` callers through it (`find_label`; first_label keeps its list read: it wants the first). Files: `src/ui.rs`. Proof: existing suite.
- [x] 3.3 One `preset_rows(db, ui, mode, starred)` for Setup, chooser and widget. Files: `src/ui.rs`. Proof: `the_active_preset_is_highlighted` updated; suite.

## 4. Smaller ones (#405, #421)
- [x] 4.1 Dead lines, empty scopes, stale and misplaced comments, pass-throughs, `format_bool`, `Slot`/`LogRows`, the copied helpers, `show_interval_editor`, `accent_ring`, one keychain read, Preferences with one lock, Log thread-locals read in place, `open_edit_session`, the edit save's log message. Files: `src/ui.rs`. Proof: suite and clippy; source tests that pinned the old text moved, not dropped.

## 5. Silent failures
- [x] 5.1 #411: `select_local_file` reads through a read path; failure: "Database unavailable" (when free), no `write_failed`. Proof: `a_local_file_read_that_fails_says_so`. Expected: FAIL then PASS.
- [x] 5.2 #426: Keep both: no database or a failed dismiss shows "Save failed", no `check_label_conflicts` after a failure. Proof: `a_failed_keep_both_says_so`. Expected: FAIL then PASS.
- [x] 5.3 #427: the goal write through `setting_saved`. Proof: `a_failed_goal_save_says_so`. Expected: FAIL then PASS.
- [x] 5.4 #547: `names_read` logs only when its notice starts. Proof: `an_unreadable_sound_library_says_so_once` extended. Expected: FAIL then PASS.
- [x] 5.5 Name dialog import: the three missing pieces say "Import failed, see Diagnostics" and put the source back. Proof: `the_name_dialog_import_says_why_it_cannot_start`. Expected: FAIL then PASS.

## Notes
- #425: no code (failure page: reason, Diagnostics, Quit); leaves OPEN-ISSUES.
- Pre-build questions (fresh agent, 2026-12-05), my calls: SwitchRow copies `checked` back after emitting (the interval bell reloads inside its handler, so `changed checked` alone would miss a sprung-back value); `checked <=> item.enabled` on the model row is the first such binding in the app, so the emulator run is its proof; the end bell's Stopwatch guard goes with the echo.
- The Android UI glue can't run on the host, so its proofs are source tests in `app.rs` (house rule for `ui.rs`), with emulator checks for the switches.
- Built (2026-12-05): every new test failed first for its reason (the switch, interval, five silent-failure and core label tests); the refactors moved the source tests that pinned old text (Preferences tests now share `prefs_load`, the Log tests the new calls).
- `current_mode` (#405 "check whether the cell can go"): it stays. `ui.setup-mode` is two-way bound to the mode toggle, so inside `mode_changed` it already holds the new mode; the cell is the one place that still knows the mode left (`cancel_opening` when it changed). Outside that handler both agree.
- #426 by `write_ok` (no reload needed: nothing on screen springs back); #427 by `setting_saved`, whose reload now fills Preferences through `load_prefs` (shared with opening Preferences, which also opens without a database now).
- Preferences opens without a database (empty account fields) instead of doing nothing; the database failure page still covers it, so no change a user sees.
- Edit Session (`open_edit_session`): a session whose label can't be read keeps the label on with no name, as before, so Save keeps it.
- A script of mine dropped the trailing commas before a closing parenthesis across `ui.rs` mid-build; all restored from the base's lines (174 of the base's 187 remain; the others sat in code this change rewrote).
- Emulator (API 35, headless, Russian, 2026-12-05): with Stopwatch on, the End Bell row shows off and greyed while `timer_end_bell_active` stays `true`; Stopwatch off brings it back on; tapping End Bell writes false, then true. Interval bells: a tap writes `enabled` 0 and 1 and the row keeps its element (same handle: updated in place, not rebuilt). With writes blocked by a trigger: Stopwatch and an interval bell each show "Save failed", spring back, and take the next tap again. Triggers removed afterwards.

## Review round 1 (reviewer + `/code-review high`)
- Reviewer 1 (GTK's Keep Both only logs, the dialog comes back): fixed in both apps, test first (`meditate-gtk/src/labels.rs::a_failed_keep_both_says_so` failed); labels delta widened.
- Reviewer 2 / code-review 5 (#547 logs again after each notice): spec reworded to once per notice (my call: the notice itself comes back per refresh after the last one, and a log line with it is what a reader of the log needs).
- Reviewer 3 (a reload without the database shows the default goal): `load_prefs` sets the goal only when read.
- Reviewer 4 / code-review 3 (a Local Folder row gone since the list was drawn says nothing): "File not found in the local folder", test first.
- Reviewer 5 / code-review 7 (doc comment, blank lines, leftover blocks): fixed. The trailing comma after `EDITOR_DEFAULT_DURATION_S`: rejected, the base has none there (a parenthesised cast, not an argument list).
- Reviewer 7 / code-review 2, 4, 6 (silent failed reads): one `db_read` (logs, "Database unavailable" when the snackbar is free) for the label lookups, the Local Folder tap, the interval bell list and editor, and the pattern editor; a failed list keeps its rows; the edit label is cleared only for a label that is gone. Test first (`a_failed_read_says_so_and_changes_nothing` failed).
- code-review 1 (no database: a failed save left Stopwatch, Cues and the cue flag showing the unsaved value): the defaults again, as before this change. Test first (`a_failed_setup_read_shows_the_defaults` failed).
- code-review 8 (Preferences takes five locks, not one): proposal reworded; the reads stay in their helpers (each is one short lock).

## Review round 2 (fix reviewer + `/code-review high`)
- Both (important): "Database unavailable" notices stacked, one per failed read. `db_read` goes through `say_unreadable` with its own guard (`DB_SAYING`), one notice at a time, logged with it.
- code-review (important): the name dialog's import failure said "see Diagnostics" with nothing there: it logs which piece was missing (picked file, app handle, app folder) or that the converter didn't start.
- Both (minor): the goal read in `load_prefs` and the sync account read in Preferences go through `db_read` (logged, said); stats delta: when the goal can't be read either, "Database unavailable" says so and the shown goal stays.
- Both (minor): a failed interval bell toggle puts that row back at once (the re-read may fail too).
- code-review (minor): the Local Folder page stays open when a tap selected nothing (`select_local_file` returns whether it selected).
- code-review (minor, rejected): show the read notice at once on a tap. Every read waits for a free snackbar so it never takes away an Undo offer (house rule since #365); the wait is the snackbar's own few seconds.
- code-review (pre-existing, rejected): a bell or pattern deleted by a sync, tapped before its list refreshes, opens nothing. No text fits ("File not found in the local folder" names the folder), and the list refreshes with the same pull; the window is a moment.

## Review round 3 (fix reviewer + `/code-review high`)
- Reviewer (minor): nothing pinned that `db_read`'s guard is freed when due: asserted.
- code-review (important, rejected after round 4): a notice due while the screen is rebuilt would leave its guard set. The guards are thread-locals, and android-activity runs every `android_main` on a new thread (`std::thread::spawn`, native_activity/glue.rs:908 in 0.6.1), so a rebuilt screen starts with them free; the old thread's timer dies with its loop. The reset loop added for it was taken out again in round 4 (it could clear a guard whose notice was still queued).
- code-review (minor): the log says "no database" instead of `None`.
- code-review (minor): an accessibility action reaches a disabled Switch: `SwitchRow` passes a change on only while the row takes taps, and puts the switch back otherwise.
- code-review (pre-existing, fixed): switching Edit Session's label on and the conflict check read through `db_read`; Rename of a label a sync just deleted opens nothing.
- code-review (minor, rejected): after a failed save without a database, the goal read adds "Database unavailable": without a database the failure page covers the app, and the notice is true.
- code-review (minor, rejected): the widget reads label names once per mode: three short reads per widget refresh, against a fourth near-copy of the preset row builder.
- code-review (minor, rejected): only the first failed read's tag is logged while its notice waits: one line per notice is #547's rule for the same reason (no flood).

## Review round 4 (fix reviewer + `/code-review high`)
- Reviewer (minor): the guard reset added in round 3 fixes a case that can't happen (see round 3) and could queue a second notice: removed with its assertion.
- code-review (pre-existing, fixed): Edit Session opened on a session whose label a sync just deleted kept that label on, and every Save failed: a gone label opens off; an unread one stays on with no name.
- code-review (pre-existing, fixed): a failed preset or label-name read emptied Setup's presets, the chooser and the widget without a word: `preset_items` reads through `db_read` and the lists keep their rows (the widget shows none for that mode).
- code-review (minor, fixed): "File not found in the local folder" waits for a free snackbar like the read failure, so it never ends an Undo offer.
- code-review (minor, fixed): the last two empty scope blocks (delete label tap and confirm).
- code-review (minor): the guard reset: already removed (see round 3).
- code-review (minor, rejected): the label conflict check, read on each sync edge, can say "Database unavailable" more than once while that read keeps failing: one notice at a time (`DB_SAYING`), and a read that keeps failing is a real failure the user should hear about.

## /simplify (four agents)
- Done: one notice queue that drops a text already waiting (`QUEUED_NOTICES` in `show_notice_when_free`), so `NAMES_SAYING`, `STATS_SAYING`, `DB_SAYING` and their release protocol are gone; `preset_items` reads presets, label names and the active ones in one `db_read` (a `PresetList` says which rows; the widget no longer computes the active ones); `populate_interval_bells` reads in one `db_read`; GTK's Keep Both through `write_ok`; the label delete through `delete_ok` (`delete_label_in_db` gone); the impact text through `db_read` (no dialog that would say "not used" on a failed read); `find_preset_by_uuid` through `db_read`; `resolved_label_for_mode` folded into `refresh_setup_label_name`; `load_setup_for_mode` reads the five per-mode flags under one lock (`read_auto_finish_for_mode`, `read_label_active_for_mode` gone); the three per-mode writers are `write_setting(key, value)` (was `write_global_setting`, logs the key); `reload_setup` no longer refreshes the cues twice; the Log rows are plain thread-local vectors (`LogRows`, `log_rows` gone, `loaded_session`); stale and long comments in the touched handlers; the Preferences save block; the duplicated test reads.
- Skipped: a SwitchRow that commits only after the write reports success (`toggled -> bool`): sixteen callbacks and their handlers would return a value to remove one six-line reset, so the code grows. Merging the four failure reporters into one: writes show at once (the user just acted), reads wait for a free snackbar; the timing differs on purpose. A core `resolve_label_conflict`: each app already calls one core write per answer; the rest is dialog flow. Core setters for the per-mode flags: they would change GTK as well, outside this change (#299 holds the keys). Reading Void-Controls once in `reload_setup`: one lock after a failed save, and the start, the toggle and the reload keep one path (`void_controls_follow`). The pattern preview's `if dur_ms > 0`: #416 in part 2b.
- Emulator again after `/simplify` (2026-12-05): the greyed End Bell takes no write from a tap (stored stays true); Stopwatch and an interval bell write on tap and keep their element; with a trigger blocking interval bell writes, two taps each say "Save failed" and spring back.

## Hand-over
- Refactor package: commits after the simulated tests and the maintainer's go; hardware checks in REFACTORING.md.
- Proposed commit message:

  android, core, gtk: settings, lists and silent failures (P13 part 2a)

  Android's settings go through core's readers, one label lookup by id
  (core, both apps), one preset row builder, and a settings switch that
  reports only the user's tap, so ten writers lose their reload guard
  and the Interval Bells list updates in place. Failures that only
  logged now say so: a Local Folder file read, Keep Both (both apps),
  the daily goal, the name dialog's import, and reads of labels, bells,
  patterns, presets and the sync account. A damaged database logs a
  failed name read once per notice.

  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
  Claude-Session: https://claude.ai/code/session_012WGZUPYHL7TurMz6YSFVJs
