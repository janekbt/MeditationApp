# GTK tests: functions instead of source text (P16 part b1)

## Why
P16 part b is the GTK crate's share: #322, #339, #361, #380. About 130 GTK tests read source files and look for exact code text, so every refactor breaks them without any behaviour change, and eight copies of a "read a file" helper, eight body slicers and six directory walkers serve them. Part b is split in three (Janek, "Go"): b1 (this) does the deletions, the function tests and the shared helper; b2 and b3 turn the remaining greps into widget tests (b2: Log, Stats, window, labels, preferences; b3: timer, bells, sound, guided).

## What Changes
Tests only, plus small pure functions lifted out of GTK glue so they can be tested. Nothing a user sees changes.
- **One test helper module** `test_src` (replaces `main.rs` `source_test`): `source(rel)`, `production(rel)` (up to the first test module), `fn_body(src, head)` (from a head like `"fn start("` up to the top-level `}`; a head, since some callers name generic functions), `method(src, sig)` (up to the indented `}`), and `rust_sources()`, the `src/**/*.rs` files read once (`OnceLock`). The eight readers (`sync_runner`, `labels`, `timer/mod`, `preferences`, `log/mod`, `window/imp`, `timer/imp`, `main`), the eight slicers and the four `src` walkers (`i18n.rs`, two in `db/mod.rs`, `sound.rs:661`) go; each lint keeps its own cut of test code.
- **Deleted** (each covered elsewhere, named in tasks.md):
  - `window/imp.rs` `sync_status_tests` (5): core `format.rs` tests `synced_ago_key` with every case and the clamp.
  - `vibration_editor.rs` (8) copies of core `vibration.rs` tests; the cases core lacks move to core (shorten by grid samples, one sample, resample to 0, the midpoint after resampling, `max_points_for_duration_s` at 0.5 s and 1.5 s).
  - Shape-only greps: `application.rs` `session_settings_come_from_core`; `timer/mod.rs` `every_session_takes_its_bells_from_core`, `the_cues_toggle_writes_nothing_while_it_loads` (one line of `timer/imp.rs` `showing_a_saved_signal_mode_writes_nothing`, which stays).
- **Function tests instead of greps:**
  - Sync status: the title `match` in `refresh_sync_status` becomes `fn status_title(&SyncIndicatorState) -> String`; one table test over it (with "synced" rows at 90 s, 1 h and 1 day ago, which replace what the five deleted window tests checked of `format_synced_ago`), `not_synced_line` and `failure_reason_text` replaces the text greps of `refused_uploads_show_by_name_and_retry_sends_them_again` and `a_missing_password_shows_in_the_status` (names kept) and the gettext-id half of `application.rs` `test_toast_and_wording_are_translated`. The Sync Now wiring grep stays until b2.
  - Space key: `fn space_toggles(focus, dialog_open) -> bool` lifted from the window's key handler; tested with an Entry's inner Text, a TextView, a Button and an open dialog.
  - Suspend block: `fn inhibit_flags(keep_awake) -> ApplicationInhibitFlags`; SUSPEND always, IDLE only with Keep screen awake.
  - Volume slider (#361): the settle, hold and release decision becomes a pure `Slider<T>` in `volume_row.rs` (state: pressed, pending; events: change, press, release, timer, unmap, insensitive, flush; outputs: arm 400 ms or 2 s, save, save and play). outputs also cancel the armed timer, which the shell holds. Unit tests replace the decision greps of `letting_go_of_the_slider_plays_at_once` and `a_volume_is_saved_even_when_the_page_has_closed` (names kept); the greps of the play step (save before the Stop button check, restart before a new player) stay until b3. GTK only: Android's slider has no timers.
  - Bluetooth lead-in: the waiting list (`Lead`: join, drop one, wake only the current noise) becomes a small generic struct with tests; they replace the join, stale-wake and drop greps of `the_lead_in_plays_before_a_bluetooth_bell`, which loses the `-> Duration` asserts too (the compiler holds them); its other greps (the vibration wait and Stop in `dispatch_fire`, end-of-stream and late wake, cache, sound-server fallback) stay until b3.
- **Left for b2/b3:** greps with no cover today (review round 1 added `stats_inputs_and_day_caption_come_from_core`, `the_app_opens_its_database_with_the_bundled_bells`, `custom_time_takes_its_hours_limit_from_core`, `every_start_dispatches_what_core_returns`: they guard wiring the core tests can't see; `startup_clears_orphaned_audio_before_the_first_sync`, `every_session_bell_plays_at_its_own_volume`, the restore grep in `labels.rs` `undo_puts_a_deleted_item_back_in_its_place`, the tail of `guided.rs` `a_guided_wav_is_stored_converted`, `save_and_test_check_the_password_and_https_alike`: `EmptyUrl` and `EmptyUsername` share one text, so a table test can't replace its point, that Save and Test use one mapping); every grep that becomes a widget test, and every test a living spec names that is not rewritten above (these keep their names so no proof line changes).
- Left out: an `ngettext_n` helper to make `every_plural_count_is_filled_in` unneeded (new code for a lint that works).

## Decisions
- Split P16 part b in three, b1 first (Janek, "Go" 2026-12-07).
- Tests named in a living spec keep their name and file; none is deleted here (my call), so no proof line changes.
- The slider machine stays in GTK (my call): Android plays on Slint's release callback, no shared rule.
- Pre-build agent: nine questions, all answered in the plan above (my calls).
- A delete whose covering test turns out missing is not deleted: it moves to b2/b3 and tasks.md says so (my call).

## Capabilities
None (`skip_specs: true`): no behaviour changes; no test named in a spec is deleted or renamed.

## Impact
- Core: `vibration.rs` tests (3 cases moved in).
- GTK: tests in `main.rs`, `sync_runner.rs`, `labels.rs`, `timer/mod.rs`, `timer/imp.rs`, `preferences.rs`, `log/mod.rs`, `window/imp.rs`, `i18n.rs`, `db/mod.rs`, `sound.rs`, `guided.rs`, `application.rs`, `vibration_editor.rs`, `volume_row.rs`; small lifts in `window/imp.rs` (`status_title`, `space_toggles`), `timer/imp.rs` (`inhibit_flags`), `volume_row.rs` (`Slider`), `sound.rs` (`Lead`).
- Android, translations, data, Android build environment: untouched.
- Docs: REFACTORING.md (P16 row notes part b1; #339's synced-ago and #380's vibration duplicates and helper sentences go).
