# Tasks: local-folder-job

Base: 5f7aff9 (core, gtk, android: one Guided choice). Suites on it, 2026-11-28: core 1586, Android 301 and GTK 201, all green. Whole-app non-test lines at base: 58,312 (scratchpad `loc.sh`).

## Loop
- [x] 0 Skills loaded, and again after every /compact: `/ponytail ultra`; `slint:slint` (ui.rs, main.slint)
- [x] 1 Understand (2026-11-28): one part; #446 "Start wartet"; widget-while-reading dropped; Janek's model: a file shows only once its length is read ("ja, passt so", with the count message and the once-a-second rebuild)
- Pre-build questions (fresh agent, 2026-11-28): ten questions. Janek's model removed the waiting local pick, which settled 1, 2, 3 and 8. My calls in proposal.md settle 4 to 7 and 10. 9 (Length sort, Starred Files) is settled by the rebuild model: rows are rebuilt anyway, and the Guided screen rebuilds Starred Files on a change as today.
- [x] 2 Propose (approved 2026-11-28, Janek: "go")
- [x] 3 Build (2026-11-28: core 1595 + integration, GTK 203, Android 307 green; clippy GTK+core all-targets, CI clippy and Android-target clippy `-D warnings` clean; non-test lines 58,312 -> 58,411; check-specs: only the living guided spec's `an_unread_length_sorts_last`, which the MODIFIED delta drops at ship)
- [x] 4 Review (our reviewer and `/code-review`): 9 rounds (5, then 3 more Janek allowed, then the post-round-9 guards he let through without a 10th); then `/simplify` (below)
- [x] 5 Specs, docs, list (check-specs green but for the living guided spec's `an_unread_length_sorts_last`, which the MODIFIED delta drops at ship; REFACTORING: P7 ticked, #371/#439/#481/#532 out, #396 updated, #535-#537 deferred, hardware list; OPEN-ISSUES: JJ ticked and removed, #391 out of MM, #534 added to FF)
- [x] 6 Verify and hand over (2026-11-28): core 1615 + integration, GTK 203 and Android 308 green; clippy GTK+core all-targets, CI clippy and Android target `-D warnings` clean; non-test lines 58,312 -> 58,539, +227; the simulated runs are below; hardware-only checks are in REFACTORING.md "Hardware tests after the refactoring"
- [x] 7 Ship (2026-11-28: Janek "go"; specs merged, archived, check-specs green)

## Review Focus
- A database from the last release: no schema change; old rows with a NULL length are queued and hidden until read.
- A remembered Local Folder file at start: restored only with a length (today's rule), so nothing waits.
- A Local Folder pick already shown on Setup, whose file changes on disk and is rescanned: Setup keeps the pick with its old length; the start plays the new file and EOS ends the session (Janek: the old version may fail). No crash, no wait.
- A scan result that arrives after the folder changed twice: only the last chosen folder is walked next, and no lengths are read from the walks before it.
- A length result for a row deleted or replaced since the read began: not stored, by the size and date guard. A missing row writes nothing and says nothing.
- An empty folder, or one with every length read: nothing is queued, and the refresh settles at once with "Folder refreshed" (tapped) or nothing.
- Two Local Folder pages open (top and a subfolder): both are rebuilt on the same once-a-second beat.
- Android, a process recreate: the queue is in Kotlin memory and dies with the process. The widget launch and the pickers stay files.
- Android, an end and an error for the same playback: the first counts, the second is ignored.
- Android, Start tapped twice, or the widget or a media key while "Opening file" shows: the Start handler's own guard ignores it.
- Another language: the GTK plural in nine catalogues; the Android plural and three strings in nine catalogues. "Opening file" fits the start bars at 360 px.

## 1. Core: the job and the views
- [x] 1.1 `a_length_read_for_a_replaced_file_is_not_stored` (#250): `set_local_file_duration(id, size, mtime, secs) -> Result<bool>` with `AND size = ? AND mtime = ?`. `apply_local_scan` returns `Result<Option<Vec<Unread>>>`, where `Unread { id, root, rel_path, size, mtime }` lists the present rows without a length and `None` means unreachable.
- [x] 1.2 `a_file_shows_once_its_length_is_read`, `a_starred_file_being_read_again_is_not_offered`: `folder_view`, `list_view`, `folder_line` and `starred_guided_from_db` (`found`) count only rows with a length; `GuidedPick::from_local` refuses one without. `an_unread_length_sorts_last` goes.
- [x] 1.3 `LocalFolderJob` next to `RefreshProgress` (it owns it):
  - Fields: `scanning: Option<String>`, `unreachable`, the queue (`VecDeque<Unread>` plus a `HashSet` of ids), `reading: HashSet<i64>`, `failed: HashSet<i64>`, and `unreadable: u32` for this scan.
  - Calls: `begin_scan(root, tapped) -> bool`, `scan_done(root, Result<Option<Vec<Unread>>>, chosen: Option<&str>) -> bool` (rescan), `next()` (GTK, one at a time), `take_all()` (Android's batch), `length_done(id, read: Option<bool>)` (stored, dropped, failed), `busy()`, and `settle() -> Option<Report>`, where `Report` is `Refreshed` or `Unreadable(n)`.

  Tests:
  - `a_scan_reads_each_unread_file_once`
  - `a_folder_chosen_during_the_walk_is_walked_next`
  - `a_scan_that_cant_be_saved_reads_no_lengths`
  - `a_failed_file_is_read_again_only_on_a_tapped_refresh`
  - `a_dropped_length_is_read_again`
  - `a_scan_with_unreadable_files_counts_them`
  - the existing `RefreshProgress` tests moved onto the job
- [x] 1.4 `rows_show_only_what_is_there`: `file_parts(file, with_folder) -> FileParts { folder: Option<String>, secs: u32, plays: u32 }`, `counts(folders, files) -> (Option<u32>, Option<u32>)`, and `ListSort::ORDER`.
- [x] 1.5 #532, `a_pick_waits_only_for_an_unread_length` rewritten:
  - `GuidedPick { duration_secs: u32, local: Option<LocalRef { id, folder, root }> }`.
  - The Open File pick being read lives in `GuidedChoice::reading` as `Reading { name, path }`, and Setup shows it through `GuidedChoice::reading_name()`.
  - `waiting_for_length` and `length_read` go, and so do the `unwrap_or(0)` sites at Start and Import (both apps).

## 2. GTK
- [x] 2.1 `many_lengths_rebuild_the_page_once_a_second` (#371): `notify()` after a length read coalesces through a 1 s `timeout_add_local_once` (one pending at a time); scan, sort, toggle and star still rebuild at once. The weak self-rebuild in the toggle and sort handlers goes, and the queue uses the job's set.
- [x] 2.2 `a_closed_local_folder_page_is_freed` (#391): `choose` captures the page weakly.
- [x] 2.3 The scan, `read_lengths`, the pick, the end message (`ngettext("{n} file couldn't be read", "{n} files couldn't be read")`) and the starred local row through core; the thread-locals go, except one `RefCell<LocalFolderJob>`; `on_local_folder_change`'s waiting branch goes.

## 3. Android
- [x] 3.1 `the_event_queue_text_parses_each_kind`:
  - Kotlin `MeditateEvents`: a synchronized list of `kind\tdata` lines, a progress map and a cancel set, with `take()` read through JNI once per tick.
  - `app::parse_events` gives an `Event` enum: `Opened(n)`, `OpenFailed(n, slow)`, `Ended(n)`, `Failed(n)`, `FocusLoss`, `SessionTap(code)`, `ImportResult(uuid, text)`, `Scan(text)`, `Length(id, secs)`.
  - Those drop files go, in Rust and Kotlin, and so does the `lengths` buffer (#443). `MeditateDropFile.file(context, name)` builds the remaining paths.
- [x] 3.2 `app::GuidedPlayer` holds the current number, whether it is opening or playing, and whether it is a preview or a session. It turns an `Event` into an action: start the session, say it failed (with the slow flag), enter Overtime, pause and say it, or ignore. `cancel()` covers a setup change, a preview and the activity stopping. The ui.rs Start handler opens the track and waits; the tick acts on the action.

  Tests:
  - `an_end_from_an_older_playback_is_ignored`
  - `a_track_error_pauses_the_session_and_says_so`
  - `a_session_starts_when_its_track_plays`
  - `a_track_that_cant_open_starts_no_session`
  - `changing_the_setup_while_opening_cancels_it`
- [x] 3.3 Kotlin `MeditateGuided.startAudio(context, path, tree, n)`:
  - It resolves a Local Folder address (`tree` not null) and calls `prepareAsync` on a worker thread (#446).
  - A 30 s timeout releases the player and posts `OpenFailed(n, slow)`.
  - Each listener releases only its own player (#447b) and posts with `n`. An error posts `Failed`, not `Ended` (#447a).
- [x] 3.4 Slint: `guided-opening` disables every Start button and shows "Opening file" on it. New Tr strings in nine languages: "Opening file", "Guided audio stopped playing", "This file took too long to open", and the unreadable plural.
- [x] 3.5 Local Folder on Android through core 1.2 to 1.4: `LocalFolderState`, the pick's read and the row-text copies go, and the widget's starred rows follow `found`.

## 4. Docs
- [x] 4.1 REFACTORING.md:
  - the P7 row ticked
  - #371, #481, #439 and #532 out
  - the #481 widget note goes
  - the hardware list gets the cloud-folder Start and a stream error mid-session on the phone
- [x] 4.2 OPEN-ISSUES.md: batch JJ ticked and its section removed; #391 out of MM.

## Build notes
- TDD: these tests were watched failing first: 1.1, 1.2, 1.3, both GTK tests in 2.1 and 2.2, and the six in 3.1 and 3.2.
  - `rows_show_only_what_is_there` (1.4) was written with its code; a mutation in `counts` made it fail.
  - The "waits for the old read" asserts in `a_dropped_length_is_read_again` came with the `next_read` change (Android needs the read's size and date).
  - 1.5 is a refactor under the rewritten guided-choice tests.
- `GuidedChoice::pick()` is now None while an Open File pick is read, and `reading()` holds that pick; Start and Import use `pick()`.
- Android has no Open File reading state: its picker probes before it hands the file over. So `guided-reading` became `guided-opening`, and "Reading length" and "length not read yet" left the Android strings.
- Session taps are handled before the player events of the same tick, so an old session's tap never reaches one starting that tick. This replaces the `take_tap` at service start.
- `remove_stale_import_files` stays: a phone updated from the last release may still have the old per-run files.
- Widget: a starred file being read again shows "not found", like a missing one, as the widget already did for missing files. The delta was corrected to say so.
- JJ's unnumbered small item (folders differing only in case swap places) is done too: a name tie-break in `folder_view`, test `folders_that_differ_only_in_case_keep_their_order` (watched failing twice before the fix), scenario added to the Folders view requirement.
- #439's small leftovers are done as well: `MeditateDropFile.file`/`write(context, name, text)` and `drop_file::take_line` for the two "take, trim, None if empty" sites. #396's polling item is updated to the six drop files that remain.

## Review round 1 (2026-11-28: our reviewer and `/code-review`)
Fixed:
- F1 A rescan queued a file whose read of the same version runs, so it was read twice (both reviews). `scan_done` skips it; the test is in `a_scan_reads_each_unread_file_once`.
- F2 A failed file that changed on disk was never read again by the page's own scans. `failed` now keeps the size and date; test `a_failed_file_that_changed_is_read_again`.
- F3 Choosing another folder kept the old folder's queue, reads, count and percent (both reviews). `folder_chosen` drops them; test `another_folder_drops_the_old_folders_reads`.
- F4 The RefreshProgress rules were not tested through the job. New test `the_job_reports_no_refresh_for_an_unreachable_folder_or_a_failed_write`; it passed at once, since the job hands them to RefreshProgress.
- F5 Kotlin posted "opened" after `start()`, so an end could come first. It is now posted under the lock, before `start()`.
- F6 A stop, a new start or the timeout released the preparing MediaPlayer from another thread. Now only its worker releases it.
- F7 A failure after "opened" went out (`start()`, `registerReceiver`) posted nothing, then 30 s later the wrong message. The catch now posts `failed` or `open_failed` whenever the playback still counts.
- F8 A 0 s Guided file at Start said nothing (the old notice went in the rewrite), and so did a StartSession with no shape. Both say "Couldn't start playback" again.
- F9 A walk that can't start over JNI said nothing. It now shows as a folder that can't be read (the banner).
- F10 A misplaced `apply` doc comment, the GTK listener comment and `start_guided_from_widget`'s doc.
- F11 No test pinned the cancel on a mode change, a file change or Pause. Source-text asserts added to `changing_the_setup_while_opening_cancels_it`.

Rejected:
- "A sub-second file reads as unreadable on Android" (both reviews). `probeWith` rounds up (`(bestUs + 999_999) / 1_000_000`), so a 0.3 s file gives 1 s. 0 only comes from a failed probe or no audio.
- "The throttle test doesn't check all ten files show". The rebuild is the same `fill_page` the page always ran; the test checks that the final rebuild happens at once.
- "No test that the old walk is stored under the old folder". That is app code that passes `walking()`'s root to `apply_local_scan`; the core test covers the rule.

## Review round 2 (2026-11-28: fix review, our reviewer and `/code-review`)
Fixed:
- G1 A file changed on disk while waiting in the queue was read as its old version, then dropped and hidden. `scan_done` now swaps the queued entry for the new version; asserts added to `a_dropped_length_is_read_again`.
- G2 A walk that can't start over JNI didn't redraw the page that opened it, so no banner showed (both reviews). The folder tap now scans before it draws.
- G3 That failure path kept a tapped refresh's tap, so a later untapped scan said "Folder refreshed" (both reviews). The branch settles at once.
- G4 A call arriving while a track opened was ignored, and the track then played over the call. `GuidedPlayer` turns a focus loss while opening into `Cancel`, and the tick stops the player. Asserts added to `a_track_error_pauses_the_session_and_says_so`; the delta's cancel scenario names the call.
- G5 A tap's retry carried over to a newly chosen folder. `folder_chosen` clears it; assert added to `another_folder_drops_the_old_folders_reads`.
- G6 On Android, a folder pick whose save failed still reset the job and rescanned. It now keeps the old folder, as GTK does.

TDD: the G1 and G5 asserts were watched failing. G4's arm came in the same edit as its assert; without that arm the event maps to Ignore and the assert fails.

## Review round 3 (2026-11-28: fix review, our reviewer and `/code-review`)
Our reviewer: PASS, one minor finding. `/code-review`: three important, three minor, one older bug.

Fixed:
- H1 A focus loss while a track opened cancelled Start silently, also for a short prompt like the Assistant. It now says "Couldn't start playback", as when Android refuses the audio at the tap; delta updated.
- H2 A walk that couldn't start kept a tapped refresh's tap while lengths were still read, so a later untapped scan could say "Folder refreshed". It also threw away a pending unreadable count. Core `walk_failed` drops the tap and no longer settles; test `a_walk_that_cant_start_reports_nothing_later`.
- H3 A file back to the version being read left the newer queued version waiting, so a read was wasted. That entry is now dropped; test `a_file_back_to_the_version_being_read_drops_the_newer_one`.
- H4 The call asserts were in the wrong test (both reviews). They moved into `changing_the_setup_while_opening_cancels_it`, with a source check of the tick's Cancel arm.
- H5 (older bug, tied to this player) A Manage Files preview played on through a call. A focus loss now stops it and its row shows Play; scenario added, assert in `a_track_error_pauses_the_session_and_says_so`.

Rejected:
- "A failed folder-pick save marks a running refresh of the old folder as failed". The user has just seen "Save failed"; the missing "Folder refreshed" after that is no lie. GTK goes through the same `save`.

TDD: both H2/H3 tests were watched failing. The H1 and H5 asserts came with their arms; without them the old mapping returns Ignore and the asserts fail.

## Review round 4 (2026-11-28: fix review, our reviewer and `/code-review`)
Our reviewer: PASS with two minor findings. `/code-review`: one important, three minor.

Fixed:
- I1 A waiting newer version stayed queued when a later scan no longer listed it (the file was deleted or changed back, or the folder couldn't be reached), and was then read and reported "couldn't be read". `scan_done` now rebuilds the queue from the scan's list, which also covers H3 and the G1 swap. The `queued` set is gone, and the queue follows the scan's order. Test `a_waiting_file_the_next_scan_no_longer_asks_for_is_not_read` was watched failing; `a_scan_reads_each_unread_file_once` now expects the scan's order.
- I2 The H2, H3 and I1 behaviours had no scenario. Two scenarios were added to the refresh requirement.
- I3 The preview-call asserts moved to their own test `a_call_stops_a_preview` (both reviews), with a source check that the row shows Play again. The stray blank line is gone.

Rejected:
- "A walk that can't start over JNI shows the unreachable banner, though only the app failed". From the user's side the folder can't be read just then, and refresh tries again. A JNI class-load failure is a broken build, not a state a user can be in.

## Review round 5 (2026-11-28: fix review, our reviewer and `/code-review`), the last of five
Each review found one important problem, so the fixes below have had no review yet.

Fixed:
- J1 (ours) The I1 rebuild dropped a tapped retry still waiting in the queue when an untapped scan ran meanwhile, and the refresh then said "Folder refreshed". A waiting entry with the same version now keeps its place; test `a_retry_waiting_in_the_queue_survives_an_untapped_scan`.
- J2 (`/code-review`) A read already running for a file the next scan no longer lists (deleted, or the folder unreachable) still counted as "couldn't be read". On Android that covers the whole batch. Such reads are marked unwanted, and their failure counts as Dropped; asserts added to `a_waiting_file_the_next_scan_no_longer_asks_for_is_not_read`.
- J3 (both) The percentage kept dropped files, so it never reached the end. `RefreshProgress::keep` prunes them; test `the_percentage_ends_at_the_files_still_read`.
- J4 (`/code-review`) The preview-call source check now looks only at the Cancel arm's `else` branch.

Rejected:
- "A failed scan save keeps the old queue" (`/code-review`). Our reviewer agrees it is right: those files are still unread, and the size and date guard protects their old versions.

All three new tests were watched failing. Core 1602 + 3 new, GTK 203 and Android 308 are green, and clippy GTK+core all-targets is clean.

## Review round 6 (2026-11-28; Janek allowed up to three more rounds: "bis zu 3 weitere Runden")
Both reviews again found sequences where the job reported wrongly. The cause was one: reads and results were matched by id, not by the version of the file. `LocalFolderJob` was rebuilt on one rule: only the result for the version the last scan asked for counts.
- `wanted` holds each file at its version; the queue holds ids; `unwanted` is gone.
- `unreadable` is a set.
- A file queued again leaves `done`.

Fixed:
- K1 (both) A read of a replaced file whose old version failed was counted as "couldn't be read". Test `only_the_version_asked_for_counts`.
- K2 (ours) One file failing twice in a run counted twice. Same test.
- K3 (both) The percentage counted a file as done while its new version still waited. Same test (`percent() == Some(0)`).
- K4 (`/code-review`) A tap during an untapped walk didn't walk again, so "Folder refreshed" came from a walk that began before the tap. `begin_scan` notes it and `scan_done` returns true. Test `a_tap_during_a_walk_walks_again`.
- K5 (`/code-review`) A walk that couldn't start marked every running read as unwanted, so real failures were swallowed. `walk_failed` now only ends the walk. Test `a_walk_that_cant_start_keeps_the_reads_running`.

All three new tests were watched failing.
- `a_waiting_file_the_next_scan_no_longer_asks_for_is_not_read` now expects 0% while 6 reads, because 5 is gone.
- `a_tap_during_a_walk_walks_again` starts the second walk at once, as both apps do.

Core 44 job tests green, GTK 203 green, clippy GTK+core and Android target clean.

## Review round 7 (2026-11-28; the first of the three extra rounds)
Fixed:
- L1 (both; ours rated it critical) An untapped scan during a tapped retry's read dropped that retry, so the refresh said "Folder refreshed" though the file failed again. A read already running for that version keeps its place; test `a_retry_being_read_survives_an_untapped_scan`.
- L2 (`/code-review`) A tap during a walk retried failed files from both walks. The walk that began before the tap no longer uses the retry; test `a_tap_during_a_walk_retries_once`.
- L3 (both) `folder_chosen` forgot running reads, so the same folder chosen again read a file twice. Running reads stay known; their results don't count, because `wanted` is cleared. Test `the_same_folder_again_reads_nothing_twice`.
- L4 (`/code-review`) On Linux a walk again after a tap skipped reading what the first walk queued, so a failed second start left the spinner on. `scan` now reads after any walk.
- L5 (both) A tap during the old folder's walk walked the new folder twice. The early return clears `rewalk`; test `a_tap_during_the_old_folders_walk_walks_the_new_one_once`.
- L6 (`/code-review`) An untapped walk that couldn't start cancelled an earlier tapped refresh's report. `walk_failed` drops only its own walk's tap; test `an_untapped_walk_that_cant_start_keeps_a_tapped_refresh`.
- L7 (`/code-review`) A result no scan asks for any more was still saved, and a failed save of it cancelled the current refresh's report. Both apps check the new `wants` first.
- L8 (ours) `progress.done.remove` had no test. An assert was added to `only_the_version_asked_for_counts`; it passed, since the line is there.

All five new tests were watched failing. Core 49 job tests, GTK 203 and Android 308 green; clippy GTK+core and Android target clean.

## Review round 8 (2026-11-28; the second extra round)
Fixed:
- M1 (ours) `busy()` counted reads whose results no longer count. After a folder change, Android's old batch kept the spinner on, and held back the report, for minutes. `busy()` now counts only wanted reads; test `reads_that_no_longer_count_keep_nothing_busy`.
- M2 (both) A result no scan asks for any more wasn't saved, so the file was read again when its folder came back. Both apps now store it quietly; the size and date guard keeps it right. It doesn't count, and it doesn't call `write_failed`.
- M3 (`/code-review`) A read already running wasn't in the share. It now counts; assert added to `the_same_folder_again_reads_nothing_twice`.
- M4 (`/code-review`) Kotlin's length worker caught only `Exception`. An `Error` ended the batch with ids left in `reading`. It now catches `Throwable` per file and posts one event for each.

Rejected:
- "A failed scan save in the walk before a tap silences the tap's own walk" (both, MINOR). It needs a tap during a walk plus a failed save, and "Save failed" was shown.
- "Linux: a walk again whose DB read of the chosen folder fails leaves the tap set" (`/code-review`, MINOR). It needs a tap during a walk plus a database read error.
- "The `wants` checks in the app glue have no failing test" (`/code-review`). The decision is core's `wants`, which the core tests cover. The glue is the two-branch match that calls it; GTK has no test harness for the read loop.

Both new core asserts were watched failing. Core 50 job tests, GTK 203 and Android 308 green; clippy GTK+core and Android target clean.

## Review round 9 (2026-11-28; the last of the three extra rounds)
Our reviewer: PASS, one minor finding. `/code-review`: two important, one minor, one older bug.

Fixed (after round 9, with no review of their own; all narrow guards like M4):
- N1 (`/code-review`) Kotlin's scan worker caught only `Exception`, so an `Error` left the walk unanswered: the spinner stayed on and every later scan was refused. It now catches `Throwable` and posts "err".
- N2 (`/code-review`) A length outside u32 (a broken header) dropped the whole event and left the read waiting for good. `parse_local_lengths` now maps it to a failed read; asserts added to `a_lengths_drop_gives_each_files_length` and watched failing.
- N3 (`/code-review`) A failed quiet save left no trace. Both apps log it now.
- N4 (ours) A walk whose chosen folder couldn't be read back after the save still said "Folder refreshed" and kept the retry. `scan_done` now counts that as a failed save; test `a_walk_whose_folder_cant_be_read_back_reports_no_success`, watched failing.

Moved: the older bug "an unreadable subfolder hides its files without a word" went to OPEN-ISSUES as #534 (batch FF).

Core 1614 + integration, GTK 203 and Android 308 green; clippy GTK+core and Android target clean.

## /simplify (2026-11-28, four angles)
Applied:
- The length-result handling, written twice and fixed twice in rounds 7 to 9, is now core `LocalFolderJob::finish_read(db, id, secs)` (reuse, simplification and altitude angles); test `a_finished_read_is_stored_by_the_rule`, watched failing.
  - Both apps make one call, and `reading()` and `wants()` are private.
  - Android's dead `(Some(_), None)` arm went with it.
- Android redraws the Local Folder pages at most once a second while lengths come in, as Linux does (efficiency).
- The `OPENING` thread-local went into `GuidedPlayer` (it keeps the path; `opening_session()` returns it).
- The `length` event is parsed inline, and `parse_local_lengths` went (its drop file is gone).
- The extra `set_guided_opening(false)` went.
- `MeditateEvents.setProgress` takes a plain `Int`.
- The 30 s open timeout is removed when the track opens or stops.
- `file_parts` builds the folder label only when it is shown.
- The two starred rows read `duration_secs` directly.

Deferred to REFACTORING.md:
- #535: the job as one run with its own walk request, version keys, and `walk_finished` in core.
- #536: a failed read kept in the database, which changes behaviour, so ask first.
- #537: smaller costs:
  - one transaction per tick's lengths
  - a cached JNI class
  - `next_read` in one pass
  - a count for `busy()`
  - one DB read in GTK's `notify`
  - `Unread` through `from_row`
  - `resolve` by document id

Skipped: none.

Core 1615 + integration, GTK 203 and Android 308 green; clippy GTK+core all-targets, CI clippy and Android target `-D warnings` clean.

## Simulated runs (2026-11-28)
Linux, in Xephyr, with a folder of Bowl.ogg, Tone.wav, Sleep/Evening bell.ogg and a random-bytes Broken.mp3:
- Switching to Guided says "1 file couldn't be read".
- The page shows 3 files, without Broken. Opening it again says nothing. A tapped refresh says it again.
- With Broken replaced by a real MP3 and 15 files added, a tapped refresh shows all 19 files, then "Folder refreshed".
- Picking Bowl shows "Local folder · 0:31". Start runs the session, and Save counts the play (play_count 1 in the database).

Android emulator (API 35, MCP build, Russian), with the same folder chosen through the system picker:
- "Не удалось прочитать 1 файл" ("1 file couldn't be read"). Two files plus Sleep show, without Broken.
- Bowl picked, then Start: the button shows "Открытие файла" ("Opening file") greyed and in full, then the session runs.
- The track's end puts the session into Overtime with "+00:12 и сохранить" ("+00:12 and save"). Save counts the play ("прослушано 1 раз", "played once").
- With Broken fixed, a tapped refresh shows it, then "Папка обновлена" ("Folder refreshed").
- A Manage Files preview played to its end: its row shows Play again.

Not simulated (on the hardware list):
- the cloud-folder Start
- a stream error mid-session
- a call and the earbuds while a track opens
- "Opening file" on the start bars in German and Russian

The debug APK in the output folder is now the x86_64 MCP build: rebuild before any phone install.

## Commit message (proposed)
core, gtk, android: the Local Folder job in core

A Local Folder file shows once its length is read; an unreadable one
is left out and counted at the end of the scan ("2 files couldn't be
read"), and is tried again on a tapped refresh. Core runs the refresh
for both apps (LocalFolderJob): only the result for the version a scan
asked for counts, and a length is stored only for the file it was read
from. Linux redraws the pages at most once a second while lengths come
in and frees a closed page. Android passes its short-lived signals
through an in-memory queue instead of files; each playback has a
number, so an old end or focus loss can't touch a new session, a track
error pauses the session with "Guided audio stopped playing", and
Start opens the file off the UI thread and shows "Opening file" until
the track plays (30 s timeout). Only an Open File pick waits for its
length now (#532).

REFACTORING #371, #439, #481, #532 and batch JJ (#446, #447, #413,
#443, #250) with #391; #534 found, #535-#537 deferred.
