# Tasks: gtk-tests-widgets (P16 part b2)

Base: 38221f198797d8366299b80b22fd09d06c11236a. Suites on it: GTK 235 (run 2026-12-07); core 1733 + 18 (16b1 hand-over, same tree).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded; not needed, no Android code)
- [x] 1 Understand (said back, Janek "Go"; window greps stay, Janek)
- [x] 2 Propose (approved: Janek "Go" 2026-12-07; pre-build agent: ten questions, answered above)
- [x] 3 Build (GTK 235, was 235; clippy clean)
- [x] 4 Review (three rounds; the third on the test host Janek chose from /simplify), then `/simplify` (twice; applied below)
- [x] 5 Specs, docs, list (no spec delta; check-specs green; REFACTORING.md: P16 row notes b2, the done parts of #339, #361, #380 out; BUILDING.md: what the GTK tests need; OPEN-ISSUES untouched)
- [x] 6 Verify and hand over (see Hand-over)
- [x] 7 Ship (Janek "Go" 2026-12-07)

## How each task is proved
No behaviour changes. A rewritten test is proved like a new one: break the production code once in the way the old grep guarded (named in the task), see the new test fail, restore. A test that can't fail that way keeps its grep for that part and the task says so. A lift is a move: the suite stays green.

## Pre-build questions (agent), answered (my calls)
1. Toasts posted on the window (3.3) need the running app's window, which a test can't register (see Done 1.x): that call stays a one-line grep; the default-app guard was tried and dropped, it reaches no window either.
2. `map` by hand (3.1): the test realizes the unshown window first; if GTK still aborts, the grep stays without further tries.
3. The filter popover isn't popped up: the tests call the rebuild directly; `popover.connect_show(` stays a one-line grep.
4. An unshown window never paints its first Log (that runs on map): tests call refresh; the first paint stays uncovered (same rule as the window greps).
5. Undo toasts: the test presses the toast's own Undo button (`button_in`); no finder by slot was needed.
6. 4.2 and 4.3 check `sound::previewing()` right after the press, before any settle.
7. 4.5: "Enter a password" and "Keyring read failed" need the system keyring: dropped as shape, not kept as greps.
8. 4.6: stays a grep (see 4.6).
9. "Database gone" (1.4, 1.8) fails reads too: 1.8 runs with the Log not in view, so it asserts the card back and the Log mark.
10. Dialog answers in tests emit `response` and then `close()`, as a click does.

## Review Focus
- **A widget test weaker than its grep**: every guarded behaviour the grep's comment names is either asserted by the new test, or kept as a grep, or named here as dropped shape.
- **Unshown window limits**: a test that passes only because nothing is mapped (a handler that never runs) → check by breaking.
- **Test isolation**: tests share one GTK thread (`gtk_test::run`); a dialog or toast left open, or a thread-local (preview, data job) left set, must not leak into the next test.
- **The lifts**: `import_path` and `export_dialog` do exactly what the inline code did, in the same order (ask before writing, one write).
- **A living spec naming a test**: names and files kept (`check-specs.sh`).

## 1. Log (`log/mod.rs`; host: `gtk_test::log_host`)
- [x] 1.1 `a_filter_change_reloads_without_marking_the_data_stale`: sessions with and without a note; a sync's Log mark set; notes-only on → the cards show only noted sessions at once, and the Log mark is cleared and nothing else is marked. Same for picking a label. Break: drop `self.reload()` from `set_filter_notes_only`; mark everything stale there (review round 1). Dropped shape: no `pub *_dirty` fields.
- [x] 1.2 `the_edit_dialog_re_reads_the_log_when_it_closes`: edit dialog open, a session added behind it and the Log marked, the dialog closes → its card shows. Break: drop the `connect_closed` refresh.
- [x] 1.3 `the_filter_shows_and_maps_the_labels_it_was_built_from`: in a `MeditateWindow`, opening the filter fills the combo with the labels and selects the active filter; a label deleted after that leaves the pick mapped through the shown ids; a rebuild while a filter is set shows and keeps it; "All labels" shows all; picking the row already active reloads nothing. Break: pick through a fresh label read.
- [x] 1.4 `a_deleted_filter_label_clears_the_filter`: filter by a label, the label deleted and the Log marked, refresh → filter cleared, all cards shown; with the database gone the filter stays (its log line is a grep); with the filter popover open, the combo shows the label gone. Break: skip `reconcile`.
- [x] 1.5 `an_edit_keeps_the_start_seconds`: a session at 07:12:45, note edited and saved → stored start still at second 45. Break: build the start at second 0.
- [x] 1.6 `a_save_keeps_the_loaded_log`: more than a page loaded (Load more), one edited and saved → as many sessions loaded as before, the unchanged cards are the same widgets, Load more stays hidden with every session loaded; a Log mark set before the save re-reads every card on close; Add writes a new row. The failed re-read's mark is a grep. Break: re-read only the first page. Dropped shape: one `read_sessions`.
- [x] 1.7 `the_log_captions_come_from_core_days`: the spec's scenario (10 + 5 min on one day, one session on another, both deleted) → "1 session · 5m" and no header for the other day, also across a rebuild; Undo brings both back; a committed delete drops it from the caption and marks nothing (#342); all 15 loaded deleted with one older left → the list with Load more, during and after the Undo time, "No sessions" once none is left; a filter matching nothing → filtered-empty. Breaks: caption before the pending filter; no Load more check, no layout on Undo, no `retain`, `log: true` (review round 1).
- [x] 1.8 `a_failed_delete_brings_the_card_back`: delete a card, the database gone, commit → "Delete failed" on the page in view, the card is back and the Log is marked. The one write (#335) is a grep. Break: remove the cards before the result.
- [x] 1.9 The module comment saying these read source goes.

- Done 1.x: every Log test failed once on its named break, then passed (16 green). Found while building: start times are stored as local time without an offset (`2025-06-01T07:12:45`); a write through `with_db` marks the Log, so a test paints it with the dirty-checked `refresh`, as the page does. A window in a test is never added to the app (that needs `startup`, which opens the real database), so `data_changed` and `post_in_view` reach no window: 1.4 marks and calls `refresh_shown` as `data_changed` does; 1.8's toast stays a one-line grep (`write_ok(&anchor, "log.delete"`), and "two deletes in one write" is dropped as shape. `show_edit_dialog` is `pub(crate)` so the tests can open the editor. New `gtk_test` helpers: `log_host`, `add_session`, `button_in`, `save_note`.

## 2. Log and Stats in `application.rs` and `stats/imp.rs`
- [x] 2.1 `log_cards_name_the_guided_file`: a guided session's card shows the file's name between label and note, dimmed; a deleted file keeps its last name. Break: drop the guided line.
- [x] 2.2 `log_edit_duration_comes_from_core`: a 20 min 34 s session note-edited keeps 1234 s; Add at 0 min 0 s has Save insensitive. Break: duration from the spins at whole minutes.
- [x] 2.3 `log_edit_keeps_failed_saves_and_long_sessions`: Save with the database gone → the dialog stays open and a toast says so; a 25 h session edited keeps 25 h. Break: close on a failed write.
- [x] 2.4 `stats_inputs_and_day_caption_come_from_core`: a `StatsView` with seeded sessions shows core's `stats_page_from_db` numbers (sessions, total, streak); the trend's 30-day wording is a grep (it shows only after 60 days). The day-caption half is 1.7; the trend translation is `i18n.rs` `every_language_translates_every_text` (b1). Break: count the total in the shell.
- [x] 2.5 `a_failed_stats_read_says_so_and_keeps_the_page` (`stats/imp.rs`): read once, then the database gone, reload → the shown numbers stay and Stats is marked stale; a failed chart read moves the period toggle back and keeps the bars; Bars/Line redraws without a read. Stays a grep: the toast only while mapped. The `.blp` toggle-name check stays (a file check).

- Done 2.x: each failed once on its named break (2.2 also with Add always on, 2.3 also with the 23 h cap, 2.5 on all three parts), then passed. `edit_and_save` uses `gtk_test::save_note`.

## 3. Labels (`labels.rs`)
- [x] 3.1 `label_rows_reread_their_label_when_shown_again`: Setup's and the Log edit's label row; the label renamed, `map` emitted → the new name; the label deleted, `map` again → "(none, pick one)" (review round 1).
- [x] 3.2 `a_sync_asks_about_a_duplicate_label_like_the_phone`: two labels named alike with different uuids (as a sync leaves them), `ask_about_label_conflict` on a `MeditateWindow` → "Duplicate Label" with the spec's text, Merge and Keep Both; Merge → one label, its sessions moved, the Log in view read again; Later → closes, the conflict stays; with another dialog open, none is shown. The call site in `application.rs` stays a one-line grep.
- [x] 3.3 `a_failed_keep_both_says_so`: Keep Both with the database gone → "Save failed" on the page in view, and a second ask doesn't come straight back in the same response. Break: drop the `write_ok` check.
- [x] 3.4 `undo_puts_a_deleted_item_back_in_its_place`: in the presets, guided and vibration choosers, delete the middle row and press the toast's Undo → the row is back in the middle. Break: restore with a new insert.

- Done 3.x: each failed once on its named break (3.1 on each row's map handler; 3.2 on the open-dialog guard; 3.3 on the `write_ok` check; 3.4 on each list's restore turned into a new insert), then passed. 3.1 works: the window realized, `map` emitted by hand runs the handler. A second label as a sync leaves it comes from `Database::replay_events` with a peer's `label_insert`. 3.2's "merged label leaves the pages" (`data_changed`) and 3.3's toast need the running app's window: one-line greps. 3.4 presses the toast's own Undo button, no production change.

## 4. Preferences (`preferences.rs`, `data_io.rs`, `sync_runner.rs`)
- [x] 4.1 Lift `export_dialog(now)`; `the_export_takes_its_name_from_core`: its suggested name is core's for a fixed time.
- [x] 4.2 `closing_preferences_stops_the_test_sound`: Preferences open, the Bluetooth Test pressed (`sound::previewing()` true), the dialog closed → `previewing()` false. Break: drop `stop_preview`.
- [x] 4.3 `the_bluetooth_group_holds_the_lead_in`: the group sits between Statistics and Backup, shows its title and description, the length row's range 0.10 to 5.00 in 0.01 steps with two digits, insensitive while the switch is off; the switch and the length write the stored settings; Test shows Play, plays, and its second press stops (from state); the switch is off again before Play, so no lead-in plays on a Bluetooth output here.
- [x] 4.4 Lift `import_path`; `a_partly_unreadable_file_asks_before_importing` (moved from `data_io.rs` to `preferences.rs`): a CSV with one bad line → the question names it; Cancel writes nothing; Import writes the good rows; a clean file imports without asking.
- [x] 4.5 `save_and_test_check_the_password_and_https_alike` (moved from `sync_runner.rs` to `preferences.rs`): an http URL, Save and Test each → the same toast "URL must start with https://", nothing stored; the shared mapping for the keyring's answers stays a one-line count (review round 1). Dropped shape: no `unreachable!`.
- [ ] 4.6 Sync Now wiring (stays a grep in `refused_uploads_show_by_name_and_retry_sends_them_again`: core keeps the refused list behind `pub(crate)` (`sync::uploads`), so a test can't park a file).
- [x] 4.7 `about_release_notes_come_from_the_metainfo`: `about_dialog()` (the action presents it) → its release notes are core's `about_markup` of the metainfo.

- Done 4.x: each failed once on its named break (4.1 a made-up name; 4.2 no `stop_preview` on close; 4.3 no sensitivity binding, no stop on the second press, the switch writing a fixed value; 4.4 no question, and Cancel importing anyway (the test waits until no data job runs); 4.5 Save mapping its own text; 4.7 cut notes), then passed. Moved, names kept (no spec names them): `data_io.rs` `a_partly_unreadable_file_asks_before_importing` and `sync_runner.rs` `save_and_test_check_the_password_and_https_alike` into `preferences.rs`, where `import_path` and the dialog are. 4.7 lifts `about_dialog()` in `application.rs` (a move; the action presents it); a window-less `present` would put the dialog on screen. 4.5 uses an http URL with a typed password, so the keyring is never asked.
- Whole suite after 1 to 4: GTK 235 green (same count: rewrites and moves); clippy `-p meditate -p meditate-core --all-targets` clean.

## Review round 1 (reviewer agent + /code-review high)
Fixed, each with its break failing once:
- `label_rows_reread_...`: the deleted label's "(none, pick one)" (the spec's scenario) was lost; added.
- `the_log_captions_come_from_core_days`: the spec's Undo, rebuild and "every loaded card deleted" scenarios were lost; added (also the committed delete marking nothing, #342).
- `a_save_keeps_the_loaded_log`: Load more stays hidden asserted; the failed re-read's mark kept as a grep.
- `a_filter_change_...`: a filter change marks nothing else (it set the Stats mark first, so it couldn't see one).
- `a_failed_delete_...`: the one write (#335, all or none) kept as a grep.
- `a_deleted_filter_label_...`: the failed label read's log line kept as a grep.
- `the_bluetooth_group_...`: the switch off is stored too; Test shows Play; Play now runs with the lead-in off.
- `a_sync_asks_...`: heading and the Merge and Keep Both responses asserted.
- `stats_inputs_...`: the trend's 30-day wording kept as a grep.
- `save_and_test_...`: the shared mapping count kept.
- Import test: waits until no data job runs after the clean file too; a `tempfile` dir.
- Windows from `log_host` (and `chooser_host`'s unused one) are destroyed at each test's end.
- `edit_and_save` and the Log's `save_note` were the same: one `gtk_test::save_note`.
- Found by the new captions test: `layout` chose the empty state from `load_more_btn.is_visible()`, which asks every parent up to the window; in a window never shown that is always false. It reads the button's own `get_visible()` now, which `read_sessions` sets. The same in the running app (the window is shown).
- tasks.md lines that no longer matched the code (`pub(super)`, 1.6, 4.4, 4.5, 2.4) corrected.
Rejected: none.
GTK 235 green, clippy clean.

## Review round 2 (fix review: reviewer agent + /code-review high)
All test-only (no behaviour, data or sync change), so no third round. Fixed, each with its break failing once:
- Captions: the empty state during the Undo time; Load more brings the older session in.
- Save: 31 sessions, 30 loaded: Load more stays as before after a save; then every session loaded, hidden.
- Bluetooth: the length row's write (1.23 s stored as 1230 ms); the woodblock call kept as a grep.
- Stats: the bars stay after a failed period change (same chart widgets); Bars/Line draws again.
- Filter: no Setup mark either; a rebuild over shifted labels keeps the filter with no reload (guards `building_filter`).
- Failed label read: the feed is an empty page with Load more hidden (#545).
- Duplicate label: the response labels "Merge" and "Keep Both".
- Import: a file with nothing readable leaves Import off.
- Sync form test: the password field stays empty, so no regression could store a secret.
Dropped as shape (a window never shown has no popover to close): "no popdown when nothing changed" and the notes switch's missing `is_active()` check; Stats' "no reader of its own outside the page". tasks 3.2's "the app's pages marked" is the `data_changed` grep (a merge's own write already marks Setup, so a mark check can't tell).
GTK 235 green, clippy clean.

## /simplify (four angles)
Done:
- `gtk_test`: `seeded_app()` split from `chooser_host` (`log_host` no longer builds and destroys a throwaway window); `log_host` returns `(app, window)` (the Log is `window.log_view()`); `without_db` replaces five take/restore pairs; `stored`/`stored_count` replace four reads by id or count; `answer(dialog, response)` (emit, close, settle) replaces five hand-written pairs; `save_note(window, id, note)` opens the editor itself (`edit_and_save` gone); `pump_until` returns whether the condition came, so `assert!(pump_until(..))` replaces pump-then-assert pairs.
- Import test: one `stored(n)` wait (count and no data job) per step.
- Duplicate-label test: the question bound once; `every card again` walks the feed once.
- The import, Keep Both, failed-save, Stats, failed-delete, filter and save breaks re-run after the rework: each still fails.
Skipped:
- A `Session` builder for the one guided literal in `log_cards_name_the_guided_file`: one caller; a builder plus a changed `add_session` is longer than the literal.
- A `has_more` cell in `LogView` instead of the button's own `get_visible()`: the button's flag is that state, set only by `read_sessions`; a second copy would have to be kept in step.
- `about_markup` computed twice in the About test, the dialog never freed: one test, negligible.
- `respond`/`respond_now` widened to close too: they serve the older chooser tests, which take `&adw::Window`; `answer` covers the new ones.
Asked Janek: the altitude agent's test-host change. Janek: "Jetzt in 16b2" (see below).
GTK 235 green, clippy clean.

## Test host starts its app (Janek "Jetzt in 16b2", from /simplify's altitude angle)
- [x] `application.rs` `a_started_app_keeps_the_database_it_has` first: failed for the right reason (run with `XDG_DATA_HOME` on a scratch dir under `~/.cache`, so the real database was never opened: its mtime unchanged), then `startup` keeps a database it has (the open and `db_path` inside one guard) and it passed.
- `gtk_test::start`: its own bus name per app (`<APP_ID>.Test<n>`: all apps of a run share one bus connection, a second register under one name failed), `NON_UNIQUE`, `register`, `set_default`. `log_host` starts its app.
- Greps that only needed the running app's window are real now, each failing once on its break: 1.8 "Delete failed" on the page in view; 3.3 "Save failed"; 3.2 the merge re-reads the page in view (the Log's cards are new); 1.4 calls `data_changed` itself (the hand copy of it went), and fails without the open-popover rebuild.
- GTK 236 green (+1), clippy clean. A fix review follows (production `startup` changed).

## Review round 3 (fix review of the test host: reviewer agent + /code-review high)
Fixed:
- Only one `if` kept tests off the user's files: under `cfg(test)` `data_dir()` is a folder of the tests' own (`$TMPDIR/meditate-gtk-tests`: database, sounds, guided files, keychain fallback), and `start` asserts its app is seeded. With the guard broken on purpose, the run opened that folder; the real database's mtime stayed 2026-10-22.
- The default app leaked from test to test: `gtk_test::run` unsets it after each job (gio's own unset; no safe binding, one `unsafe` with its reason).
- `startup`'s `read_clock_format` set the desktop's 12 h setting for the whole run and sent stray Log refreshes: it returns when the clock is already set (a real start sets it once), and `gtk_test::run` sets 24 h first.
- `startup`'s guard is test-only: `cfg!(test) && db.is_some()`, so a release build opens as before.
- `answer` emitted the response and then closed, which emitted the close-response too (seen: ["ok", "cancel"]); it now clicks the response's button: one response (seen: ["ok"]).
- Two comments that still said a test can't register its window.
Skipped:
- `without_db` restoring from a drop guard: a panic ends that test, whose app nothing reuses now that the default is unset after each job.
- `#[must_use]` on `pump_until` and the older pump-then-assert pairs in untouched tests: outside this change; the /simplify line means this change's tests.
The breaks of 1.8, 3.2, 3.3, the import's Cancel and Import-off, and the guard test re-run after the rework: each fails. No round 4: the round-3 fixes are test-host code, and the one production line now leaves a release start as at the base.
GTK 236 green, clippy clean.

## /simplify again (after round 3; four angles in two agents)
Done:
- `respond_now` (older chooser tests) clicks the response's button too, as `answer` does: one way to answer a dialog, one response each.
- `the_data_buttons_wait_for_a_running_job` uses `log_host`, `add_session`, `answer` and `stored_count` (its own `Session` literal and count reads went).
- `startup`'s display setup (icon path, stylesheet) runs once per process (`std::sync::Once`): a real start runs once anyway; tests started about 20 apps and stacked 20 identical style providers.
Skipped:
- The guided `Session` literal: as above (one caller).
- `#[must_use]` on `pump_until` for the older callers: as above (outside this change).
- The haptic probe per started test app: read-only, unjoined, no wait; blocking it would need another test-only branch in `startup`.
- A per-process `data_dir` for tests: a fixed folder doesn't pile up folders on the RAM tmpfs; two runs at once on this laptop don't happen (one heavy step at a time).
- Both the `cfg(test)` `data_dir` and `startup`'s guard stay: they do different jobs (off the user's files; keep the seeded database).
GTK 236 green, clippy clean.

## Hand-over
- GTK 236 green (was 235: +1 for the started app's database); clippy `-p meditate -p meditate-core --all-targets` clean; check-specs green. Core and Android untouched (no diff), so their suites were not run again (16b1 hand-over: core 1733 + 18).
- Non-test lines: +19 (the `export_dialog`, `import_path`, `about_dialog` lifts, `startup`'s test guard and once-per-process display setup, `read_clock_format`'s early return, `data_dir`'s `cfg` attribute); test code is longer, as widget tests are.
- No hardware check: nothing a user sees changes (refactor package: commits after the simulated tests and Janek's go on the message).
- Proposed commit message:

```
gtk: widget tests instead of source greps (P16 part b2)

The Log, Stats, label and Preferences tests drive the real widgets in a
window that is never shown and check what is shown and stored, instead
of looking for code text that every refactor broke. The test host now
starts its app (a seeded database is kept, data in a folder of the
tests' own), so messages and page re-reads are real tests too. The
three window tests that need a shown window stay greps.

Nothing a user sees changes.
```
