# Tasks: startup

Base: 0d798c11655e27cfd754f75fa6abed9f1b88df0e; suites on it: meditate-core 1674 ok, meditate-android 316 ok, meditate 198 ok (2026-12-04).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back 2026-12-04, Janek "Go"; four decisions in proposal.md)
- [x] 2 Propose (approved: Janek "Go" 2026-12-04)
- [x] 3 Build (core 1681, android 316, gtk 198; clippy CI form, GTK form and Android target clean; hand checks below)
- [x] 4 Review, then `/simplify` (five rounds, redesign after round 4 with Janek's go; /simplify done)
- [x] 5 Specs, docs, list (check-specs green; ARCHITECTURE, ENTITIES, EVENTS; REFACTORING P11 ticked, its items gone, hardware checks added; OPEN-ISSUES #246, #490, #351, #548, #424, #435 and the #490 question gone)
- [x] 6 Verify and hand over (refactor package: hardware checks in REFACTORING.md; Janek "Go" 2026-12-04, the two open points kept as recommended)
- [x] 7 Ship (deltas merged into specs/log and specs/messages, folder archived)

## Review Focus
- An old database (26.11.1 fixture) opens through the new call with its sessions and settings unchanged -> `a_release_database_opens_unchanged` (core `startup.rs`) on the existing fixture.
- The sync worker's own open (`open_for_sync`) must not seed, rescue or sweep -> unchanged; only the apps call `open_for_app`.
- The file check opens a second connection while the app writes: it reads only, with the sync worker's busy timeout; a busy or missing file is logged, not reported as damage -> `the_file_check_finds_a_damaged_page` also checks a missing path gives "no damage".
- A rescued 0 s session is dropped as today -> existing `finalize_session_in_progress` tests stay.
- The heartbeat of the same session after a rescue failure replaces nothing old: same start time means the same session -> `a_new_session_saves_a_kept_one_first` writes the same start twice and checks no extra Log row.
- Android screen rebuild (rotation, theme change) during the damage dialog or the open-failure page: the state lives per process, so the page or dialog shows again after the rebuild -> checked on the emulator (task 3.4).
- The bundled bells: Linux keeps its GResource path, Android extracts first, then core seeds with the path each passes -> `a_first_start_seeds_everything` with a path function.
- Another language: the new texts in nine languages, both apps -> the translation tests.

## 1. Core
- [x] 1.1 (FAIL with the stub: no folder, no seeds; then PASS. `a_release_database_opens_unchanged` passed at once: the open already kept old data, it guards the new path) `a_first_start_seeds_everything`, `a_newer_database_is_refused_untouched`, `a_release_database_opens_unchanged` (core `startup.rs`): `open_for_app(path, bell_path: impl Fn(&str) -> String, sounds_dir, guided_dir) -> Result<Opened, DbOpenFailureKey>`, `Opened { db, recovered: Option<FinalizedSession>, notices: Vec<StartupNotice> }`; creates the parent folder, opens, seeds each step on its own, rescues, sweeps, logs as the apps do today. Expected: FAIL with a stub returning an unseeded db, then PASS.
- [x] 1.2 (FAIL with the stub, then PASS) `a_failed_seed_opens_and_is_tried_again` (core `startup.rs`): a temp trigger that aborts label inserts set up on the file first; `StartupNotice::DefaultsMissing`; reopen without it seeds the labels. Expected: FAIL (stub), then PASS.
- [x] 1.3 (FAIL with the stub, then PASS) `a_failed_rescue_keeps_the_session_for_the_next_start` (core `startup.rs`): trigger aborting session inserts; `StartupNotice::RecoveryFailed`, the snapshot still there; reopen gives `recovered`. Expected: FAIL, then PASS.
- [x] 1.4 (FAIL: the kept session was overwritten; then PASS. Start paths: the Done screen's row is the only other kept row; saving it on a new start is the agreed rule) `a_new_session_saves_a_kept_one_first` (core `session_in_progress.rs`): `set_session_in_progress` with a different start time than the kept row saves the kept one as a session in the same transaction first. Expected: FAIL, then PASS.
- [x] 1.5 (FAIL with the stub `true`, then PASS; a page overwritten with 0xA5 reads as corrupt) `the_file_check_finds_a_damaged_page` (core `startup.rs`): `integrity_ok(path) -> bool` on its own read connection; a copy with one middle page overwritten gives false, the healthy one and a missing path true. `Database::check_integrity` goes. Expected: FAIL (stub true), then PASS.
- [x] 1.6 (whole core suite green, migration tests included) #228 refactor, no behaviour: the open's pragmas in one batch (foreign_keys first), `add_missing_columns` reads each table's columns once. Proof: the whole core suite, the migration tests included.

## 2. Linux
- [x] 2.1 (`template_contains_every_translatable_string` FAIL until update-translations, then PASS with nine languages; laptop, German, scratch data: "Die Sitzung von vor dem Absturz ..." with a trigger blocking session inserts; next start without it: "10-Min.-Sitzung wiederhergestellt" with Undo, then "Einige Standardwerte ..." queued behind it) `application.rs` startup calls `open_for_app` (bell paths from the GResource), parks `recovered` and `notices` for activate, which shows them as 8 s toasts; `db::open` in gtk goes. Proof: `every_language_translates_every_text` FAIL until the nine `po/*.po` have the new texts (through `build-aux/update-translations.sh`), then PASS; `msgfmt --check`.
- [x] 2.2 (laptop, a copy with page 28 overwritten: "Datenbank beschädigt" after the window, Exportieren opens "Sitzungen exportieren", cancelled) After the window shows, `integrity_ok` runs in `gio::spawn_blocking`; damage opens an `AdwAlertDialog` "Database damaged" with Close and Export (the preferences' export file dialog). By hand with a damaged copy (scratch `XDG_DATA_HOME`).
- [x] 2.3 (log: haptic probe line after db.open, window first; warm-up guarded by a first-map flag) #336: the haptic probe runs on a thread started in startup, joined on the first `has_haptic()`; the map warm-up of Stats and Log, and the help overlay, run on the first map only. Proof: the gtk suite; start time by hand (log timestamps before and after).

## 3. Android
- [x] 3.1 (`ui_text_is_translated_whole` FAIL with the Russian "Quit" emptied, PASS restored; Android-target clippy clean) `open_database` calls `open_for_app` (bells extracted by `sounds.rs` first, then their paths), once per process: `DATABASE: OnceLock<Result<Mutex<Database>, DbOpenFailureKey>>`; `RECOVERED_SESSION` goes, `open_database` returns the rescued session and notices to `build_ui`. Proof: `ui_text_is_translated_whole` FAIL until the nine po files have the new texts, then PASS; `msgfmt --check`; Android-target clippy clean.
- [x] 3.2 (emulator, Russian, `user_version` 999: "База данных новее, чем приложение", versions 999 and 1, Выход closes to the launcher; no sync attempt logged) `main.slint`: a full open-failure page (declared last), titles and bodies by `DbOpenFailureKey`, Quit finishes the activity (JNI `finish`). Emulator: `user_version` raised with run-as sqlite3, page shows; Quit closes.
- [x] 3.3 (emulator, a copy with one page overwritten: the dialog and the defaults notice in full in Russian; Экспортировать opens the system save dialog; the dialog stays after a rotation, see 3.6) The damage dialog (a `Modal`, Export runs the existing export, Close), after `integrity_ok` on a thread, result back through `slint::invoke_from_event_loop`; the notices as 8 s snackbars. Emulator with a damaged copy.
- [x] 3.4 (emulator: two rotations, one "db.open ok" in the log) #419: Setup loads once for the remembered mode (the first load is skipped when the remembered mode's `select_mode` follows, which loads it; one `select_mode` instead of two). Emulator: rotate during the dialog and the page; diag log shows one "db.open ok" per process; a remembered Box Breath opens on Box Breath.
- [x] 3.5 (emulator: the Timer streak line before any visit; Stats and Log filled on the first tap of their tab) #419 rest: at startup only the Setup streak line is computed; the Log feed and Stats are built on the first visit of their tab (a `nav-page` change), and refreshed as today after that. Emulator: open Log and Stats after start, both show the same as before; a session saved before the first visit shows in both.
- [x] 3.6 Found on the emulator: a rotation while the damage dialog is open lost it (the check runs once per process). The result is kept until Close, Export or Back (`DB_DAMAGE_UNSEEN`); checked by rotating with the dialog open.


## Review round 1 (reviewer + /code-review)
Fixed:
- R1.1 (reviewer 1, code-review 1) Discard or a 0 s end deleted a session kept from a crash: `clear_session_in_progress(start_iso)` deletes only its own session's row; GTK passes the start it zeroes, Android the started session's (a hold with no started session clears nothing). Test `a_discard_leaves_a_kept_session` (FAIL with the old delete, PASS).
- R1.2 (reviewer 2, code-review 3) A rebuild while the file check ran lost the dialog: the thread answers on the current window (`NOTICE_WINDOW`, set by every `build_ui`). Emulator: the dialog shows on start.
- R1.3 (code-review 2) The damage dialog replaced an open dialog: Rust sets `db-damage-pending`; Slint opens it once no modal is open (`show-db-damage` on `changed modal`). Close, Export and Back clear it. Emulator: shows, Close closes for good.
- R1.4 (reviewer 3, code-review 4) A kept session saved by the next session's first snapshot: `set_session_in_progress` returns true then; Android marks Log and Stats for the tick (GTK refreshes through `with_db` already). No notice: the proposal's "tries again" covers it (my call).
- R1.5 (reviewer 4) The streak read before the first Stats visit goes through `stats_read` again, so a failure is logged.
- R1.6 (reviewer 5) `a_first_start_seeds_everything` asserts the four box-breath phases.
- R1.7 (reviewer 6) OPEN-ISSUES #547 moved below #534's trailing bullet.
- R1.8 (reviewer "Missing", code-review 6) Android's open-failure page, Other: the body points at Diagnostics, and a Diagnostics button opens the log page (the failure page steps aside while it is open). New text in nine languages. Emulator: random bytes as the database, the page, Диагностика shows "file is not a database".
- R1.9 (code-review 5) First visit: `nav_changed` already reloads Log and Stats; it now sets `log-seen`/`stats-seen` itself (replaced in /simplify by a tab gate), and the Slint `first-visit` callback and `changed nav-page` are gone (no empty frame).

Set aside:
- code-review 1, first half: when the kept session can't be saved, the next session's snapshot fails too (no crash protection for it, only logged). Overwriting the kept row would lose a session for sure; the heartbeat failure only reaching the log is the open OPEN-ISSUES #323. Kept as the agreed rule.
- code-review 7: the GTK streak and Setup on a re-map. A new day reloads through the 2 s day watch (it runs while unmapped), a sync through `data_changed`; the re-map refresh was a repeat.
- code-review 8: the GTK window reads `has_haptic()` while it is built, so the join can still wait. #336's fix is exactly "a thread joined before the UI reads it": the probe now overlaps the open, CSS and actions; feedbackd answers in under 50 ms normally.

## Review round 2 (fix reviewer + /code-review)
Fixed:
- R2.1 (reviewer 1) The failure page hid itself under Diagnostics (hard rule: never hide the covered element): it is declared just before the Diagnostics page instead, which covers it by order. Emulator: Diagnostics opens over it, Back returns to it.
- R2.2 (reviewer 2, code-review 2) A time zone change mid-session gives the same session another start text, so its own row read as a crash leftover (saved twice) and Discard missed it: the connection remembers the start text it wrote last (`own_snapshot`); that row is never a leftover, and Discard clears it too. Save stays exact (a session started meanwhile keeps its row, `saving_leaves_the_snapshot_of_a_newer_session_alone`). Test `a_new_start_text_of_the_same_session_is_still_its_own` (FAIL before, PASS); the kept-row tests write it as a crashed process would (`kept`).
- R2.3 (reviewer 3) A session start closed the damage dialog for good and it could open over a running session: a start only hides it (`db-damage-pending` false, it shows again after a rebuild or the next start); Back, Close and Export mark it seen; it never opens over the running page (`show-db-damage` also on `changed running-page`).
- R2.4 (reviewer 4) Source test for the Log and Stats refresh after the first heartbeat saved a kept session.
- R2.5 (code-review 1) After a failed open, Quit only finished the activity and the process kept the failed result, so a relaunch showed the page without trying again: Quit ends the process. Emulator: Quit, the database put back, launch: "db.open ok".
- R2.6 (code-review 3) A notice queued behind another was dropped on a screen rebuild: `show_notice_when_free` shows on the current window (`NOTICE_WINDOW`, set by every `build_ui`) instead of the one that queued it; this holds for every queued notice.
- R2.7 (code-review 4) German "newer than this app" read as if this build were the newer one: "von einer neueren Version als dieser (Version …)" in both apps.
- R2.8 (code-review 5) The shortcuts window is set up first on the first map, before the warm-up steps.

## Review round 3 (fix reviewer + /code-review)
Fixed:
- R3.1 A screen rebuild in the same process (`android_main` runs again) found the database open and skipped the rescue, so the session the old screen held stayed a snapshot until the next cold start: the rebuild runs `startup::rescue` (its own public step). Test `a_rebuilt_screen_saves_the_session_its_old_screen_held`. Emulator: a session running, app language changed (forces a rebuild): same process, no second "db.open", the session lands in the Log with the Undo notice.
- R3.2 Save and finalize left the remembered start text (`own_snapshot`) behind, so a later leftover with that text could be taken for this run's own: both forget it once their row is gone.
- R3.3 A failed open was cached for the whole process (R2.5 ended the process on Quit to get around it): only a successful open is kept in `DATABASE`, a failed one is tried again by the next `android_main`; the process exit is gone, Quit only finishes the screen.
- R3.4 The damage dialog showed over the running page and a dismissed modal dropped its pending flag: the running page hides it, it returns afterwards; `dismiss_modal` keeps it pending.
- R3.5 Discard forgot the remembered start text before its delete succeeded: it forgets it only after.

Set aside:
- Save after a time zone change mid-session leaves the snapshot (#548): done in the redesign below.
- The rare `internal_data_path` missing case (round 3) still says "Diagnostics shows the details" with nothing in the log (no log directory exists then; never in normal use).

## Review round 4 (fix reviewer + /code-review)
Fixed:
- R4.1 (reviewer 1, important) R3.2 was half done: finalize never forgot the remembered start text. A rebuild whose rescue failed left the old screen's session as this connection's own, so the next session overwrote it (and its Discard deleted it). `finalize_session_in_progress` forgets it on entry: no live screen owns a row it saves. Test `a_rebuilt_screen_whose_rescue_failed_keeps_the_old_session` (FAIL before, PASS).
- R4.2 (reviewer 2) Tests for R3.2 and R3.5: `a_saved_session_is_no_longer_its_own`, `a_failed_discard_keeps_the_session_its_own`; each fails when its line is broken (checked, restored).
- R4.3 (code-review 2) The GTK haptic probe started after the open and the CSS, so the window build still waited for most of it: it starts first thing in `startup` (the diagnostics log is ready from `main`).
- R4.4 (code-review 5) Quit on the failure page did nothing when the JNI `finish` failed: it ends the process then.
- R4.5 (code-review 6) A kept session saved by the hold at a session's end didn't show in an already built Log or Stats: `hold_ended_session` says whether it saved one (test `a_discard_leaves_a_kept_session` extended, FAIL before), and both Android writers go through `snapshot_written`, which marks Log and Stats.
- code-review 1 (pre-existing): the round 3 note on #548 said "only a notice too many"; it is a duplicate session. Fixed by the redesign below.

Rejected:
- reviewer 3: the damage dialog "flashes" over Setup after a widget Guided start that waits for its file. No session starts then, so the not-yet-closed dialog showing on Setup is the intended behaviour; a start that runs at once sets the running page in the same Rust call, before Slint runs the `changed` handlers, so nothing flashes.
- code-review 3: on a rebuild whose rescue fails, the notice says "the session from before the crash". Changing it is new UI text in nine languages for a case that needs a failed write during a screen rebuild; shown to Janek.
- code-review 4: on Linux the damage dialog can open over a running session, Android holds it back. The Linux dialog is a sheet over the window that one click closes, the timer counts on under it; it can only meet a running session when the check takes longer than starting one (a large file on the Librem 5). Shown to Janek.

## Redesign after round 4 (Janek: "Umbauen", 2026-12-04)
Rounds 2, 3 and 4 each found an important gap in one mechanism: the connection remembered the start text it wrote last (`own_snapshot`, R2.2, R3.2, R3.5, R4.1, R4.2), only because a time zone change gave the same session another start text. Lesson: a session's identity must not be computed again from a clock and a zone; fix it once.
- Each app makes the start text once at Start and keeps it with the session (Android `Started::start_iso`, GTK `session_start_iso`); every snapshot, Save and Discard uses it. Tests `a_session_keeps_the_start_text_of_its_start` in `meditate-android/src/app.rs` and `meditate-gtk/src/timer/mod.rs` (both FAIL before, PASS).
- Core tells a kept session from the running one by the start text alone; Discard and Save delete by it exactly. `own_snapshot` and its tests (`a_new_start_text_of_the_same_session_is_still_its_own`, `a_failed_discard_keeps_the_session_its_own`, `a_saved_session_is_no_longer_its_own`) are gone; `a_rebuilt_screen_whose_rescue_failed_keeps_the_old_session` still holds without it.
- Fixes OPEN-ISSUES #548 (a session saved twice after a time zone change), removed from the list; the log delta's time zone scenario names the two app tests.
- Suites: core 1684, android 317, gtk 199; all three clippy forms clean.

## Review round 5 (fix reviewer + /code-review)
Fixed:
- R5.1 (reviewer 1, important) R4.5 was done on Android only: a GTK snapshot that saved a kept session first didn't refresh a built Log or Stats. `write_in_progress_snapshot` sends `data_changed(Refresh::SESSIONS)` on `Ok(true)`.
- R5.2 (reviewer 2) The GTK heartbeat ran on into the Done screen; one firing between Save's write and its return to Setup wrote the saved session's row back, and with the redesign the next Start saved it a second time. `session_ended` stops the heartbeat, as Android's `end_session` does (an ended session never resumes). Test `an_ended_session_stops_its_heartbeat_and_shows_a_saved_kept_one` (FAIL before, PASS).
- code-review 1-3 (nits): ENTITIES.md and EVENTS.md pointed new seeds at `seed_all_non_audio` only, now at the `seeds` steps in `startup::open_for_app`; a test comment still spoke of the connection's own row; the start text's one limit (the same second in a repeated DST hour, with a failed rescue) is a `ponytail:` note in `set_session_in_progress`.

## /simplify (four agents: reuse, simplification, efficiency, altitude)
Done:
- One list of the non-audio seed steps (`db::NON_AUDIO_SEEDS`): `open_for_app` and the tests' `seed_all_non_audio` run the same steps.
- "Defaults missing" is decided in core only: `open_for_app` takes `bell_files_ok` (Android's extraction result, GTK true) and adds the notice once (test `a_failed_seed_opens_and_is_tried_again` extended, FAIL before).
- `add_missing_columns` reads every table's columns in one query.
- `set_session_in_progress` reads only the kept row's start text.
- Core `Session::started(start_iso, ..)` (`from_unix` goes through it): Android's `Started::record` and GTK's Save build the row with it; GTK drops `session_start_time`, its start text alone says whether a session runs, and `save_ended_session` takes the core row.
- Android `snapshot_written` uses `Refresh::SESSIONS`.
- Android `db-failure` is a Slint enum `DbFailure { none, too-new, other }`.
- Android damage flag: one `set_db_damage_pending(DB_DAMAGE_UNSEEN)` before the optional check.
- The file check starts after the first frames: GTK after the first-map warm-up's last step (once per process, no longer on every activation), Android once the event loop runs.
- Android Log and Stats reload only while shown (the nav index), replacing the `log-seen`/`stats-seen` properties; entering a tab reloads it (`nav_changed` sets the index first).
- Android startup loads Setup once, through `select_mode(remembered or Timer)`; the early load block and its guard are gone (source test `setup_values_load_from_one_place` updated).
Skipped: none.
- Suites: core 1684, android 317, gtk 200; all three clippy forms clean.

## Step 5 finds
- #424 and #435 (batch KK) were fixed by this change: a screen rebuild finds the database open and only rescues, so no startup sweep runs under a running sync or import. The behaviour existed once R3.3 landed; source test `startup_clears_what_interrupted_imports_left` extended (fails when the rebuild branch falls through, checked and restored). Both left OPEN-ISSUES.
- Emulator after /simplify (English, meditate-api33): a remembered Guided opens with its Setup after a restart; Log and Stats load when opened, the streak line shows on Timer; the newer-version and the other failure page; the damage dialog with the defaults notice. Laptop: the damage dialog after the first-map warm-up (AT-SPI).
- Non-test code vs base: +203 lines (Slint failure page and damage dialog +76, core startup +90, notices and dialogs in both apps).

## Notes
- Out of scope, found on the emulator: a damaged file floods the diagnostics log with "bells.names failed" (OPEN-ISSUES #547, batch FF).
- `seed_all_non_audio` stays public: the two core integration tests use it.
## Pre-build questions (fresh agent), my calls
- Android startup notices queue behind the recovery snackbar through `show_notice_when_free` (8 s each), so its Undo is not committed by the next notice; Linux toasts queue in the overlay.
- A kept row from this run's own Done screen is saved too when a new session starts (a crash there saves it today). Start paths check: none skips Save or Discard (checked in 1.4).
- Saving the kept row and the new heartbeat share one transaction; when it fails, the existing heartbeat failure path shows, the kept row is never overwritten; no Undo notice for a row saved this way.
- Android: a failed bell extraction adds `DefaultsMissing` in the shell (the next start extracts again).
- The check stays `PRAGMA quick_check` on a read-only connection with the sync worker's busy timeout; only "ok" is healthy; an error is "couldn't run", logged, healthy.
- Android "Database is newer than this app" body: Linux's text without "move the file aside" (a new Android text, nine languages).
- After an open failure Android builds the UI with only the page; `sync_configured()` is false, so no sync opens the refused file; the widget refresh is skipped.
- `open_for_app` calls `take_committed()` before returning, for both apps.
- The source test in `app.rs` that looks for `remove_stale_import_files` inside `open_database` follows the move.

## Hand-over
Refactor package: commits after the simulated tests and Janek's go on this message; hardware checks are in REFACTORING.md. Ship (step 7) merges the deltas into the living specs and archives this folder in the same commit.

Proposed commit message:

    core, android, gtk: one startup for both apps, every startup failure told

    Both apps put their start together themselves and drifted. Core's
    open_for_app now opens, seeds each step on its own, rescues a
    crashed session and sweeps leftover files for both. A failed seed
    opens anyway and says "Some defaults couldn't be created"; a crashed
    session that can't be saved is kept, tried again at the next start
    or saved first by the next session, and the user is told. The file
    check runs at every start beside the app, after the first frames;
    damage opens a dialog that offers the backup export. Android shows
    a page like the Linux error window when the database won't open.

    A session's start text is made once at Start in both apps, so a
    time zone change mid-session no longer saves it twice. Android
    opens the database once per process (a screen rebuild only rescues
    the session the old screen held), loads Setup once and builds Log
    and Stats when shown; Linux probes haptics beside the start and
    warms Stats, Log and the shortcuts window on the first map only.

    REFACTORING #228, #336, #419, #483 (P11 done); OPEN-ISSUES #246,
    #490, #351, #548, #424, #435.

    Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
    Claude-Session: https://claude.ai/code/session_012WGZUPYHL7TurMz6YSFVJs
