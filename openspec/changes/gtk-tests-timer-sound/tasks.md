# Tasks: gtk-tests-timer-sound (P16 part b3)

Base: 43fae969c801539b4181c9e3907cc9bcf04b6881. Suites on it: GTK 236 (run 2026-12-07); core 1733 + 18 (16b1 hand-over, core untouched since).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded; not needed, no Android code)
- [x] 1 Understand (said back; Janek "Go, aber ohne aufzuteilen")
- [x] 2 Propose (approved: Janek "Go" 2026-12-07; pre-build agent: twelve questions, answered above)
- [x] 3 Build (GTK 236, was 236; clippy clean)
- [x] 4 Review (one round; fixes test-only, no fix review), then `/simplify` (applied below)
- [x] 5 Specs, docs, list (no spec delta; check-specs green; REFACTORING.md: P16 row notes b3, #322, #339, #361, #380 done and out, their emptied slice headings with them; OPEN-ISSUES untouched)
- [x] 6 Verify and hand over (see Hand-over)
- [x] 7 Ship (Janek "Go" 2026-12-08)

## How each task is proved
No behaviour changes. A rewritten test is proved like a new one: break the production code once the way the old grep guarded (named as "Break"), see the new test fail, restore. A part that can't fail that way keeps a one-line grep and the task says so. A lift is a move: the suite stays green.

Host for Timer tests: `setup_host` started through `gtk_test::start` (so Start's suspend block and messages with no page of their own reach the window). Time moves by setting `start_boot_time` back, then `session_tick()`. Players: a `#[cfg(test)]` reader in `sound.rs` for each slot (starting, end, interval, preview: volume, playing).

## Pre-build questions (agent), answered (my calls)
1. Private Timer state: a `#[cfg(test)] impl` block in `timer/imp.rs` gives the tests `advance(secs)`, `start_now()`, `cookie()` and the fields they read; the shared helpers call those.
2. `next_tick_in(phase_elapsed)` takes core's phase elapsed (what `until_next_second` measures), not boot time; Box Breath's 200 ms and "no session" stay outside it.
3. `timer_host` is new: `seeded_app()` (bundled bells) started, with `setup_host`'s preset and Stopwatch off; `setup_host` stays as it is.
4. "The bell plays" = the player is in its slot, at its volume, `playing` set (set at once by `set_playing`); bundled bells only (a missing custom file would post the bell-error toast).
5. Guided tests use a silent WAV from `meditate_core::lead_in::wav` in the test data folder; 2.22's broken track is a file of junk bytes.
6. Desktop side effects: no notification and no MPRIS player under `cfg(test)` (proposal, quiet host); 2.18 reads `COMPLETE_SENT` for "the notification still goes out".
7. Cleanup: `gtk_test::run` calls `sound::stop_all()` after each job; a test that runs a session ends it (Discard or Save) before `window.destroy()`, and `run_session`'s teardown cancels its ticks.
8. Suspend block: asserted granted (non-zero) on a desktop session; the GTK tests need a desktop session already (BUILDING.md) and CI doesn't run them.
9. 2.4: the start text `on_start` stored is read back, time moved past a second, then the snapshot and the saved row must carry it.
10. 1.21: "a write that changed nothing marks nothing" and "a write marks Log and Stats" are asserted (the marks are readable); `trigger_sync` stays a one-line grep (no account in a test).
11. "Once": AdwToast replaces a toast with the same id, so the count isn't ours to test. 1.5 checks the toast shows and the store is unchanged; 3.7 that it shows. No counter.
12. Save failures: a helper `gtk_test::without_db_until(app, done)` keeps the database out until `done` holds (here `!saving`), pumping the loop.

## Review Focus
- **A widget test weaker than its grep**: every behaviour the grep's comment names is asserted, kept as a one-line grep, or named here as dropped shape.
- **Unshown window limits**: no frame clock, not active, not mapped. A test that passes only because a handler never runs → check by breaking.
- **Test isolation**: one GTK thread for all tests; a session, a timeout (tick, heartbeat, settle), a player in a slot or a suspend block left over must not leak into the next test.
- **Silent audio**: no test plays sound on the speakers; the mute must not reach a release build.
- **A living spec naming a test**: names and files kept (`check-specs.sh`).

## 0. Shared
- [x] 0.1 Quiet host under `cfg(test)`: `sound::start` mutes, `notify_complete` only sets `COMPLETE_SENT`, `refresh_media` registers nothing. `sound.rs` slot readers; `gtk_test`: `timer_host`, `run_session`, `without_db_until`, `sound::stop_all()` after each job; `timer/imp.rs` `#[cfg(test)]` accessors (answers 1, 3, 7, 12).
- [x] 0.2 `timer/imp.rs`: lift `tick_wait(session, now)` from `start_tick`.

## 1. Setup page (`timer/imp.rs`, `timer/mod.rs`)
- [x] 1.1 `an_unreadable_setup_keeps_the_page_and_says_so`: replace the grep tail: with the database gone, tapping a preset, the label row and Custom Time change nothing and say "Settings can't be read"; Guided Start without a file starts nothing and reads nothing. Window line (`session_shape`) stays a grep. Break: drop `setup_read` in the label row.
- [x] 1.2 `a_start_with_unreadable_settings_starts_nothing`: + the toast "Settings can't be read, the session didn't start"; the session's length is the stored one even when the page's cell differs. Break: start from `countdown_target_secs`.
- [x] 1.3 `a_failed_setting_says_so_and_springs_back`: a length, switch, volume and preset change with the database gone → "Save failed", and after one main-loop turn (database back) the rows show the stored values; a failed volume plays nothing. Dropped: the `write_ok` count; the remember writes' no-reload is 1.10. Break: no `load_setup` in `setting_saved`.
- [x] 1.4 `setup_summaries_follow_a_sync_and_leaving_a_page_stops_a_preview`: a bell changed in the database, `load_setup` → the Bells summary follows; a preview playing, the Bells page hidden → stopped. Break: drop `refresh_setup_summaries`.
- [x] 1.5 `a_failed_preset_apply_is_not_written_twice`: apply with the database gone → one "Save failed", the stored setup unchanged, no event written once it is back. Break: apply twice.
- [x] 1.6 `an_unreadable_preset_says_so`: a preset with a newer version's entry, tapped → "This preset can't be read", setup and store unchanged. Break: apply the defaults.
- [x] 1.7 `showing_a_saved_signal_mode_writes_nothing`: `load_setup` after a change of every switch, spin, Cues and bell toggle in the store writes no event (events counted). Break: drop a `loading` guard.
- [x] 1.8 `setup_re_reads_only_while_no_session_runs`: running session, stored length changed, `load_setup` → the target stays, the label subtitle and summaries follow. Break: drop the `UiState::Idle` guard.
- [x] 1.9 `an_open_manage_bells_follows_the_bell_inputs`: Manage Bells open, the length shortened under an interval bell → its row greys at once; same after `load_setup`. Break: drop `rebuild_open_manage_bells`.
- [x] 1.10 `setup_rereads_bell_rows_when_shown_again`: a bell's sound renamed, then deleted; the Bells page `shown` → new name, then "Missing"; with the database gone the rows keep their text. Break: no refresh on `shown`.
- [x] 1.11 `manage_files_changes_follow_the_selected_file`: the selected guided file renamed, then deleted in the store; `load_setup` → renamed, then cleared; during a session nothing changes. Break: drop the Idle guard.
- [x] 1.12 `an_empty_guided_file_says_playback_failed`: a 0 s file picked, Start → "Couldn't start playback", no session; no file → nothing said; Stopwatch on and off flips Start's sensitivity as core's `can_start`. Break: drop `refresh_start_sensitive` from the hero refresh.
- [x] 1.13 `custom_time_takes_its_hours_limit_from_core`: the Custom Time dialog's hours spin max is 23 (hand-written), the Log editor's for a 25 h session is 25. Break: a fixed 23 in the Log editor.
- [x] 1.14 `start_and_a_mode_switch_close_every_toast`: a toast up, mode switched → gone; again, Start → gone. Break: drop `dismiss_toasts` in `on_mode_switched`.
- [x] 1.15 `every_setup_bell_has_a_volume_row`: each of the Setup bells' expanders holds a Volume row with a slider. Break: skip one bell.
- [x] 1.16 `every_signal_choice_stays_selectable_without_vibration`: no haptic → every Sound/Vibration/Both toggle in Setup and the interval-bell editor is enabled, the note shows, the toggle group has a width request. Break: `set_enabled(false)` on Vibration.
- [x] 1.17 `a_breath_change_starts_from_the_stored_pattern`: stored 5-5-5-5, the page's cell 4-4-4-4, a phase step → stored 6-5-5-5; "Save current setup" stores 5-5-5-5. Break: step from the cell.
- [x] 1.18 `the_duration_row_always_shows_the_selected_modes_length`: Box Breath selected, Timer's length changed in the store, `load_setup` and a mode switch away and back → the row shows Box Breath's length each time. Dropped: the write count. Break: write Timer's length in `load_setup`.
- [x] 1.19 `a_volume_change_keeps_the_mode_it_was_made_in`: End Bell slider moved in Timer, switch to Box Breath before it settles, flush → stored for Timer, Box Breath's unchanged. Break: read the mode in `save`.
- [x] 1.20 `a_pending_volume_is_saved_before_the_rows_reload`: slider moved, `refresh_volume_rows` before it settles → stored and shown at the new level. Break: drop the flush.
- [x] 1.21 `the_active_preset_is_marked` (`application.rs`): the preset matching Setup has the check, the accent and Selected; a Setup write unmarks it, a write that changed nothing re-marks nothing. Break: drop the `accent` class.

## 2. Running session (`timer/mod.rs`, `timer/imp.rs`, `application.rs`)
- [x] 2.1 `every_start_dispatches_what_core_returns`: Timer without preparation, Start → the starting bell's player plays at its volume. Dropped: the start count, `start_signals`. Break: skip dispatching the start effects.
- [x] 2.2 `start_saves_a_pending_volume_first`: Starting Bell slider moved, Start at once → stored and the bell plays at the new level. Break: drop the flush in `on_start`.
- [x] 2.3 `every_session_bell_plays_at_its_own_volume` (`sound.rs`): starting, interval and end bell at 30, 60, 90 % → each player at its own gain. Break: one bell at a fixed level.
- [x] 2.4 `a_session_keeps_the_start_text_of_its_start`: a session started with a fixed start text; the snapshot and the saved row carry it. Dropped: the call count, `session_start_time`. Break: save from the time at Save.
- [x] 2.5 `only_a_successful_save_leaves_the_running_page`: Save with the database gone → the running page stays, the buttons come back, a pending close is dropped; a second Save during the write is ignored; Discard is insensitive during the write; database back, Save → the page pops (`timer-stopped`) and the row is stored. Window line (`defer_close`) is `save_then_close_at_once`. Dropped: the emit count. Break: reset before the write.
- [x] 2.6 `an_ended_session_stops_its_heartbeat_and_shows_a_saved_kept_one`: the session ends → no heartbeat left, its backup row written and the Log marked. Break: drop `cancel_snapshot_tick`.
- [x] 2.7 `the_running_page_is_the_only_end_screen`: a running Timer shows core's buttons ([Pause][Save]), the note field is on the running page, Save stores the Setup label. Dropped: the gone names. Window lines (`note_editor`, one `end_controls`) stay greps. Break: save without the label.
- [x] 2.8 `space_never_ends_a_session`: in overtime, `toggle_playback` → still running, nothing saved. Dropped: `FinishOvertime`. Break: toggle without asking core.
- [x] 2.9 `the_running_page_cannot_be_popped_by_the_user`: a started session's page in the window can't pop. Break: `can_pop(true)`.
- [x] 2.10 `closing_keeps_pending_deletes_and_the_session_time`: a Log delete waiting for Undo and a session 30 s past its last snapshot; the window closes → the delete committed, the snapshot current. The quit action's "goes through close" stays a one-line grep. Break: drop `save_snapshot_now`.
- [x] 2.11 `box_breath_ticks_on_a_timer_not_on_redraws`: Box Breath running in the unshown window (no frames), the main loop pumped for 1.2 s → the phase moved. Break: tick from the frame callback.
- [x] 2.12 `the_tick_follows_the_sessions_seconds`: unit test of `next_tick_in`: 2.300 s → 0.705 s; 3.000 s → 1.005 s. Break: a fixed second.
- [x] 2.13 `a_running_session_blocks_suspend`, 2.14 `a_paused_session_lets_the_computer_suspend`: Start → a block held; Pause → released; Resume → held; only one at a time. Break: no release on pause.
- [x] 2.15 `a_refused_suspend_block_tells_the_user`: stays a one-line grep (a refusal can't be made on the host).
- [x] 2.16 `escape_pauses_only_where_the_pause_button_would`: in overtime, `on_pause` → not paused, the tick still runs. Break: drop core's check.
- [x] 2.17 `save_joins_pause_when_preparation_ends`: 5 s preparation, ticked to 6 s → [Pause][Save]. Break: refresh the buttons only on pause.
- [x] 2.18 `an_auto_finished_session_is_saved_with_undo`: Auto-Finish on, ticked past the end → saved and back on Setup; the unshown window isn't active, so no toast waits; the Auto-Finish row greys with Stopwatch on. The toast with Undo needs an active window: one-line grep. Break: no save on `saves_now`.
- [x] 2.19 `the_add_button_says_that_it_saves`: in overtime the Add button's label wraps, centred. Break: no wrap.
- [x] 2.20 `an_auto_save_lets_the_end_bell_ring`: Auto-Finish end → the end bell's player still plays; a tapped Save stops it. Break: silence on every save.
- [x] 2.21 `a_discard_question_closes_when_the_session_saves_itself`: Discard asked, ticked past the end → the dialog closed and the session saved; asking leaves a ringing bell; Discard confirmed stops it. Break: keep the dialog.
- [x] 2.22 `a_failed_guided_track_pauses_and_says_so`: Guided with a broken file → paused, the player gone, "Guided audio stopped playing"; Start while the length is read starts nothing. Break: no pause on error.
- [x] 2.23 `guided_track_stops_on_cores_signal` (`application.rs`): a Guided session ticked to its end → the guided player is gone when the end bell rings. Break: drop the `StopGuidedAudio` arm.
- [x] 2.24 `overtime_hero_reads_core` (`application.rs`): a Guided 60 s file in overtime → the hero shows 01:00, not the Timer target. Break: show the Timer target.

## 3. Sound, bells, guided (`sound.rs`, `bells.rs`, `guided.rs`, `volume_row.rs`, `sounds.rs`, `preview_button.rs`, `application.rs`)
- [x] 3.1 `only_a_healthy_player_still_in_the_preview_slot_restarts`: a preview restarted while it plays seeks to 0 and plays; one replaced by another preview isn't restarted; one in error isn't. Break: restart any player.
- [x] 3.2 `every_preview_plays_through_one_slot`: a bell preview, then a guided preview → the first stopped and notified, one in the slot. Break: a second slot for guided.
- [x] 3.3 `every_bell_player_gets_the_bell_volume`: a bell's player at 40 % has the gain of 40 %. The creators list stays (a structure rule). Break: no `set_volume`.
- [x] 3.4 `the_lead_in_plays_before_a_bluetooth_bell`: the `Lead` unit part stays; the wiring stays one-line greps (no Bluetooth on the host).
- [x] 3.5 `an_unexpected_audio_error_says_import_failed`: the log call stays a one-line grep (process-wide log).
- [x] 3.6 `no_shell_code_reads_the_stored_file_path`, `no_other_module_creates_a_media_player`: unchanged (structure rules).
- [x] 3.7 `an_unreadable_sound_library_says_so_once` (`bells.rs`): Manage Bells with the database gone → "Sounds and patterns can't be read" once, rows without names; Setup's bell rows read names through their slot (a renamed sound shows). Break: read the name with `resolve_sound_name`.
- [x] 3.8 `letting_go_of_the_slider_plays_at_once`, 3.9 `a_volume_is_saved_even_when_the_page_has_closed` (`volume_row.rs`): a row moved, its page closed before it settles → saved; the unmap saves at once; a click on a level twice restarts the same player. The pointer release (controller, phase) stays a grep. Break: skip the save once the page is gone.
- [x] 3.10 `a_local_file_gone_since_the_scan_is_missing` (`guided.rs`): Start with a Local Folder file deleted → "file missing", no player, no session. Break: check after the player.
- [x] 3.11 `a_guided_wav_is_stored_converted`: the size-cap toast stays a one-line grep (a 100 MB file).
- [x] 3.12 `a_failed_delete_keeps_the_audio_file`: a guided file deleted with the database gone → the file stays, "Delete failed", no Undo. Break: delete the file first.
- [x] 3.13 `a_name_with_hash_or_percent_opens`: unchanged (the escaped-URI rule is a structure rule).
- [x] 3.14 `the_sound_delete_stops_its_preview_first` (`sounds.rs`): a rename then a preview → stopped by the delete after the rebuild. Dropped: the `Preview::new` count. Break: a new preview per rebuild.
- [x] 3.15 `both_pattern_pages_stop_their_preview_when_left` (`preview_button.rs`): stays (vibration can't run on the host).
- [x] 3.16 `a_deleted_bell_takes_its_file` (`application.rs`): a custom bell with a file in the sounds folder, deleted → the file gone. Break: delete the row only.

## 4. After
- [x] 4.1 Every module comment saying tests read source goes where none do any more.

## Done while building (what differs from the plan above)
- Every rewritten test failed once on its named break, then passed (breaks run in batches of independent ones; a test hit by two breaks was run again with each alone).
- The lift is `tick_wait(session, now)` (answer 2's name was `next_tick_in`): Box Breath's 200 ms went in with it, so 2.12 checks that too. The accessors are `start_now`, `advance`, `shift` (no tick), `suspend_cookie`, `ticking`, `heartbeat`, `start_text`, `guided_track`, `is_saving`, `volume_row`; `VolumeRow::scale` and `sound::slots` are `#[cfg(test)]`; `db::shows_slot` reads a toast by its slot. No `run_session` helper was needed; `without_db_until` went unused (a `pump_until` inside `without_db`), so it is gone. `setup_host` now starts its app.
- Toasts go up on the next main-loop turn (`post_in_view`): tests settle before they look (`says`); found when the first guided test passed for the wrong reason.
- `is_visible` walks the parents, so tests read `get_visible` (as in b2).
- Kept as a grep, with the reason: 1.3 the last-mode memory's no-reload; 1.5 "one apply, nothing to put back" (a write that fails while reads work can't be made in a test; the toast and "nothing written later" are widget checks); 1.7 the preparation spin's guard (a shared key, no mode switch flips it); 1.17 Save current setup reads the store; 1.21 `trigger_sync` (no account); 2.7 one `end_controls` (window); 2.10 Ctrl+Q through close; 2.15 refused block; 2.18 the Undo toast (needs an active window); 3.2 the guided chooser calls `play_guided_preview`; 3.9 the unmap save (never mapped); window `session_shape` line in 1.1.
- Dropped as shape: 1.21 the Selected accessible state (no reader); 3.7 "Setup has no `resolve_sound_name`" (1.10 checks Setup's names follow); bells #353 "built once per showing" and "the library read once" (not observable in an unshown window); the `Preview::new` count (3.14 checks the behaviour).
- Found while building: `bells.rs` had two more source tests through its `production_fn` helper, `bell_pages_reread_names_when_shown` and `an_unreadable_bell_list_keeps_its_rows`; both are widget tests now and the helper is gone (64 tests in all). The Setup bells' Bells page only reloads a failed save when it is in the window (`setting_saved` finds the view through the root), so 1.3 pushes it first, as the app does.
- 2.5's second tap is tested on the successful write (both taps fail alike while the database is gone).
- 1.7 counts events across a mode switch: Box Breath's never-set keys show defaults, so a missing guard writes; showing a stored value again writes nothing either way.

## Review round 1 (reviewer agent + /code-review high)
Every finding checked against the code; all held. Fixed (tests only, plus the test run's cleanup), each new part failed once on its break:
- `closing_keeps_pending_deletes_and_the_session_time` left its session ticking and its suspend block held for the rest of the run: it discards now.
- The tick re-arming itself was no longer checked: 2.12 now also pumps a started Timer until the running page shows 24:58 (two ticks by themselves). Break: no re-arm.
- Manage Files' callback following the selected file: one-line grep kept in 1.11.
- 1.3 now also fails a length change (`set_countdown_target`) and sees it spring back. Break: no `setting_saved`.
- 2.13 "one at a time": a second acquire keeps the cookie. Break: no early return.
- 1.8 the label subtitle follows during a session. Break: no subtitle refresh in the session branch.
- 3.9 `a_volume_is_saved_even_when_the_page_has_closed` also checks: a restarted bell shows Stop, another bell sound gets its own player, a step with no target keeps the waiting level, and the unmap lets go (`pressed = false`, a grep). Breaks: each alone.
- 3.7 the library read and the names go through `library_read` / `name_text`: one-line greps (the list and the library can't fail apart in a test).
- Kept greps tightened to their function: `wrote` (now also its `if !changed.any()` guard, whose only effect, no sync, can't be seen in a test), the Undo toast after `reset_mode`.
- `gtk_test::run` removes the test data folder after each job, so no audio file reaches the next test or run.
- `tick_wait` moved above `overtime_add_button_label`'s doc comment; two doubled test doc comments removed.
- Named, not changed: 1.9 counts rebuilds with a stub `Rebuilder` instead of checking a greyed row (the named break is caught); 1.1's `restore_last` is core's rule (core tests), the widget part checks the restored choice; 1.2's "an unreadable bell says so wherever it is read": 1.1 checks the rows grey out and the load says so.
- The fixes change no behaviour, data or sync: no fix review (step 4 rule); /simplify next.

## /simplify (four angles), applied
- Shared in `gtk_test` instead of copies: `timer_host` returns `(app, window, view)`, `timer_host_with(seed)` seeds before its one Setup read, `seed_twenty_five` (both hosts and 1.1), `started_timer`, `set`, `setting`, `starting_bell`, `running`, `says`, `plays_at`, `bell_sound`, `my_chime_file`, `write_file`, `silent_wav`.
- The test runner ends a running session (`end_session`, a test accessor) and destroys every window after each job, so a failing test leaks nothing; the per-test `on_discard`/`destroy` lines went.
- `shows_toast`/`shows_slot` settle themselves (a toast goes up a turn late), so no caller can look too early; both `says` copies went.
- `on_start` is `pub(crate)` (the `start_now` wrapper went); `volume_row` takes the `SetupBell`.
- Faster: 2.4 fixes the start text through `fix_start_text` instead of sleeping 1.1 s; 2.12 waits for one tick and checks the next one is set; 3.9 flushes the last step instead of waiting; `bell_host` no longer starts its app.
- 1.1 keeps its host database and swaps it out with `without_db` instead of by hand.
- Skipped, with reason: 1.21 rebuilding the presets directly instead of waiting out the 300 ms queue (then nothing would check that a write queues the rebuild); the quiet host's mute at the three player creators instead of `start` (every player goes through `start`, one line instead of three, the proposal's decision); `shows_button` kept (`button_in` panics on a missing button, the test needs "not shown").
- After it: GTK 236 green, clippy clean; every earlier break run again, each still caught by its test.
- Non-test lines: +4 (`timer/imp.rs`: the lift and the notification guard); the rest is `#[cfg(test)]`.

## Hand-over
- GTK 236 green (was 236), clippy `-p meditate -p meditate-core --all-targets` clean, check-specs green. Core and Android untouched (no diff), so their suites were not run again (16b1 hand-over: core 1733 + 18).
- A refactor package (P16): no hardware check; commits after the simulated tests and Janek's go on the message.
- Proposed commit message:

  gtk: widget tests for timer, bells and sound (P16 part b3)

  The last GTK tests that read source text for the Timer page, bells,
  sound, guided files and volume rows now drive the real widgets in a
  window that is never shown: Start, ticks, Save, Discard, presets,
  sliders and players, checked by what is shown, stored and played.
  A test run stays quiet (bells muted, no notification or media player
  on the desktop), and the runner ends any session and closes every
  window after each test. What the host can't run (the Bluetooth
  lead-in, a refused suspend block, the slider's pointer release,
  vibration, window lines) stays a one-line source check.

  Nothing a user sees changes.
