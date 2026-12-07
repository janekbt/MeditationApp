# Tasks: core-settings-readers (P15 part 3a)

Base: 5f11fe1d4754df24da008f9f5be1c78b60f71f42. Suites on it: core 1737 + 18 integration green (run 2026-12-07); android lib 371, GTK 243 green at this commit (final runs of part 2c, same commit).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Android `Tr` strings in `main.slint`)
- [x] 1 Understand (said back, Janek "go"; four answers, see proposal Decisions)
- [x] 2 Propose (approved: Janek "go" 2026-12-07; pre-build agent: ten questions, see Notes)
- [x] 3 Build (core 1736 + 18, GTK 246, android lib 372; clippy core+GTK all-targets, CI -D warnings, Android aarch64 clean)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review. Rounds 1 to 4 ran on the first design; redesigned after round 4 (Janek, `lessons.md`); redesign rounds 1 to 6 (the sixth on Janek's word, minor only, fixed without another round); `/simplify` done
- [x] 5 Specs, docs, list (REFACTORING #299/#502/#522 out and the P15 row; OPEN-ISSUES #308 and the goal cap out, #365 narrowed, #559 and #560 added; ARCHITECTURE session start and Setup load; deltas for setup, timer, stats, preferences; check-specs runs green after the archive merge, the living setup spec still names the replaced test until then)
- [x] 6 Verify and hand over (core 1739 + 18 integration, GTK 248, android lib 372; clippy core+GTK all-targets clean, CI clippy -D warnings clean, Android aarch64 clippy clean; non-test lines +41 against the base: new failure handling in both apps and core's `SetupValues`, `start_from_db`, `restore_last`, `length_secs_from_db`, while `settings_keys` shrank by 62. Refactor package: no hardware-only check; nothing for the hardware list)
- [ ] 7 Ship

## Review Focus
- **No database vs. a failed read:** both go the same way in both apps (message, keep) → the GTK and Android page tests use "no database" (a GTK test can't break core's SQL); core tests use a renamed `settings` table for the read error.
- **The spring-back after a failed save calls the load again:** if that load also fails, the page keeps the value from before the failed change and says "Settings can't be read" → covered by the page scenarios; no new test.
- **Load and active marks failing together:** one message → GTK's `show_in_view` replaces a toast of the same text (the existing `an_unreadable_sound_library_says_so_once` relies on it); Android's `say_unreadable` → part of the Android page test.
- **The first load at app start fails:** nothing shown before, so the page keeps its built-in widget values and says so → same path, no extra test.
- **A preset tap's Undo when the setup can't be read:** `current_setup` errors and the tap goes the existing "Save failed" path → existing `a_failed_preset_apply_is_not_written_twice` tests.
- **Callers that keep a default** (lead-in, alarm, Preferences, Local Folder, keep-awake at start, last mode, accent, label of a saved session): behaviour unchanged, the default written at the call site → existing tests stay green.
- **A goal of 0 or negative from a peer:** reads as the default 20 as today → existing goal tests; over 1440 → 4.1.
- **Another language:** two new strings, nine languages each app → the GTK `i18n::` tests, `msgfmt --check`, Android's translation tests.
- **Old database, other device:** no schema, event or key changes → nothing to migrate.

## 1. One reader per setting in core (#502, #299)
- [x] 1.1 `settings_keys.rs`: `read_bool`, `read_u32`, `read_signal_mode`, `read_str`, `breathing_from_db` return `db::Result` (the `try_*` bodies take the plain names; the `try_*` names go). Every `*_from_db` reader built on them returns `Result`: in `settings_keys.rs`; `bells.rs` (`signal_mode_override`, `starting_bell_cue`, `end_bell_cue`, `display_mode`, `session_bells`, `box_breath_cues`, `end_bell_row_state`); `labels.rs` (`label_active` through `read_bool`, `label_uuid`, `resolve_label_for_mode`, `session_label`, `set_active_for_mode`); `format.rs` (`prep_plan_from_db` through a new `prep_secs_from_db`); `local_folder.rs` (`list_view_on`, `list_sort`); `guided.rs` (`remembered_guided_from_db`, `GuidedChoice::restore`); `preset_config.rs` (`session_summary`, `bells_summary`); `bells.rs` `slot_bell_or_default` goes (callers use `slot_bell`), `interval_bells_on`, `interval_bells_count`, `RingLimits::from_db` return `Result`. Callers that want a default write `.unwrap_or(..)` with today's default. Proof: core suite green (a signature move; the read-error tests are 2.x and 3.x).
- [x] 1.2 Android's literal keys (`preparation_time_active`, `preparation_time_secs`, `android_accent`) and GTK's `preparation_time_secs` become `settings_keys` constants; both apps read the prep length through `prep_secs_from_db`. Proof: existing GTK and Android prep and accent tests green.
- [x] 1.3 Per-mode keys: one helper picks from a `[timer, guided, boxbreath]` triple; the seven `*_keys_are_distinct_*` tests become `settings_keys.rs::every_setting_key_is_its_own` (all per-mode keys of all three modes plus the fixed keys, pairwise distinct). Probe: give two families the same key, must FAIL.
- [x] 1.4 `set_sync_state` writes only a changed value; `set_last_mode` and `remember_guided` drop their own check. Test `db/sync_state.rs::an_unchanged_sync_state_is_not_written` (a second connection holds the write lock: setting the value already stored returns Ok at once). Expected: FAIL then PASS. Existing `the_last_mode_comes_back_after_a_restart` and the remember tests stay green.

## 2. Start (#308)
- [x] 2.1 `session/settings.rs::unreadable_settings_are_an_error_not_a_session_without_bells`: `SessionSettings::from_db` returns `Result`; with `settings` renamed it is Err. Expected: compile stub, FAIL (Ok with no bells), PASS.
- [x] 2.2 GTK `on_start`: Err or no database → no session, Setup stays, `show_in_view("Settings can't be read, the session didn't start")`. Test `timer/imp.rs::a_start_with_unreadable_settings_starts_nothing` (window + timer view, database taken away, start: no `core_session`). The settings are read first, before the guided playback and the suspend inhibit (which a test app can't take, see `save_then_close_at_once`). Expected: FAIL then PASS.
- [x] 2.3 Android `begin_session`: same, through `show_notice` with a new `Tr` string; a guided track Kotlin already opened is stopped as in the no-file branch. Test `app.rs::a_start_with_unreadable_settings_starts_nothing` (source test, Android glue can't run on the host: `begin_session` returns before `start_session` on Err and on no database, and shows the new string). Expected: FAIL then PASS.

## 3. Page load and active marks (#308, #522)
- [x] 3.1 `preset_config.rs::the_current_setup_is_read_from_the_database`: new `current_setup(db, mode) -> Result<PresetConfig>` (timing from the database, stopwatch included, then `snapshot`); stored Timer length 1500 gives 1500; renamed `settings` gives Err. Expected: compile stub, FAIL, PASS. GTK `snapshot_current_setup` and Android `snapshot_setup_json` call it (Android's `timer_session_secs` argument goes).
- [x] 3.2 `preset_config.rs::an_unreadable_setup_is_an_error_for_the_active_check`: `active_presets` returns `Result` through `current_setup`; renamed `settings` → Err. Expected: FAIL (empty set) then PASS.
- [x] 3.3 GTK `load_setup`: all reads in one `Result`; Err or no database → `show_in_view("Settings can't be read")`, no cell, widget, summary or bell row touched, the setup-dirty mark stays set; on a mode switch the mode springs back. The streak keeps its own `.unwrap_or(0)`. `rebuild_starred_presets_list` reads the list and the marks before it empties the rows: Err → keep the rows and marks, same message. Tests `timer/imp.rs::an_unreadable_setup_keeps_the_page_and_says_so` (load with 1500 s and Stopwatch off, take the database away, load again: `countdown_target_secs` 1500, the row off) and `timer/imp.rs::an_unreadable_setup_keeps_the_active_mark` (a preset matching the setup is marked; database away; rebuild: still marked). Expected: FAIL then PASS each.
- [x] 3.4 Android `load_setup_for_mode`, `refresh_bell_rows`, `refresh_boxbreath_cues`, `refresh_preset_list`: Err or no database → `say_unreadable` with the new string and a `setup_still_unreadable` due check (reloads the page once a read works), return before any `ui.set_*`; on a mode switch the mode springs back. A failed preset list read keeps `db_read`'s "Database unavailable". Test `app.rs::an_unreadable_setup_keeps_the_page_and_says_so` (source test: each of the four returns before its first `ui.set_` on a failed read, through `say_unreadable` with the new `Tr` string; the mode switch handler restores the old mode on a failed load). Expected: FAIL then PASS.
- [x] 3.5 Strings "Settings can't be read" and "Settings can't be read, the session didn't start": nine languages in GTK `po/` (through `build-aux/update-translations.sh`) and Android `lang/`; `Tr` entries in `main.slint`. Proof: GTK `i18n::` tests, `msgfmt --check` on every touched file, Android's translation tests.

## 4. Daily goal (with #299)
- [x] 4.1 `goal.rs::a_goal_over_a_day_reads_and_saves_as_a_full_day`: stored "5000" reads 1440; `write_daily_goal_mins(2000)` stores "1440", `write_daily_goal_mins(0)` stores "1". Expected: FAIL then PASS.

## Notes
- Pre-build agent (2026-12-07), ten questions, all answered in proposal Decisions as my call: mode switch springs back; retry stays due (GTK dirty mark, Android `setup_still_unreadable`); a double failure at spring-back leaves the widget as set; Start reads first (GTK before playback, Android stops the opened track); streak stays `.unwrap_or(0)`; `slot_bell_or_default`, `interval_bells_on/count`, `RingLimits::from_db` join 1.1; preset list read before emptying (GTK); `current_setup` for Guided as `active_presets` today; goal write clamps to 1..=1440. Android `reload_setup`'s scratch cell is harmless (a failed length write never sets the cell) and stays.
- Build order (honest record): core went test first (4.1, 1.4, 2.1, 3.1, 3.2 failed for the right reason, then passed; 1.3's new test passed at once as a refactor guard, probe: two families with one key, FAILED). The GTK and Android shell code was written before its tests. Kept, not deleted: each new shell test was then proven by a probe that breaks the behaviour (GTK: a default written in the failed load, Start falling back to defaults, the rows drained before the read: all three tests FAILED; Android: a `ui.set_` before the read, the track not stopped: both FAILED), then restored.
- The GTK page tests use "no database" (a GTK test can't break core's SQL, no rusqlite there); the same `let Some(Ok(..)) else` branch takes a failed read.
- Existing spec scenario "A failed save without the database" (setup, Android) said the switch shows the default again; with the approved "keep, say so" it now says "Save failed" and "Settings can't be read", no default (MODIFIED in the setup delta); its test `a_failed_setup_read_shows_the_defaults` is replaced by `an_unreadable_setup_keeps_the_page_and_says_so`.
- Android chooser preview volume with an unreadable slot: the middle level, after "Settings can't be read" (a preview, nothing stored; my call).
- Session save's label (`session_label`) and the crash backup's label keep today's `None` on a failed read (not in #308's list).
- Round 1 (reviewer + `/code-review`), all held, fixed:
  - F1 GTK Manage Bells emptied on an unreadable `RingLimits` (drained first): read before the drain, keep the rows, say "Settings can't be read".
  - F2 Android bell chooser opened on its old fill when the slot can't be read: `refill_bell_chooser` gives bool, `open_bell_chooser` opens only on true.
  - F3 A mode switch that springs back had already dismissed (GTK) or committed (Android) the open Undo: dismiss/finish only after a successful load.
  - F4 Marks had no retry: GTK marks Setup dirty on a failed preset-list read; Android `reload_setup` refreshes the preset list too.
  - F5 Another mode's preset rows stayed after a switch whose preset read failed: kept only for their own mode (GTK `presets_mode`, Android `PRESETS_MODE`), else emptied.
  - F6 Android due check `setup_still_unreadable` could loop (reload fails on a read it doesn't check, queues again): dropped, `setup_read` uses `|_| true`.
  - F7 A failed first load left built-in values for Start: GTK `on_start` and Android `session_shape` load first when nothing was shown (`shown_mode` / `SETUP_SHOWN`); GTK's failed first switch applies the new mode's rows.
  - F8 `labels::set_active_for_mode` (pre-existing, made reachable by the fallible read): the read first, both writes in one `tx`.
  - F9 Android `timer_session_secs` cell was dead state (one startup read of a default): removed with its threading and the startup push; the load sets the row.
  - F10 GTK test strength: `setup_host` stores Stopwatch on, so a default off is caught.
  - F11 GTK volume save's re-read failing played nothing silently: `setup_slot_bell` says "Settings can't be read" itself (as Android's), `choose_bell` drops its own.
  - Streak note in proposal aligned with the code (keeps what it shows).
  - Not covered by a new test: F5 and F4 on GTK (a test can't fail the preset read while the load reads; "no database" fails both), F3 GTK (dismissed toasts in a test window). Android ones are pinned in the source tests.
- Round 2 (fix reviewer + `/code-review`):
  - G1 Start after a failed first load said only "Settings can't be read" (Android also "Playback failed"): the first-load check moved from `session_shape` to the Start tap (Android) with "the session didn't start"; GTK `on_start` says it too. Pinned in both start tests.
  - G2 `set_active_for_mode` read before the lock: the read now runs inside the `tx`.
  - G3 A widget start after `select_mode` sprang back started the old mode: `select_mode` gives whether the mode shows; both widget starts check it.
  - G4 An emptied preset list after a switch kept the old mode's empty-list hint (GTK): cleared. Android hides an empty list.
  - G5 GTK F1/F11 unpinned: `an_unreadable_bell_list_keeps_its_rows`, and the start test checks `setup_slot_bell` says so.
  - G6 Stale comments about the removed cell and `setup_still_unreadable`: reworded.
  - G7 (pre-existing) GTK Manage Bells emptied on a failed bell-list read: the list is read with the limits before the drain (the GTK half of OPEN-ISSUES #365's interval-bell list).
  - G8 Refreshes outside the load that failed silently: GTK `refresh_end_bell_dependent_ui`, `refresh_setup_summaries`, `refresh_interval_bells_count`, the label row; Android `refresh_setup_summaries`, `refresh_setup_label_name`, `load_lead_in`: now say "Settings can't be read" (one toast/notice, deduplicated).
  - G9 Android a sprung-back switch cancelled an opening Guided Start: `cancel_opening` only after the load.
  - Rejected: "a successful switch's dismiss wipes the load's toasts" (`/code-review`): `show_in_view` posts through `idle_add_local_once`, after the synchronous dismiss, so the toasts show.
  - Rejected: "Start dismisses/finishes the Undo before its settings read": committing pending actions (a deferred delete) must come before the read that freezes the session's settings.
  - Rejected: "Android never retries after a failed load on its own": it loads again at the next mode switch, sync, preset, spring-back and the first Start (G1); GTK's next show is the same kind of trigger. A reload on resume would need the window outside the UI loop.
- Round 3 (fix reviewer: PASS, two minor; `/code-review`: four important, five minor). Three of the important ones were one class: Start took its length, Stopwatch and pattern from the page, so any stale page (a failed first load, a failed reload after a pull, a widget apply whose switch sprang back) started the wrong session. Root fix instead of guards:
  - H1 Start builds its shape from what is stored: core `SessionShape::from_db(db, mode, guided_secs)` (test `a_start_takes_its_shape_from_what_is_stored`, probe: Timer length fixed at 600, FAILED). GTK `on_start` reads shape and settings in one read; Android `session_shape` reads it (`Err` said, `Ok(None)` nothing to start). The first-load guards (`shown_mode` check in `on_start`, Android `SETUP_SHOWN`) and Android's `shown_breath_pattern` are gone; the double message at such a Start goes with them. Setup delta: the requirement "The current setup is what is stored" now covers Start, with a scenario.
  - H2 A partial refresh failure after a successful load left no retry (GTK): every Setup read failure goes through `settings_unreadable()` (toast + setup-dirty mark).
  - H3 Android widget preset apply loaded the preset's mode under the old chip: `apply_preset_json` loads the shown mode; the switch that follows loads the preset's.
  - H4 GTK's failed first switch kept the new mode half set up: it springs back to Timer, as Android.
  - H5 GTK Preferences' lead-in read failed silently: says "Settings can't be read".
  - H6 Android `read_saying`'s `due` parameter, always `|_| true`: dropped.
  - H7 (pre-existing) a failed Guided restore at startup was silent: logged in both apps (the startup has no page to say it on; nothing is chosen, as on a first start).
  - Rejected: a test for G2's lock order (fix reviewer): no host test can tell the read before or after `BEGIN IMMEDIATE` apart without a race; a source test would only restate the code.
- Round 4 (fix reviewer: one critical, one important, one minor; `/code-review`: four important, five minor) found more combinations of the same pieces. Janek: question the architecture. Lessons in `lessons.md`. Redesign (Janek: keep core, rebuild the apps' failure handling on the rule in proposal Decisions):
  - Removed: GTK `shown_mode`, `presets_mode`, the mode spring-back and `load_setup`'s bool; Android `PRESETS_MODE`, the spring-back, `select_mode`'s bool and the widget checks, `load_setup_for_mode`'s bool, `apply_preset_json` loading the shown mode. `on_mode_switched`/`mode_changed` are back in their old order (dismiss/finish, remember, load).
  - GTK `load_setup`: the layout and the follow-up refreshes run whatever the read gives; only the stored values wait for a good read.
  - Kept from the rounds, consistent with the rule: Start's shape from the store (H1), the snapshot (`current_setup`), every Setup read failure saying it (`settings_unreadable()` with the dirty mark, Android `setup_read`), GTK Manage Bells and the Guided starred list keep their rows (read before the drain), the chooser not opening on an unreadable bell, `set_active_for_mode` in one tx, the dropped `due` parameter.
  - New for round 4's critical finding: a failed restore (mode or Guided file) leaves `choice_restored` (GTK) / `CHOICE_RESTORED` (Android) off, so no remember write overwrites the stored choice this run; said in both apps. GTK test asserts it (probe: set the flag anyway, FAILED).
  - New: Android retries a failed Setup read when the Timer tab shows (`SETUP_DIRTY`), as GTK at its next show.
  - GTK Preferences lead-in unreadable: the rows go insensitive (a test would store the stand-in length) and the toast shows on the dialog after it opens.
  - Found while redoing the GTK test: its old spring-back check switched to "boxbreath", a name that doesn't exist ("breathing"), so it passed without switching. Fixed; `is_visible()` (all parents) replaced by the `visible` property for an unshown window.
  - Round 4 findings left: Start commits/dismisses the Undo before its read (rejected as in round 2: pending actions must land before the read that freezes the session); the Start gate reads the page (display only now: a stale gate can at worst refuse or say nothing); keep-awake, alarm, Void-Controls, lead-in at playback and the Local Folder view keep their defaults as in proposal "Left out"; a session saved while its label can't be read saves without a label (pre-existing, outside this change: added to OPEN-ISSUES).
- Redesign round 1 (fresh reviewer: spec PASS, one important, four minor; `/code-review`: one important, nine minor):
  - J1 Preferences stepped a stand-in after a failed read (GTK goal, Android lead-in and goal): an unreadable goal or lead-in can't be changed, said. GTK `unreadable_row` (insensitive + toast on the dialog once shown); Android `prefs-goal-readable` / `prefs-lead-in-readable` (`main.slint`), the length hides. New preferences delta and test `an_unreadable_value_cannot_be_changed` (probe: the goal row left sensitive, FAILED).
  - J2 GTK Setup bell rows blanked their names on a failed slot read (and a second toast): `refresh_bell` returns before the names.
  - J3 A tap on another mode's preset row (left by a failed read) did nothing silently: says "Settings can't be read" in both apps.
  - J4 The GTK startup test asserted only the flag: it now restores on a fresh host without a database (Timer, nothing chosen, said and marked dirty, no remembering) and with it (remembered from then on). `settings_unreadable` takes the app (the running app in a test run is another test's, so the dirty mark landed elsewhere).
  - J5 `every_setting_key_is_its_own` lacked keys: `TIMER_SESSION_SECS_KEY`, `BREATHING_KEYS`, the Local Folder list keys added (named constants now).
  - J6 A remembered file was chosen when only the mode read failed: the mode is read first in both apps.
  - J7 Start with a stale page and nothing stored to start said nothing: the page reloads (GTK `load_setup`, Android `reload_setup`).
  - J8 GTK label chooser opened with no tick on a failed read: says so, doesn't open.
  - J9 GTK Manage Bells built for the first time on a failed read had no Create row: it gets it.
  - J10 Literal keys at writes: GTK prep switch and length, Android accent use the constants.
  - J11 `remember_guided` wrote "" once over a missing key (and waited for a sync's lock): skips it; test `forgetting_nothing_takes_no_lock` (probe: the skip removed, FAILED).
  - Rejected: "the startup choice test passes either way" (`/code-review`): the round-4 probe set the flag on the failed path and the test FAILED; it now also asserts the positive path.
  - Rejected: "a page that never loaded shows built-in values" (`/code-review`, nit): display only by the rule; Start, snapshot and writes read the store, and the failure is said.
- Redesign round 2 (fix reviewer: one finding on tests, one important, two minor; `/code-review`: one important, six minor):
  - K1 GTK Box Breath running page took its pattern, Stopwatch and end from the page while the session came from the store: it takes them from the started session (`Session::shape`, `TimerView::session_shape`); the page-copy accessors are gone.
  - K2 GTK Preparation length steps from the shown value: insensitive while the load failed. Android's prep dialog seeds from the stored value (`setup_read`), no dialog when unreadable.
  - K3 Android Setup label chooser opened with no tick on a failed read: says so, doesn't open (as GTK, J8).
  - K4 Android goal said "Database unavailable" beside the lead-in's "Settings can't be read": both `setup_read`.
  - K5 Android without the Guided files folder set `CHOICE_RESTORED` and the remember write erased the stored file: the restore needs the folder, else nothing is remembered this run.
  - K6 GTK preset tap whose lookup fails (pre-existing): says so.
  - K7 Seed keys added to `every_setting_key_is_its_own`.
  - K8 Tests for J3, J6, J7, J8, J9, the Android goal binding, K1, K2, K3: assertions in `an_unreadable_setup_keeps_the_page_and_says_so` (GTK, widget part: the prep row insensitive), `an_unreadable_bell_list_keeps_its_rows`, Android `a_failed_read_says_so_and_changes_nothing` and `an_unreadable_setup_keeps_the_page_and_says_so`.
  - Kept rejected: Start dismissing/committing the Undo before its read (round 2 of the first design: pending actions land before the read that freezes the session).
  - Session label at save: proposal "Left out" names #559.
- Redesign round 3 (fix reviewer: one important, two minor; `/code-review`: one important, four minor). The important one in both: the Duration dialog started from the page's copy (K2's class). Swept every Setup edit in both apps for a page-copy seed instead of fixing one more: switches write the tapped state, sliders the dragged value, Box Breath steps and the prep dialog read the store, the prep spin is gated; only the Duration dialog was left.
  - L1 The Duration dialog starts from the stored length (Timer or Box Breath) in both apps; unreadable: said, no dialog. Asserted in both apps' page tests.
  - L2 GTK chose the running page by the page's mode: by the session's (`session_shape().mode()`); `is_breathing_mode` is gone.
  - L3 Android said "Settings can't be read" when only the Guided folder was missing: the mode is kept, the file not restored, nothing remembered this run, nothing said.
  - L4 Android label chooser read the label twice (the second hid errors): ticks from its one read.
  - L5 GTK test: a good load after a failed one frees the prep row again.
  - Left out (pre-existing, proposal): a tap on a preset deleted since the list was drawn does nothing in both apps.
- Redesign round 4 (fix reviewer: one important, two minor; `/code-review`: no important, eight minor):
  - M1 GTK Volume sliders step from the level they show (keys, Page Up/Down, wheel): a slider whose level can't be read is insensitive, freed by the next good read (`VolumeRow::set_sensitive`). Asserted in the page test (probe: the gate removed, FAILED).
  - M2 The L5 test ran the good load before the failed one: now failed, then good, then the prep row and the volume rows are free again.
  - M3 The mode-to-length rule was written in both dialogs and core: one core `settings_keys::length_secs_from_db(db, mode)` (test `each_mode_counts_down_its_own_stored_length`), used by both dialogs and `SessionShape::from_db`.
  - M4 Android label chooser read the name again after its tick read: the name stays as shown (the row only shows with the switch on, where both reads agree).
  - M5 GTK Start in Guided without a file read the store and could reload or say "didn't start": returns at once, as Android.
  - M6 Android `SETUP_DIRTY` stayed set after a later good load: `load_setup_for_mode` clears it first.
  - Not done: the label chooser's list read (`list_labels_with_selection`) and `refresh_label_users` still turn a failed read into an empty list or no tick (as before this change, every chooser open; outside the Setup values this change covers). The cross-mode preset tap keeps "Settings can't be read" (both apps: a read failed and left the row; one message for "the setup can't be read").
- Redesign round 5 (fix reviewer: tests missing for M5/M6, two minor; `/code-review`: one important, four minor):
  - N1 Android Setup's preset list read through `db_read` ("Database unavailable", no retry): through `setup_read` ("Settings can't be read", reloaded at the next Timer tab), the active check inside the same read. Asserted.
  - N2 Tests for M5 (GTK: the Guided no-file return comes before the toasts go and before any read) and M6 (Android: `SETUP_DIRTY` cleared before the load's reads).
  - N3 GTK Start in Guided without a file now returns before the preview stop, the level flush and the toast dismiss (pre-existing; as Android).
  - N4 `VolumeRow`: a slider greyed under the finger lets go (`pressed` reset on insensitive); the misplaced doc line moved back to `set_volume`.
  - N5 Android label chooser ticks from `resolve_label_for_mode`, as GTK (independent of a switch the page may show stale).
  - N6 Android label chooser list and tick after a refresh: OPEN-ISSUES #560 and proposal "Left out".
- Redesign round 6 (Janek: a sixth round on round 5's fixes; fix reviewer PASS, one minor; `/code-review`: five minor). Minor only, fixed, no further round:
  - P1 Android chooser tick after a create, rename, delete or sync redraw came from the switch-dependent `session_label`: `setup_label_tick` (`resolve_label_for_mode`), as the open and as GTK. The saved session's label keeps `session_label_id`.
  - P2 `SETUP_DIRTY` was cleared by a load that doesn't re-read Preferences: cleared in `reload_setup` only (it re-reads both). Asserted.
  - P3 Tests: the slider's let-go on greying (`volume_row` source test); the Guided no-file guard before the preview stop and the level flush too.
  - P4 #560 moved to batch FF (Android), which is open again for it; it names the tick source.
- `/simplify` (four angles), all done except one:
  - GTK `setup_read(app, read)` (said + dirty mark) replaces about twelve hand-written read-or-say sites; `setup_slot_bell` is one call; `settings_unreadable` takes the app.
  - Core `preset_config::SetupValues::from_db(db, mode)`: the Setup page's values in one read, used by GTK `load_setup` and Android `load_setup_for_mode` (test `setup_shows_the_stored_values_or_nothing`).
  - Core `SessionSettings::start_from_db(db, mode, guided_secs)`: Start in one read in both apps; Android's `session_shape` became `session_start` (settings straight to `begin_session`, one failure path; the track-opened event's two failure arms are one).
  - Core `GuidedChoice::restore_last(db, dir)`: the mode first, then the file, and whether the choice was read whole; both apps' startup use it (test `a_choice_read_back_whole_may_be_remembered`).
  - `SessionShape::from_db` reads Box Breath's settings only in Box Breath, once.
  - `settings_keys::read_str` (now a plain `get_setting`) and its two tests removed; `preset_config::snapshot` calls the readers directly and reads the prep length through `prep_secs_from_db` (the clamped value the session plays).
  - Android: `hours_minutes`, `say_settings_unreadable`, `refresh_label_state` with one read, `refresh_bell_rows` and `refresh_boxbreath_cues` read the names in their one read (no second lock), the restore result derived once.
  - GTK `breathing_pattern` private again.
  - Skipped: dropping the interval count from Android `refresh_bell_rows` (efficiency 3): it runs alone after every bell edit, where the summary must follow; plainly wrong there.
  - Skipped (said by the simplifier itself as not recommended): merging `set_sync_state`'s skip with `remember_guided`'s empty case.

## Hand-over
Refactor package (P15 part 3a): commits after the simulated tests and Janek's go on the commit message. No hardware-only check. What a person could look at, optional: the two new messages are toasts/snackbars that wrap (not checked at 360 px in all languages); a failed read is hard to cause by hand.

Proposed commit message:

core: settings readers that say a failed read, Setup as display only

Every setting has one reader that passes a failed read on (#502), the
readers that bypassed them use them (#299), and the daily goal stays
within 1 to 1440. Start, "Save current setup", a preset's Undo and the
Duration and prep dialogs read what is stored, never the page's copy
(#522); a failed read starts or writes nothing and says "Settings can't
be read" (#308). The Setup page is display only: a failed load keeps
what it shows, says so and loads again at its next show. A remembered
mode or Guided file that can't be read back is never overwritten.

Redesigned after four review rounds on keeping the page consistent;
lessons in the archived change folder.
