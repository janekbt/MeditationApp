# Tasks: gtk-window-prefs

Base: 24289801; suites on it: meditate-core 1707, meditate-android 370, meditate (GTK) 235, green (2026-12-06, run on this tree before its commit).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Android `ui.rs` lead-in writes)
- [x] 1 Understand (said back; #350 and #363 decided by Janek 2026-12-06)
- [x] 2 Propose (approved: Janek "Go" 2026-12-06; pre-build agent: eight questions, all answered from the code, see "Answered before building")
- [x] 3 Build (core 1707, gtk 238, android 370 green; clippy GTK+core and Android target clean)
- [x] 4 Review (six rounds: five, then a sixth approved by Janek; the last minor-only; /simplify below)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING #333 #337 #338 #359 out, P14 row, hardware lines; OPEN-ISSUES #348 #492 #363 out, #350 rewritten, LL and MM rows)
- [x] 6 Verify and hand over (core 1707, gtk 240, android 370; clippy GTK+core clean, Android target clean after its last change; check-specs green; non-test lines +45 against the base, see hand-over)
- [ ] 7 Ship

## Review Focus
- A value still waiting when the page closes, or when the window is destroyed: saved once, never twice -> 1.1, 1.2.
- A row loaded from the database (populating guard) and a failed save: no write on load; a failed save toasts as today, the row keeps its value -> 1.1, 1.2.
- Another field's write while a number waits: the waiting write repeats the same bell and sends nothing -> 1.2.
- A job running when Preferences closes: the job finishes and its toast goes to the window; the buttons belong to the closed page -> 1.3.
- Delete All or import while a sync holds the database: waits off the main thread, as Save does -> 1.3.
- Pause, Stop, Discard and a page switch while Box Breath's tick is stopped; Resume after a long pause -> 2.1.
- The window active when the session ends (no notification sent): withdrawing nothing is harmless -> 2.2.
- The sync status after Preferences saves an account or a password, after Sync Now, and an "ago" title crossing a minute: still updated by the poll -> 3.1 (title in the comparison).
- Strings: none new or changed.

## Answered before building (my calls)
- A failed delayed save toasts only, as today; the row is not reset (no notify loop).
- Bell page: the snapshot takes each number at once; only `write_back_bell` waits. Another field's write (Kind, Sound, Volume) writes the whole snapshot, so the waiting write that follows changes nothing and sends nothing; no cancel needed. The s/min switch waits like the number (one path; flushed on hide). (Changed while building: fewer lines than cancelling at five call sites.)
- The bell page flushes on its `hidden` (also when a chooser opens on top: an early save is harmless). Preferences flushes first thing in `connect_closed`, before its `data_changed(SETUP)`.
- The pending save holds the app, the value and its row (for the failure toast) until it runs; the window's close and the app's shutdown flush it.
- Box Breath: the tick is added by one stored closure (the `DrawingArea` plus what it captures); the first tick that sees Paused returns `Break` (the last frame stays on screen); `timer-started` adds it again when it isn't running.
- Import: the buttons stay insensitive from the file pick through parse, the "Import the Rest" question and the write; parse runs on `spawn_blocking`, the write on `with_db_blocking` (`ParsedImport` owned, taken once by the alert).
- Export from the app menu runs off the main thread too, with no buttons to disable.
- `write_bluetooth_wake_lead_in_ms(db, ms: u32)` clamps to the lead-in limits; Android keeps its `write_setting` error path.
- "Refresh once": `connect_closed` skips its `data_changed(SETUP)` when a job in this dialog already sent `ALL`.

## 1. Writes once (#363, #359)
- [x] 1.1 Preferences: save on rest (400 ms; flush first in `connect_closed`) for Daily goal and the lead-in Length. Helper `volume_row::Settle`; `preferences_dialog` split from `show_preferences_at` so a test can open it in an unshown window. Proof: `preferences.rs::a_held_number_is_saved_once_it_rests` (FAIL first: ten writes; gtk_test: step goal 20 -> 40 in 20 steps; zero `setting_changed` events before the settle, one after with 40; Length to 1.50 then close: one event 1500).
- [x] 1.2 Bell page Time, Jitter, Step through the same helper, the unit switch too; flush on `hidden`. Proof: `bells.rs::a_held_bell_time_is_saved_once_it_rests` (FAIL first: ten writes; one write with the last number, Setup told once; a pop within 400 ms saves, nothing after).
- [x] 1.3 CSV export, both imports and Delete All via `with_db_blocking` / `spawn_blocking`, buttons insensitive until done, one refresh. Built as async jobs (`save_future`/`open_future`/`choose_future`), one `on_click` wrapper; `write_import` and `open_import_dialog` folded into `import_file`; the app menu's export spawns the same job. Proof: `preferences.rs::the_data_buttons_wait_for_a_running_job` (FAIL first: never insensitive); `data_io.rs::a_partly_unreadable_file_asks_before_importing` follows the new shape.
- [x] 1.4 Core `write_bluetooth_wake_lead_in(db, bool)` and `write_bluetooth_wake_lead_in_secs(db, secs)` (secs: both apps have seconds; `lead_in_ms` clamps); GTK and Android write through them. Proof: `settings_keys.rs::the_lead_in_is_off_and_a_tenth_of_a_second_until_set` extended to write through them.

## 2. Bugs (#348, #492, #350)
- [x] 2.1 Box Breath tick returns `Break` while paused and is added again on `timer-started` (Start and Resume); one `phase_at` per frame, labels set only on change, one pattern cell, one stopwatch target. The draw func reads the phase the tick worked out (`shown`), so no `pattern_cell`; the Resume handler is disconnected when the drawing area goes. Proof: MANUAL on the Librem 5 (changed while building: a test window is never shown, so no frame clock runs on the host; a test of the tick decision alone would restate the code). Suite green.
- [x] 2.2 `withdraw_notification("timer-done")` on the window's `is-active` true (no second call at Start: Start needs the active window; my call while building). Proof: MANUAL (desktop), suite green.
- [x] 2.3 Drop the stale `#[allow(deprecated)]` in `application.rs`; #350 in OPEN-ISSUES rewritten to "waits for libadwaita 1.8". Proof: clippy clean.

## 3. Structure, no visible change (#333, #337, #338, #359)
- [x] 3.1 #333: `refresh_sync_status` keeps the last (state, title) and returns early when equal. Proof: suite green; reviewers.
- [x] 3.2 #337: `MeditateApplication::of(widget)`; `get_app` copies and the six inline downcasts go; `build_card` one window lookup; one `accent_rgb()` (Stats, vibration editor, window), `let _ = area;` gone; one note-editor builder for window and Log (`window::note_editor`; Tab now leaves the Log dialog's note too, as on the running page: named at hand-over). Proof: suite and clippy.
- [x] 3.3 #338: stack prune by a mark; bell ring timer stops while unmapped; Stats `cells_built`, `remove_all()`, heatmap classes, double clamp; Stats icon, `switcher_bar`, toast path, `ObjectSubclassIsExt`, `Display::default()`; pass-throughs (only `locale_week_start_dow` was left); docs. The stack prune keys on a `with-start-bar` class set where the three pages are built. Skipped: `remove_all()` (GtkBox has none, the `first_child` loop stays); the separate `add_toast` path was already gone. Proof: suite and clippy.
- [x] 3.4 #359 rest: one toast mapping for `SyncSettingsError`, keychain read with `map_err`, `ms()` used, one CSV filter, `wire_data_actions` folded, stale tombstones out; import and Delete All refresh once (`refresh_after_job`: marked while Preferences is open, its close refreshes the shown page once; refreshed at once when it closed meanwhile). Proof: suite and clippy; source-grep tests these break are replaced by the tests above, not rewritten.

## Review round 1 (reviewer + /code-review)
All findings held; fixed:
- Lead-in Play read a length still waiting: Play flushes it first.
- A waiting number was lost when the app quit: `Settle::flush_all` from the app's `shutdown`.
- The 2 s status poll waited on the database lock a CSV job holds (window frozen again): the poll reads with `try_with_db` and skips that tick.
- Closing the window mid-job killed the job (rolled back silently): the job holds the app (`app.hold()`), the app-menu export too.
- Back within 400 ms left the Interval Bells list showing the old time (it re-reads on `showing`, before the edit page hides): the list flushes every waiting save before it rebuilds; the edit page flushes on `hiding` (a chooser on top). Test extended: the list row shows the new time.
- A reopened Preferences let a second job start: the busy state and the open dialog's buttons live per thread, so a new dialog opens insensitive while a job runs. Test extended (FAIL checked by breaking it).
- A reader that panicked showed nothing: logged, "Import failed: File error".
- The ring and counters lagged up to 250 ms when shown again: refreshed on map.
- The scenario claimed "the Log is refreshed once", which no test can see on the host: dropped from the THEN (the once-refresh stays, described in 3.4).
- OPEN-ISSUES #350 rewritten (task 2.3); proposal names `write_bluetooth_wake_lead_in_secs`.

## Review round 2 (fix reviewer + /code-review)
- Six round-1 fixes had no test. Added: `volume_row.rs::flush_all_saves_what_waits` (the shutdown flush), `application.rs::a_held_database_is_not_waited_for` (`try_with_db`), Play in `preferences.rs::a_held_number_is_saved_once_it_rests` (FAIL checked by taking the flush out). Left as named checks, no host test can see them: the app hold (MANUAL scenario "The window closed while an import writes"), the reader-panic toast (a file chooser can't be driven), the ring's refresh on map (needs a frame clock), the `shutdown` wiring itself (one line calling the tested `flush_all`).
- A job's outcome after the window closed went to a closed dialog: `tell` sends it as a notification then.
- The damaged-database Export didn't mark the data buttons busy: both callers go through `run_data_job`.

## Review round 2, /code-review (redesign of the job guard)
Findings: an import's question could wait forever on a closed Preferences; other main-thread reads (Log/Stats refresh, the sync icon, close) still waited on the job's lock; the flush at quit showed no failure; the bell copy notice lands on the list; a hung file portal kept every job blocked.
The class (the window usable while a job holds the database) is closed instead of patched: only the database work is a job (`while_busy`): Preferences is insensitive and can't be closed meanwhile, the app is held. File choosers and questions run before it, unguarded. The thread-local button list and `run_data_job` are gone. The damaged-database Export (from a startup alert, no Preferences) keeps the window usable as before this change: reads then wait as they always did there.
- Preferences closed while a file is read: the import is given up before its question.
- The window's `close_request` flushes waiting numbers first, where a failed save still shows; `shutdown` stays the fallback.
- Bell copy notice on the list page after a quick Back: accepted, it is the page in view.
- Test `the_data_buttons_wait_for_a_running_job` holds the database so the job waits (superseded in round 3: see there).

## Review round 3 (fix reviewer + /code-review): Janek chose "lock the window"
Findings: a second job could start while an import read its file, and the first to end unlocked Preferences; closing Preferences during the read dropped a clean import silently; the window could close mid-job and wait on the lock; timers and sync wait on the lock during a job (no worse than the base, where the whole main thread was blocked).
Lessons: moving a long database job off the main thread is only safe when nothing else on the main thread can reach the database or start another job meanwhile; locking only the buttons, then only Preferences, left a door open each time.
Redesign (Janek, 2026-12-06): `while_busy` greys the whole window (`anchor.root()`) for the file read and for the write, and `close_request` refuses while `data_job_running()`. File choosers and questions are modal and sit between the steps, so no second job can start. Gone: the app hold, `tell` (no window can close mid-job), the give-up check. The damaged-database Export is guarded the same way now (its anchor is the window). Pre-existing, left: a panic inside a job poisons the database mutex (on the base the same panic crashed the app).

## Review round 4 (fix reviewer + /code-review)
- A deferred close (added here, then found CRITICAL): it fired after the file read, before the write, so the app could quit mid-import or a failure toast could vanish. Removed: a close during a job is refused, the job and its message end in view, the next close works.
- `BUSY` is a count and a drop guard (`Busy`) releases the window, also when a step panics; the last job to end makes the window sensitive again.
- The close refusal had no test: `the_data_buttons_wait_for_a_running_job` now builds a `MeditateWindow`, runs a step that waits on a channel, and asks `close-request` (an unshown window can't be closed): refused while it runs, allowed after (FAIL checked by dropping the check in `close_request`). The spec's close scenario is a TEST now, not MANUAL.
- Spec text: the window keeps drawing grey; "a hover or a scroll answers" was untrue.
- Accepted, named: a running session can't be paused while a job runs (on the base the whole window was frozen then); Preferences closed while a portal file chooser is open sends the outcome to the page in view (`post_toast` falls back); two jobs on two different windows can't happen (Preferences presents on the main window).

## Review round 5; Janek approved a sixth round (2026-12-06)
Fix reviewer: PASS, three minor. /code-review: the grey window could stick (the last step to end released only its own anchor's window) or not grey at all (an anchor whose dialog had closed); a value still settling waited on the job's lock; a refused close says nothing; a hung read on a network mount could not be closed.
Fixed:
- `Busy` greys `app.main_window()` (the anchor's root as a fallback) once, when the first step starts, keeps it in `GREY`, and releases that window when the last step ends.
- `Busy::new` flushes every settling value first.
- Only writing steps refuse a close (`WRITING`); a file read can be closed, nothing is written yet.
- Refused close stays silent: the window is visibly grey (Janek's choice, no new string).
- Test: the job steps wait on channels, results are taken before a step is released, both windows destroyed; FAIL checked for the flush and for reads counted as writes. Not seen on the host: the main-window lookup (a test app is never registered, so `main_window()` is `None` and the anchor's window is used).
- Comment: the drop guard releases when the step's future is dropped (a panic on the main loop aborts anyway).

## Review round 6
Fix reviewer: PASS, two minor. `flush_all` covers `Settle` values only, not a volume slider's own wait (a slider let go within 400 ms of a confirmed job can still wait on its lock): docs say so, accepted (unlikely, nothing lost). A close deferred by an in-flight session Save that lands while a job writes is refused once: accepted, named (nothing lost, the window is grey).
/code-review: nothing on the main path. Done: `data_job_running` renamed `data_job_writing` (it means a writing step). Accepted and named:
- An export to a target that hangs (a dropped network mount) keeps the window grey and unclosable until the write gives up. On the base the whole window froze then; an export counts as writing because it holds the database lock and a half-written file would vanish unannounced.
- A refused close is silent: Janek's choice (round 5 question), the grey window shows why; the next close after the job works.
- The grey needs a window: with no main window and an anchor outside any window nothing greys (not reachable in the app: Preferences presents on the main window).
- A failing run of `the_data_buttons_wait_for_a_running_job` can leave the step counters set for later tests on the same thread (only after a failure).

## /simplify (after the last review)
Done:
- One flush registry: `Settle` and every volume slider register a flusher, so `flush_all` (close, quit, before a data job) saves a slider's waiting level too (test: `flush_all_saves_what_waits` covers a slider).
- Preferences: `wire_data_actions` and the `Job` type gone; a generic `on_click`, the three imports in one loop; the dialog's close calls `flush_all`.
- Sync status: one `sync_state` read (try, so the click doesn't wait either); the poll builds only the title before comparing, the body after, and stores the pair without clones.
- Box Breath: a pattern of no length installs no tick; three `Cell`s instead of an indexed tuple.
- `withdraw_complete` only when "Meditation Complete" was sent (no D-Bus call per focus change).
- Stats: the future-cell branch first, a `LEVELS` table, no `format!` per cell.
- `MeditateWindow::log_view()` next to `timer_view()`; the window's own app without the `of` round trip; trailing blank line.
Skipped:
- Simpler bell-ring timer without the `ended` reset (simplification 6): plainly wrong; a timer that ended by itself would be removed a second time on unmap, which panics.
- Moving the busy state into the app next to the database lock (altitude 1, 5): the window lock is Janek's decision; it already sits in one place (`Busy`).
- Flushing `Settle` on its row's unmap instead of explicit flushes (altitude 3): Preferences' close refreshes Setup before its rows unmap, and the bells list re-reads before the edit page hides, so the order would break.
- `refresh_after_job` always marking stale (altitude 4): a job that ends after Preferences closed would leave the shown page stale.
- Inlining `while_busy` (simplification 9): it would put guard and await into four `match` heads; no shorter.
- Flushing only the edit page's own `Settle` on the bells list's `showing` (efficiency 5): `hiding` comes after `showing`, as the bells test showed.
- One timer per held + instead of re-arming (efficiency 4) and the export path clone (efficiency 8): cost judged negligible by the finder.
- `stored_password` next to `sync_runner`'s keychain wrapper (reuse 4): the callers need different error types.
- `queue_presets_rebuild`'s own 300 ms timer (reuse 1b) and the bells.rs window lookups outside the diff: outside this change.
- The waiting saves hold their row strongly for up to 400 ms (efficiency 7): needed for the failure toast; the "Answered before building" line saying otherwise is corrected here.

## Hand-over
Refactor package (P14 part 4) with bugs #348, #492, #363: commits after the simulated tests and Janek's go on the message; device checks are in REFACTORING.md "Hardware tests after the refactoring" (gtk-window-prefs lines: Librem 5 Box Breath pause CPU, GNOME notification withdrawn, Librem 5 large import stays drawn and refuses close while writing).

Non-test lines +45 against the base (-86 after the first build): the settle-then-save of #363 (`Settle`, a flush registry that also covers the volume sliders) and the window lock for the jobs moved off the main thread (#359), both grown through six review rounds.

Proposed commit message:

    gtk: window, Preferences and sync status tidied; numbers save once they rest

    P14 part 4 (REFACTORING #333, #337, #338, #359) and OPEN-ISSUES
    #348, #363, #492; #350's stale allow.

    Holding + on Daily goal, the lead-in length or a bell's time writes
    one synced change once the number rests, and at once when the page,
    window or app closes or a data job starts. CSV export, the imports
    and Delete All read and write off the main thread; the window stays
    drawn but grey meanwhile and won't close while it writes. A paused
    Box Breath stops drawing, "Meditation Complete" goes when the window
    is back, and the sync status only touches its widgets on a change.

    One way to the app, the accent and the note editor; Stats, the
    running page and Preferences without their copies; the lead-in is
    written through core in both apps.
