# Tasks: guided-choice

Base: 7909a7d (core, gtk, android: one library-file path); suites on it 2026-11-28: core 1578 + integration, GTK 192, Android 301 green. Whole-app non-test lines at base: 58,243 (scratchpad `loc.sh`).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (ui.rs)
- [x] 1 Understand (said back 2026-11-28, Janek: "passt"; two parts; four decisions answered; #386 checked on Android)
- Pre-build questions (fresh agent, 2026-11-28), all answered from the code, my calls in proposal.md: restore drops the audio only on a name clash; a tap picks an unread local file; `GuidedPick` keeps `Option<u32>` length and the folder root; an Open File probe error clears the pick; the error callback drops the player; GTK restore already checks through core.
- [x] 2 Propose (approved 2026-11-28, Janek: "go")
- [x] 3 Build (2026-11-28: core 1583 + integration, GTK 199, Android 301 green; clippy GTK+core all-targets, CI clippy and Android-target clippy clean; non-test lines 58,243 -> 58,249; check-specs: only the living guided spec's old GTK test name, which the MODIFIED delta replaces at ship)
- [x] 4 Review (our reviewer and `/code-review`): 3 rounds, the last minor only; then `/simplify` (below)
- [x] 5 Specs, docs, list (check-specs green but for the living guided spec's old GTK test name, which the MODIFIED delta replaces at ship; REFACTORING: P7 row, #480/#372/#531 out, #481 notes, #532/#533 deferred, hardware checks added; OPEN-ISSUES: batch II ticked and removed, #493 question out, #447 cross-reference)
- [x] 6 Verify and hand over (2026-11-28: core 1586 + integration, GTK 201, Android 301 green; clippy GTK+core all-targets, CI clippy and Android-target clippy clean; non-test lines 58,243 -> 58,312, +69; simulated runs below; hardware-only checks in REFACTORING.md "Hardware tests after the refactoring")
- [x] 7 Ship (2026-11-28: Janek "go"; specs merged, archived, check-specs green. Round 3's pre-existing "paused session can pick another file" is no bug: Janek: the paused session stays on the running page, which has no way back to Setup; checked, `show_paused_ui` switches the timer view underneath only)

## Review Focus
- An old remembered key (`guided_chosen`) from the last release: same format, restores the same file.
- A remembered Local Folder file after a folder change, a missing file, an unread length: restores nothing (both apps now).
- A synced rename or delete of the chosen file while Setup shows it: follow keeps, refreshes or clears as today.
- An Open File pick replaced by another pick before its probe ends: the late result is dropped (matched by path), never overwrites the newer pick.
- A probe result arriving after the session started from another file: dropped likewise.
- Undo after the offer ended, Undo tapped twice: the audio is removed once; the second tap finds nothing.
- A guided error after the session was stopped, or two errors in a row: one pause, one notice.
- A guided error while the session is already paused: no second pause, the notice still shows.
- Another language: the two new GTK strings in all nine catalogues.
- Lead-in with no answer cached on the very first bell: asked on the spot, as today.

## 1. Core
- [x] 1.1 `a_pick_waits_only_for_an_unread_length`, `a_local_file_that_isnt_found_is_not_picked`: core `GuidedPick` (name, path, length `Option<u32>`, library uuid, local id, folder label, folder root) with `from_library`, `from_local` (refuses missing or other-folder rows), `from_open_file`, `reading_length`, `key`.
- [x] 1.2 `the_choice_follows_rename_delete_and_undo`: `follow`, `select`, `restore`, `remember` (through `remember_guided`, each app calls it when it shows the choice) on top of `follow_selection`; `Follow::Refresh` and `Reselect` merge.
- [x] 1.3 `undo_brings_a_deleted_guided_file_back`, `a_guided_delete_drops_its_audio_when_undo_ends`: a delete returning the row to restore (its `file_path` the local copy), a restore that returns `Result` and removes the audio only on a name clash (other errors keep it for the repeated offer), and a drop for an ended offer.

## 2. Both apps on core
- [x] 2.1 GTK: `GuidedFilePick` goes for `GuidedPick`; `timer/imp.rs` selection, remember, restore (with the found rule) and `local:` keys through core; `local_folder.rs` pick through `from_local`.
- [x] 2.2 Android: `GuidedSel` goes for `GuidedPick` (its `local_root` check through `from_local`); selection, restore and Local Folder pick through core.
- [x] 2.3 Both: guided delete and Undo through 1.3; failure texts as today.

## 3. Linux audio
- [x] 3.1 `the_open_file_probe_runs_off_the_main_thread` (#383): Open File shows the pick with its length being read and probes in `spawn_blocking`; a late result for a pick no longer shown is dropped; a failed probe clears its pick with today's error text.
- [x] 3.2 `a_probe_that_times_out_says_so` (#384): the probe's wait is a parameter (5 s in use); `Async` gives a timeout error with "This file took too long to open"; a guard sets the pipeline to Null on every exit (no test: a drop guard of three lines).
- [x] 3.3 `a_sound_file_whose_size_cant_be_read_is_refused`, `bell_transcode_of_video_only_mp4_is_no_audio_track` (existed already) (#367): the pre-probe goes; a failed `metadata` refuses with "Import failed".
- [x] 3.4 `a_guided_playback_error_reaches_the_session` (#385): `GuidedPlayback` takes an error callback; the timer pauses the session, drops the player and shows "Guided audio stopped playing" once.
- [x] 3.5 `leaving_a_page_stops_its_preview` (#386): `preview_button::stop_when_hidden` on both pages; the editor's button goes through `preview_button_for` (REFACTORING #531 folded in, my call: it was the editor's hand-written copy of the same button, and the stop needs its state).
- [x] 3.6 `closing_preferences_stops_the_test_sound` (#364): the close handler calls `stop_preview()` too.
- [x] 3.7 `the_bell_error_notice_counts_only_when_posted` (#388): `post_in_view` returns whether it posted; the latch is set only then.
- [x] 3.8 `a_bell_uses_the_last_bluetooth_answer` (#389): a cached answer, refreshed by a worker thread at app start and after each lead-in check; asked on the spot only with none.
- [x] 3.9 `build-aux/update-translations.sh`, the nine GTK translations of the two new strings, `cargo test -p meditate i18n::`, `msgfmt --check`.

## 4. Docs and list
- [x] 4.1 REFACTORING: #480 and #372 out, P7 row; OPEN-ISSUES: batch II out (#493 closed by decision); ARCHITECTURE if it names `Follow`; hardware checks into REFACTORING "Hardware tests after the refactoring".

## Notes
- 1.x passed first only for `file_name` dropping the extension: my expected value was wrong, the code kept today's behaviour.
- 3.1 mutation: a synchronous `probe_off_thread` fails `the_open_file_probe_runs_off_the_main_thread`.
- 3.3: the "no audio" scenario's test existed already (`bell_transcode_of_video_only_mp4_is_no_audio_track`).
- 3.6: closing Preferences now stops only the preview slot; it no longer stops a ringing end bell (`stop_current`, its only caller, folded into `stop_all`) (my call: the end bell isn't Preferences' sound). Source test: building Preferences needs the app and its database.
- `undo_delete`'s "other error keeps the audio" has no core test: an in-memory database can't fail that way; both apps' re-offer arms keep their source tests.
- GTK's `undo_of_a_deleted_guided_file_reselects_it` source test went: the rule is core's now (`the_choice_follows_rename_delete_and_undo`); the living spec points there through the MODIFIED delta.

## Review round 1 (2026-11-28: our reviewer and `/code-review`)
Fixed:
- Open File that fails dropped the choice before and its memory (Linux; the phone probes before it picks): core `GuidedChoice::open_file` and `open_file_read` keep the choice it replaced and give it back; `remember` waits while it is read (`a_failed_open_file_keeps_the_choice_before`); the late-result rule moved from GTK into core.
- Start through Space, a media key or the widget while a length is read dismissed the toasts (an Undo's kept audio with them) and started nothing silently: `on_start` stops first with "Reading length" (Linux; on the phone only a Local Folder file is ever read at Start, its Start button waits, and a widget start of one says "Playback failed" as before: with the Local Folder job, P7 part 4, noted in #481).
- The #385 callback and the "other error keeps the audio" rule had no test: `a_failed_guided_track_pauses_and_says_so` (source: the callback needs a running session), `an_undo_that_fails_otherwise_keeps_the_audio` (a trigger fails the insert; mutation `is_err()` fails it).
- A Local Folder tap core refuses closed the page silently (Linux; the phone already said so): "File not found in the local folder", the page stays; the starred-row tap says the same.
- Manage Files Create said nothing while a slow file is read: a "Reading length" toast.
- The Bluetooth answer could be old for the Test and a session's first bell: refreshed also at app start and when Preferences open (tasks said app start).
- Doc comments: `pick_file_for_open`'s back on it and current; Android `local_guided_path`'s back on it.
- Android: the import's pick from the values just stored (no second lock that can fail); `local_guided_dir` is `Option`, so no relative path reaches `drop_deleted`.
- The pattern pages' `stop_when_hidden` calls pinned (`both_pattern_pages_stop_their_preview_when_left`); proposal and task 1.2 said `select` remembers: it doesn't, each app calls `remember`.
- REFACTORING #396's `GuidedSel` line.
Set aside:
- A Local Folder length read that times out still says "Couldn't read audio file": that read is the Local Folder job, P7 part 4 (#481, noted there); the requirement now names Open File and imports.
- `a_probe_that_times_out_says_so` with a zero wait could in theory see a finished preroll: `state(0)` follows `set_state(Paused)` by microseconds while the preroll runs typefind, demux and decoder setup on another thread; a never-prerolling source (a FIFO) would hang the pipeline's shutdown instead.
- The latch's "posted" half: needs a main window, which the tests don't build.
- Headphones disconnected: the next bell may still get the lead-in once (late by its length, noise on the speakers): the same trade-off Janek chose for the other direction; told at hand-over.

## Review round 2 (2026-11-28: fix review and `/code-review`)
Fixed:
- A second Open File while the first was read, then a failure, left the first stuck on "Reading length" and the choice before lost; a choice under a read was not followed (a delete, a Local Folder length, Undo's `cleared`): Open File is now shown only (`GuidedChoice.reading`) while the real choice stays as it is, followed and remembered; a read result applies only to the pick still shown; `waiting_for_length` reads the real choice in both apps (`the_choice_under_an_open_file_read_stays_followed`, `the_choice_follows_rename_delete_and_undo`).
- Manage Files Create: "Reading length" only when the read takes over half a second; a read that ends after the user left Manage Files opens no import dialog.
- Android comments that named `GuidedFilePick` and the old restore tap.
Set aside:
- Two quick Creates open two import dialogs in turn: each is a pick the user made.

## Review round 3 (2026-11-28: fix review and `/code-review`), minor only: fixed, no further round
Fixed:
- A read ending during a session (Open File, then a Timer session started and paused) overwrote the paused time with the idle target: the hero refreshes only on Setup.
- `select` dropping a running read had no test: added to `the_choice_under_an_open_file_read_stays_followed` (mutation: without `self.reading = None` it fails).
- Manage Files Create: a read that ends after the user left the page dropped the pick silently; the import dialog now comes anyway, as before the probe moved off the main thread (the user picked the file).
Set aside:
- The same file opened twice while the first read times out: the first failure takes the second pick (matched by path); a sequence number would fix it, for a case that needs a 5 s timeout and a repeat pick inside it.
- Android without its app folder: a delete says "Delete failed" and a starred tap "not found"; the app folder always exists once the app runs.
- The 500 ms delay of Create's "Reading length": a timing nicety, no test.
- Pre-existing, asked at hand-over: while a Guided session is paused, Setup's Guided section stays usable, so another file picked then is what Save records.

## /simplify (2026-11-28)
Applied: `follow` looks the file up once (`Follow` private); `length_read` returns nothing (no caller read it); GTK `guided_reading` for Start and its gate; the probe's `Shut` guard holds a clone; `gtk_test::pump_until` for the three waiting tests; Android's Manage preview through `guided_file_by_uuid` (`local_guided_path` gone); `take_if`/`is_none_or` replaced for the crate's MSRV 1.75 that clippy checks.
Deferred to REFACTORING: #532 (one waiting state for an unread length, `GuidedPick` as `u32` length, one local field; with #481), #533 (Bluetooth answer from device-change messages; changes #389's decision, ask first).
Skipped: weak refs for the playback callbacks (the playback, dropped on every end, breaks the cycle, as `on_eos` already does); cloning the shown pick per refresh (four short strings); a refresh per bell (the decision says so).

## Simulated runs (2026-11-28)
- Linux (Xephyr, scratch data): a guided file whose audio is broken: Start, the session pauses with "Guided audio stopped playing"; Resume runs on without sound, no second pause. Bowl chosen, app restarted: Bowl comes back in Guided. Manage Files: delete the chosen file: Setup clears, the memory is forgotten, the audio stays during the offer and goes when it ends; delete and Undo at once: the row is back, chosen and remembered again, the audio kept.
- Android (emulator, API 35, MCP build): Bowl chosen, app restarted: Bowl comes back in Guided (core restore). The Manage Files preview plays (its path from core). Delete while it previews: the notice; the offer left to end: row and audio gone, Setup clear. Gong deleted and undone at once: events `guided_file_delete` then `guided_file_insert`, Gong chosen again, audio kept.
- Not run: Open File on Linux (its file dialog goes through the desktop portal, outside the nested display); covered by `the_open_file_probe_runs_off_the_main_thread` and the core Open File tests.
- The debug APK in `meditate-android/android/app/build/outputs/apk/debug/` is now the x86_64 MCP build: rebuild the phone one before a phone install.

Proposed commit message:

    core, gtk, android: one Guided choice

    The Guided file on Setup was kept twice (GTK GuidedFilePick, Android
    GuidedSel), each with its own copy of following a rename or delete,
    remembering the file for the next start, restoring it and picking
    from the Local Folder; the guided delete with Undo was written twice
    too. Both apps now go through core's GuidedPick and GuidedChoice.

    Linux audio (OPEN-ISSUES batch II): Open File and a bell import no
    longer freeze the window while GStreamer reads the file, and a file
    too slow to open says so; guided audio that fails mid-session pauses
    the session and says so; a pattern preview stops when its page goes
    (the editor uses the one preview button now); closing Preferences
    stops the Bluetooth test sound; the bell error notice is used up
    only once shown; the lead-in reads the last Bluetooth answer,
    refreshed off the main thread. #493 is closed by decision: imported
    bells stay as they are.

    Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
