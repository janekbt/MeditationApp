# Tasks: local-folder-run

Base: 9121724 (core, gtk, android: the Local Folder job in core). Suites: green on this exact code before its commit (core 1615 + integration, GTK 203, Android 308; clippy clean), not rerun. Whole-app non-test lines at base: 58,539.

## Loop
- [x] 0 Skills loaded, and again after every /compact: `/ponytail ultra`; `slint:slint` (ui.rs)
- [x] 1 Understand (2026-11-28): #535 and #537, #536 dropped; said back, Janek "passt"; three small #537 parts struck ("Streichen")
- Pre-build questions (fresh agent, 2026-11-28), six, all my calls:
  1. A walk of a folder no longer chosen: its save failing is logged quietly (as `finish_read` does for reads nobody waits for) and `walk_finished` returns `Ok(true)`; `Err` only for the chosen folder's own save.
  2. `walk_finished` ends the walk and records the failure in `run` before any `Err`; a failed read of the chosen folder counts as no folder chosen (no success, no walk), as today.
  3. `run.tapped` is set by `begin_scan` at the tap, as today, so any failed save during a tapped refresh still blocks "Folder refreshed"; `Walk.tapped` only drives the retry.
  4. The carried tap stays in `next_tapped`: `settle` and `write_failed` leave it, the next `begin_scan` uses it up, `folder_chosen` clears it.
  5. The `!job.retry` peeks in `another_folder_drops_the_old_folders_reads` and `a_walk_whose_folder_cant_be_read_back_reports_no_success` become behaviour checks (a failed file isn't read again by the next untapped walk); noted here when changed.
  6. Superseded by Janek (2026-11-28): no name check and no fallback; a remembered document that can't be opened is a missing file, said with a Refresh button. The cache is per tree and replaced whole when a walk ends.
- [x] 2 Propose (approved 2026-11-28, Janek: "go"; after: no search when a file is gone, the id stored, walks only on request, one quiet walk after the update)
- [x] 3 Build (2026-11-28: core 1620 + integration, GTK 204, Android 310 green; clippy GTK+core all-targets, CI clippy and Android target `-D warnings` clean; check-specs green; non-test lines 58,539 -> 58,595, +56; the Kotlin part (2.4) waits for the emulator run in step 6)
- [x] 4 Review (our reviewers and `/code-review`): five rounds (below); round 5 minor-only, fixed without a sixth; then `/simplify` (below)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: #535 and #537 done, #536 dropped (Janek), three hardware lines; ARCHITECTURE: `doc_id`; OPEN-ISSUES: nothing listed for these)
- [x] 6 Verify and hand over (2026-11-28): core 1623 + integration, GTK 204, Android 310 green; clippy GTK+core all-targets, CI clippy and Android target `-D warnings` clean; check-specs green; the .po files check clean (header warnings as before); non-test lines 58,539 -> 58,740, +201; simulated runs below; hardware-only checks in REFACTORING.md
- [x] 7 Ship (2026-11-28: Janek "go"; specs merged, archived, check-specs green)

## Review Focus
- Every test of the job keeps its meaning: a test whose expected value changes must say why in this file (none expected; percent stays done / (done + wanted) with re-queued files leaving `done`).
- A tap during a walk, a tap during the old folder's walk after a new folder was chosen, a walk that can't start: the same reports as today (the existing tests).
- A scan save that fails with a tap waiting: "Save failed", no immediate walk, the next walk retries (the one decided change).
- The stored document id: a file renamed, moved or deleted since the walk (missing, with Refresh); a row from the last release without an id (missing until the walk at the first start); a database opened by the last release after this one wrote ids (the column is ignored).
- The Refresh button while a walk runs (a tap during a walk, as on the page); while another notice with Undo shows (the new notice replaces it, its Undo committed as today).
- An old database: no schema change.

## Build notes
- Every new test failed first for the right reason (a stub). `a_database_from_the_last_release_gains_the_document_id` passed at once, because the column was already added: without the `ADDED_COLUMNS` entry it fails (checked).
- 1.3: case A first carried a walk's tap to the next walk "to mirror `retry`"; `another_folder_drops_the_old_folders_reads` failed on it, because `folder_chosen` cleared `retry` before, so the line went. The mutation check on `next_tapped = false` in case A makes `a_walk_whose_folder_cant_be_read_back_reports_no_success` fail (checked).
- Tests changed on purpose: the five `RefreshProgress` tests now drive the job (same names, same claims). `another_folder_drops_the_old_folders_reads` peeks at `next_tapped` instead of `retry` (the same decision, renamed). `a_walk_whose_folder_cant_be_read_back_reports_no_success` checks the behaviour now: a failed file isn't retried by the next untapped walk. `a_scan_drop_becomes_the_folder_files` feeds lines with a document id (a line without one is skipped now). `a_guided_file_that_will_not_play_starts_no_session` (a source-text test) names the new `play` signature.
- (my call) The start-up id check that can't read the database walks once anyway: one quiet walk too many costs nothing, a missed one says "not found".

## Review round 1 (2026-11-28: two reviewers, data and completeness, and `/code-review`)
Fixed:
- A. All three: Start used the document id copied into the pick, so a file remembered over the update (or picked before a walk changed its id) said "not found" forever. `LocalRef` holds no id now; the phone's Start reads the row's id when it starts. Source check in `a_guided_file_that_will_not_play_starts_no_session`; the remembered file over the update is an emulator check in step 6.
- B. Data reviewer and `/code-review`: with walks only on request, a refresh the app was closed in left files hidden with nothing said. Janek chose "Still weiterlesen": `LocalFolderJob::at_start` (core) reads the lengths still missing at start without a walk, and walks on the phone when ids are missing; any failure to tell walks. Both apps call it once. `a_refresh_the_app_was_closed_in_goes_on_at_the_next_start`; spec delta updated (also: the walk after the update says no "Folder refreshed", but reports unreadable files). This also moves the start-up decision out of the Android shell (`/code-review`'s nit).
- C. `/code-review` and data reviewer: a failed scan save was silent when the chosen folder couldn't be read either. Err unless another folder is known to be chosen. `a_scan_save_that_fails_says_so_when_the_folder_cant_be_read`.
- D. `/code-review`: comparing whole `Unread` made a new document id a new version (a second read, a failed file retried untapped). `same_version` (size and date) is back. `a_new_document_id_is_the_same_version`.
- E. `/code-review`: the GTK toast's long title could squeeze "Aktualisieren" into "Aktuali..."; its width is capped as Undo's is.
- F. Data reviewer: `document()` took any exception (access revoked) as missing; now only no row, `FileNotFoundException` or `IllegalArgumentException` are missing, anything else is a failed open.
- G. Completeness reviewer: the two missing-file tests stopped short of their THEN. A source check that GTK's Start checks before the player and returns with the message, and one that Android maps Missing to the message with Refresh.
- H. Both reviewers: the migration test now builds the v26.11.1 table (v26.11.0 plus `star_key`) with a length, plays and a star, and asserts all are kept.
Rejected or set aside:
- `/code-review`: a walk stuck if the database is missing at its end. The database is set once at start and never taken away in either app (both reviewers checked); a poisoned lock means every write fails already.
- `/code-review`: on Linux an unplugged drive says "File not found" at Start, not "folder not reachable"; the phone does the same for a revoked tree. Refresh on the message walks and shows the page's "not reachable" banner. Shown to Janek.
- Data reviewer 7: the tap carried after a failed scan save rarely matters now that walks only run on request; it is the approved behaviour and costs nothing.
- Completeness reviewer: design.md claimed more than the code for `FileNotFoundException`; design.md reworded (F).

## Review round 2 (2026-11-28: fix reviewer and `/code-review`)
Fixed:
- I. Both: Refresh on the "not found" message said nothing when the folder couldn't be reached (the banner is on a page that isn't open). Janek: "Meldung 'Ordner nicht erreichbar'". `ScanReport::Unreachable` for a tapped walk that found the folder unreachable or couldn't start, unless a later walk reached it; both apps show the existing "Folder not reachable" (no new strings). `an_unreachable_folder_reports_no_refresh` and `the_job_reports_no_refresh_for_an_unreachable_folder_or_a_failed_write` now expect it (claims changed on purpose); spec delta's MODIFIED requirement updated.
- J. `/code-review`: going on at every start re-read broken files (a message each launch) and called an unreachable folder "couldn't be read". Janek: "Nur wenn abgebrochen". The `sync_state` key `local_guided_refresh_open` (local, no failure stored) marks a refresh with lengths left; `walk_finished` sets or clears it, the last wanted read clears it, `at_start` goes on only with it; a chosen folder with no rows at all (closed during its first walk) is walked. Test rewritten.
- K. Fix reviewer: a save that worked but whose chosen folder couldn't be read back was silent: Err now.
- L. Fix reviewer: a scan's end report could take away a recovery Undo on the phone; reports go through `show_notice_when_free`.
- M. Fix reviewer: a file moved out of the tree on a provider that keeps ids threw `SecurityException` ("Couldn't start playback"); any thrown query is missing now, and Refresh tells the truth (I). `/code-review`: a null cursor is the provider failing, so a failed open.
- N. `/code-review`: a database error at the phone's Start showed as a missing file; it goes through `local_save` now and starts nothing.
- O. `/code-review`: Review Focus named the removed walk on entering Guided.
Set aside:
- Fix reviewer 2: Start during the one quiet walk after the update says "not found" (Janek: "So lassen").
- `/code-review`: the old folder's failed save only logged. Its rows show nowhere but as not-found stars, which they are anyway; the new folder's walk must follow, which an Err would stop.
- `/code-review`: GTK's existence check stats on the main thread; playbin's `canonicalize` at Start did that already.

## Review round 3 (2026-11-28: fix reviewer and `/code-review`)
Fixed:
- P. Fix reviewer: an empty folder (or one with only PDFs) was walked at every start. Choosing a folder marks its refresh open; `at_start` walks only with the mark.
- Q. Fix reviewer: a walk that couldn't start from a tap on the phone settled nowhere: `LOCAL_DIRTY` makes the next tick settle and say "Folder not reachable".
- R. Fix reviewer: "Unreadable" hid "Folder not reachable"; the folder is reported first. `a_walk_that_cant_start_keeps_the_reads_running` expects it now (claim changed on purpose).
- S. `/code-review`: closing the app during a later walk wasn't picked up, and an unreachable folder at start was "couldn't be read" and then counted as done; a failed mark write showed "Save failed" for a stored walk; Linux never picked up what 26.11.1 left unread; the read-on path overwrote a running walk. Janek: "Ja, still neu durchsuchen". One rule: `start_walk` marks the refresh open before it begins, a reachable walk with nothing left or the last wanted read clears it (a failed clear only logs: it costs one quiet walk), an unreachable walk keeps it; `walk_at_start` walks once when the mark names the chosen folder or is absent (the last release). `AtStart`, the read-on path and `local_folder_lacks_ids` are gone. Tests rewritten: `a_refresh_the_app_was_closed_in_goes_on_at_the_next_start`, `a_folder_scanned_by_the_last_release_is_walked_once` (moved to local_folder.rs).
- Fix reviewer 4 and 5: design.md, proposal.md and ARCHITECTURE.md (the new key) say what the code does.

## Review round 4 (2026-11-28: fix reviewer and `/code-review`)
Fixed:
- T. Fix reviewer: the last length read cleared the mark although the tapped walk before it couldn't start, or although that length's save failed, so a file stayed hidden with nothing walking again. The mark clears only once the refresh reached the folder and stored every wanted length (`ended()`: nothing wanted, reachable, no wanted read dropped since the walk began). Two asserts in `a_refresh_the_app_was_closed_in_goes_on_at_the_next_start`.
- U. `/code-review`: a walk whose scan couldn't be saved, with older reads still running, let those reads clear the mark. `ended()` asks for the last walk stored and reachable (`walked`), not only reachable; the test now takes every read first (it passed before only because files still waited) and covers a walk that can't start and one that can't be saved.
- V. `/code-review`: a failed read of the row at the phone's Start said "Save failed" and spoiled a running refresh's report; it says "Couldn't start playback" now, without `write_failed`.
- W. `/code-review`: the missing-file toast copied Undo's width cap; both use `db::button_toast`, which the existing source test now checks.
- Fix reviewer 3 and 4, `/code-review` nit: ARCHITECTURE.md, the key's comment and the GTK start comment say what the mark does now.

## Review round 5 (2026-11-28: fix reviewer and `/code-review`, the last of five)
Fixed (minor; no further round, as the rule says for a minor-only round):
- X. Fix reviewer: a read dropped during a walk kept the mark although the walk asked for the file again and read it, so the next start walked (and re-read a broken file). A stored scan resets `dropped`. One assert in `a_refresh_the_app_was_closed_in_goes_on_at_the_next_start`.
- Z. `/code-review`: a "Save failed" of the quiet walk at start replaced a recovered session's Undo snackbar; `local_save` posts it through `show_notice_when_free`. `/code-review`'s other two nits: the `dropped` reset is X; proposal.md and tasks.md 1.3/1.6 now describe the code.
- Y. Fix reviewer: W and V had no test pinning them: the source tests now check that both toasts use `button_toast`, and that a failed row read at the phone's Start says playback failed without `local_save` or `write_failed`.

## /simplify (2026-11-28, four agents: reuse, simplification, efficiency, altitude)
Applied:
- `walked` and `dropped` were one fact: one `clean` flag. Two guards implied by `ended()` went (`walk.is_none()` in `finish_read`, `c == root` in `walk_finished`). `begin_scan` is private: the apps only call `start_walk`, which marks the refresh open.
- `start_walk` writes the mark only when no walk runs (a running walk marked it).
- Kotlin `readLengths` builds the document's uri without a query first: a gone document fails the probe anyway (the check stays at Start, where it tells missing from failed).
- `local_refresh_open_from_db` reads through `read_kv_opt` (new, `read_kv` builds on it) instead of its own SQL; the single-use unread query is back inline in `apply_local_scan`; tests share `test_helpers::fail_local_files`; the phone's snackbar Refresh calls `invoke_local_refresh` instead of repeating the page button's body.
Skipped:
- Simplification: `play` back to its old signature with the document id as path: `opening_session` compares the player's path with the pick's, so a cancel on a file change would break.
- Deferred to REFACTORING.md as too big for the end of this change: #538 (one path for a walk that can't run), #539 (the refresh's end in `settle`), #540 (Start lookup, start hook and `scan_done` shape), #541 (shared test helpers), #542 (one snackbar action).

## Simulated runs (2026-11-28)
Linux, in Xephyr, German, folder Bowl.ogg, Gong.ogg, Sleep/Evening bell.ogg and a random-bytes Broken.mp3, the database as the last release leaves it (folder chosen, no mark):
- Start: the folder is walked quietly, three lengths stored, "1 Datei konnte nicht gelesen werden", the mark empty.
- Restart, a new file added outside, switch to Guided, open the Local Folder page: nothing walked, the new file not listed.
- Bowl picked, deleted outside, Start: no session, the toast "Datei im lokalen Ordner nicht gefunden" with "Aktualisieren". At first the button showed "Aktual..." at 360 px: the title cap went from 20 to 14 characters (`button_toast`, Undo too); then it shows in full. Tapping it walks: Bowl missing, the new file read, the broken one tried again and reported.
- The folder renamed away, Start, Aktualisieren: "Ordner nicht erreichbar", the mark kept; the folder back, the next start walks quietly and the mark clears.
Android emulator (API 35, MCP build, German), the same folder through the system picker:
- The pick walks: each row has its document id, three lengths, the mark empty.
- The database set back to the last release's shape (no ids, no mark), restart: walked once quietly, the ids back.
- Bowl started: the session runs (opened by its id).
- Bowl deleted, Start: the snackbar "Datei im lokalen Ordner nicht gefunden" with "Aktualisieren", in full; tapping it walks: Bowl missing, "1 Datei konnte nicht gelesen werden".
Not simulated (on the hardware list): a cloud provider, a revoked tree, Start during the one quiet walk after the update.

The debug APK in the output folder is the x86_64 MCP build: rebuild before any phone install.

## Commit message (proposed)
core, gtk, android: the Local Folder refresh as one run

The Local Folder job in core now holds one walk request and one run
instead of loose flags next to RefreshProgress, and both apps end a
walk with one call (#535). The phone remembers each file's document
id from the walk (a new device-local column, no sync), so a length
read and a play open it directly instead of listing every folder on
the way (#537).

The folder is walked only when a folder is chosen or Refresh is
tapped, and once quietly at start when a refresh didn't end (the app
was closed during it, or the folder couldn't be reached) or the last
release scanned it. A Local Folder file that isn't where the scan saw
it says "File not found in the local folder" at Start, with a Refresh
button, in both apps; a tapped refresh that can't reach the folder
says "Folder not reachable".

REFACTORING #535 and #537; #536 dropped; #538-#542 deferred.

## 1. Core
- [x] 1.1 `the_end_of_a_walk_is_one_call` (new, with a database): `walk_finished` applies the walk to the walked folder, queues its unread files and ends the walk; for a folder no longer chosen it reads nothing and asks for a walk.
- [x] 1.2 `a_scan_save_that_fails_keeps_the_tap_for_the_next_walk` (new): a tap during a walk, the save fails: no walk asked for now, and the next walk retries a failed file.
- [x] 1.3 The job on `Walk`/`Run` (versions by size and date, `same_version` kept since round 1), `busy` from `wanted`, one-pass `take_all`. The `RefreshProgress` tests (`a_tapped_refresh_reports_once_when_done`, `an_unreachable_folder_reports_no_refresh`, `a_failed_write_reports_no_refresh`, `a_failure_with_no_tapped_refresh_is_forgotten`, `the_refresh_percentage_counts_this_runs_files`) are rewritten against the job under the same names; every other job test stays green unchanged but for `job.progress` peeks.
- [x] 1.4 `apply_local_scan` maps with `COLUMNS`/`from_row`; its tests stay green.

## 2. Apps
- [x] 2.1 GTK `scan` and Android `poll_local_folder` call `walk_finished`; GTK and Android suites green.
- [x] 2.2 `a_file_gone_at_the_start_says_it_is_missing` (Android app.rs): `open_failed` with the missing reason gives its own action.
- [x] 2.3 `a_local_file_gone_since_the_scan_is_missing` (GTK guided.rs).
- [x] 1.5 `a_database_from_the_last_release_gains_the_document_id` and `a_scan_stores_each_files_document_id` (local_guided_files.rs): the column is added to an old database; a scan stores and updates the id; a row without one is offered to Android as missing.
- [x] 1.6 `a_folder_scanned_by_the_last_release_is_walked_once` (local_folder.rs since round 3): a database the last release left without the mark walks once at start, then not again.
- [x] 2.0 `the_walk_event_carries_each_files_document_id` (Android app.rs `parse_local_scan`).
- [x] 2.5 Both apps: no walk on entering Guided or opening the page; Android walks once at start when 1.6 says so.
- [x] 2.4 Kotlin opens by the stored id, `resolve` gone; the snackbar Refresh and the GTK toast button. Checked on the emulator and in Xephyr: a scan, the lengths read, a play; then a deleted file started (message with Refresh, tap: the file leaves the list).
