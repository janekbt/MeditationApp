# Tasks: android-tick-loop

Base: 6530a45f; suites on it: meditate-core 1690, meditate-android 361, green (2026-12-05, run at the same commit for android-previews-editor's ship).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back, Janek "go" 2026-12-06; #434 two lines, #409 new text)
- [x] 2 Propose (pre-build agent: #406 premise corrected, media key with the Add label, only audio files kept, elide glyph a hardware check; Janek: no file without a length in the widget; go 2026-12-06)
- [x] 3 Build (core 1694, android 369; clippy CI form and Android target clean)
- [x] 4 Review (two rounds: reviewer + `/code-review high` each; round 2 critical/important fixed, `/code-review` round 2 minor and pre-existing only; `/simplify` after it, applied)
- [x] 5 Specs, docs, list (check-specs green; AGENTS.md UI rule; REFACTORING: P13 row, #396, #433 out, three hardware checks; OPEN-ISSUES: FF done, #406, #434 out, #553 into KK, the #434/#452 question narrowed to #452)
- [x] 6 Verify and hand over (core 1694, android 369, gtk local_folder 3; clippy CI form, `-p meditate -p meditate-core --all-targets` and Android target clean; emulator: drop file read on resume and on a cold start, a deleted preset's notice, a widget start, the media line, the two-line note; non-test lines -34 vs base; refactor package: commits after the simulated tests and Janek's go on the message)
- [x] 7 Ship (deltas merged into guided, presets, vibration, log; archived; Janek "go" 2026-12-06)

## Review Focus
- A drop file written while no process runs (picker result after the app was killed, a cold widget tap): read after the launch's resume, not lost; one written while the app runs: read on the next tick after its event; an event whose file is already taken: nothing happens.
- An activity recreate mid-session and idle: the new thread's tick runs, the old thread's timer is dropped with its thread.
- The media control: a new minute, a pause, a Save button appearing (note typed), a language or accent change, the guided name: each reaches the notification; no rebuild between those.
- A widget tap on a library file, on a local file with a length, without one, and gone: listed and starts; listed and starts; not listed; not listed (a tap after it went bad: "File not found").
- The scan: a subfolder `r--` (listable, not enterable), a dangling link, a non-UTF-8 name (never stored, so nothing to keep), a skipped file whose name is the prefix of another file's.
- `vibrateWaveform` throwing inside Kotlin (the JNI call returns None): counts as not buzzed. The session's vibration cues ignore the result, as today.
- The Log note: an empty note, one line, a word longer than the card.
- Strings: one new Android string, nine languages; no GTK strings.

## 1. Tick loop (#396, #406)
- [x] 1.1 `app::Event::Drop` parsed from a "drop" event (no name: any drop reads all six). Files: `src/app.rs`. Proof: `a_drop_event_is_parsed` (new, host).
- [x] 1.2 `MeditateDropFile.write` posts the event after the rename. Files: `kotlin/MeditateDropFile.kt`. Proof: `drop_files_announce_themselves` (new, source: Kotlin can't run on the host).
- [x] 1.3 The tick takes the six drop files in `poll_drop_files`, after each resume (the launch too) and on a drop event; the cold-start widget call in `build_ui` goes (the tick after the launch's resume reads it). The tick no longer skips its frame after a widget start: Slint's `invoke_action_tap` runs and returns, so no borrow is held (my call). Files: `src/ui.rs`, `src/guided.rs`, `src/widget.rs`. Proof: `drop_files_are_read_on_their_event` (new, source).
- [x] 1.4 `poll_import_result` out of the tick. Files: `src/ui.rs`. Proof: existing suite.
- [x] 1.5 `send_media_buttons` builds the payload only when `app::media_key` changed (status line minutes, standing, bar, buttons, note empty, overtime Add label, guided name, accent). Files: `src/ui.rs`, `src/app.rs`. Proof: `the_media_key_changes_once_a_minute` (new, host).
- [x] 1.6 The tick timer in a thread-local. Files: `src/ui.rs`. Proof: `the_tick_timer_is_not_leaked` (new, source).

## 2. Widget taps (#409)
- [x] 2.1 Deleted preset, Guided uuid: a notice (a failed apply already said why in `apply_preset_json`). `show_setup_for_launch` folded into the tap. "This preset no longer exists" in nine languages. Files: `src/ui.rs`, `ui/main.slint` (Tr), `lang/*/meditate-android.po`. Proof: `a_widget_tap_that_cannot_start_says_why`, `the_widget_messages_are_translated` (new, source).
- [x] 2.2 `widget_rows` takes only starred files that can start (`!missing`, which core sets for a file without a length too). A row that went bad after drawing already said "File not found": the tap goes through `select_local_file`, whose `GuidedPick::from_local` refuses it (behaviour existed; OPEN-ISSUES #409's third case was stale). Files: `src/ui.rs`. Proof: `the_widget_lists_only_files_that_can_start` (new).

## 3. Scan (#551)
- [x] 3.1 `walk_folder` names a file it can't look at (not NotFound) in the skipped list without a trailing `/`; only a guided audio name counts (in the job, so Kotlin's rows follow the same rule). Files: core `db/local_guided_files.rs`. Proof: `the_walk_names_a_file_it_cannot_look_at`.
- [x] 3.2 `apply_local_scan` keeps a skipped file by its exact path, a skipped folder by prefix. Proof: `a_file_the_walk_cannot_look_at_keeps_its_place`.
- [x] 3.3 The job counts skipped files with the unread files. Files: core `local_folder.rs`. Proof: `a_file_the_walk_cannot_look_at_is_counted`.
- [x] 3.4 Kotlin's walk writes `\tname` for a row with a name but no id. Files: `kotlin/MeditateLocalFolder.kt`. Proof: `a_scan_drop_names_a_file_without_a_document` (parse, host; the Kotlin line by source).

## 4. Vibration (#552)
- [x] 4.1 `vibrateWaveform` returns Boolean, `kotlin.rs` signature `Z`, `haptics::vibrate_waveform -> bool` (false on an empty envelope too, so `vibrate_pattern`'s own empty check goes), `vibrate_pattern` gives 0 when it didn't buzz. Files: `kotlin/MeditateHaptics.kt`, `src/kotlin.rs`, `src/haptics.rs`, `src/ui.rs`. Proof: `a_preview_that_cannot_play_says_so` (extended), the JNI table test.

## 5. Smaller ones (#433, #434)
- [x] 5.1 Log note: `max-lines: 2` with `overflow: elide`; `truncate_note_for_card` goes; `every_wrapping_text_can_break_a_word` exempts this one Text. Files: `ui/main.slint`, `src/app.rs`. Proof: `a_log_note_shows_two_lines` (new, source: layout).
- [x] 5.2 `tree_folder_name` to core with `percent_decode_str`. Files: core `local_folder.rs`, `src/app.rs`, `src/ui.rs`. Proof: the moved test.
- [x] 5.3 `remove_stale_import_files` and its test go; `month_day_count` with `num_days_in_month`; `local_date` `.single()` (a unix time maps to one local time, so same result, as core); `arc_param` inlined. Already gone since the sweep: `void_tap`/`media_tap` (now `session_tap`) and the stale docs listed. Files: `src/app.rs`, `src/ui.rs`. Proof: existing suite.

## Review round 1 (reviewer + `/code-review high`)
- Fixed: a widget tap's database read that fails no longer says "This preset no longer exists" (`db_read` apart from the find; its own notice says why).
- Fixed: a widget tap that starts nothing (preset gone, Guided link) no longer closes a page or dialog the user has open (`/code-review`, important: Cancel of a Name dialog deletes its converted file). `show_timer_tab` only before a start or on a running session. Delta: presets THEN.
- Fixed: Kotlin names a folder listed without a document id with its `/`, so its files are kept.
- Fixed: the guided delta is MODIFIED "A starred guided file starts from the widget" instead of a second, contradicting requirement; the "lost its length after drawing" case joins its "The tapped file is gone" scenario.
- Fixed: `the_widget_lists_only_files_that_can_start` also pins `missing: !found` and an unfiltered Starred Files (core's `a_starred_file_being_read_again_is_not_offered` covers `found`).
- Fixed: stale "polls / every tick" comments in widget.rs, guided.rs, MeditateDropFile, MeditateWidgetLaunchReceiver, MeditateWidgetProvider, MeditateGuidedPicker, MeditateFilePickerActivity; tasks 1.1 names `Event::Drop` as built.
- Fixed: drop files are also read after every resume (`DROPS_DUE`, set by the Resume event; it replaces the first-tick flag): each drop file comes from a picker or receiver that brings the app back, so a lost "drop" event (a failed events take) strands nothing.
- Fixed: `the_walk_names_a_file_it_cannot_look_at` uses a link to itself (ELOOP), so it tests the branch under root too; checked by breaking the branch: it fails.
- Fixed: AGENTS.md's UI rule says what Janek meant (no "…" from cutting text off) and names the one chosen exception (#434).
- Set aside: Linux `file_type()` failing on a folder names it without `/`. `file_type` comes from the directory entry and fails only where the entry type is unknown and `lstat` fails too; then the folder's files go missing as before this change, nothing lost (stars and plays stay on the rows).
- Checked on the emulator (API 35, 2026-12-06): a five-line note shows two lines ending in "…", no box, the card two lines high. Whether the FP5 font has the glyph stays a hardware check (REFACTORING list).

## Review round 2 (fix reviewer + `/code-review high`)
- Fixed (reviewer, critical): a widget preset that can't be applied (unreadable from a newer release, or not saved) closed what the user had open before saying so. Now applied first; the Timer tab, the mode and the start only after it worked. Test pins the order.
- Fixed (reviewer, important): a widget file gone since drawing (library deleted, local not found or without length) closed open pages first. Now checked first (`GuidedPick::from_local`, as the Starred Files tap); "File not found" leaves the app as the user left it, no switch to Guided. Delta: "The tapped file is gone" THEN.
- Fixed: comments and Review Focus that still said "first tick" now say "after a resume".
- `/code-review` round 2: minor and pre-existing only, so no third round.
  - Fixed: the media key carries `standing`, so a paused stopwatch (no bar) updates even with the same buttons; test extended (failed without it).
  - Pre-existing, to OPEN-ISSUES #553 (KK): a widget tap during a running or unsaved session closes an open Name dialog, and its Cancel deletes the converted file. Before this change too (the old branch closed the overlays the same way); outside the approved scope.
  - Set aside: Linux `file_type()` failing on a folder (see round 1).
  - Set aside: one file counted twice in "N files couldn't be read" if, within one tapped refresh, its length read fails and a second walk then can't look at it. Failed reads are kept by row id, unseen files by name, so dedup needs a lookup for a case that requires two walks and a file going unreadable between them; the count is one too high, nothing else changes.
  - The "…" glyph: emulator showed it; the FP5 check is on the hardware list.

## /simplify (after round 2, four angles)
- Done: `start_guided_from_widget` uses the Starred Files tap's own check (no second lookup, one "File not found"); the Timer tab only once the file is selected and ready (reuse, simplification, altitude).
- Done: the widget tap's decision is `widget::decide_tap` (show the session, a file, preset gone, unreadable, start), unit-tested on the host; the shell maps each to its notice or calls (altitude). Kept in the Android crate, not core: GTK has no widget, and `app.rs`/`widget.rs` is where the phone's testable logic lives.
- Done: `FolderScan::Found` carries the unreadable folders and the files it couldn't look at apart; the SQL needs no trailing-slash test, the count no `ends_with` (altitude). Kotlin still marks a folder with `/` in its line, which `parse_local_scan` splits.
- Done: the media key is a `MediaKey` struct compared by value, no string formatting (simplification, efficiency, altitude).
- Done: `Walk` names its two counts like `Run` (simplification).
- Done: the tests no longer assert that deleted code is absent; the positive assertions pin the new form (simplification).
- Done: a doc comment in guided.rs rewrapped.
- Skipped: one pass over the skipped list (efficiency): moot, the two counts now read two lists.

## Hand-over
- Emulator (API 35, debug APK with MCP, 2026-12-06):
  - A widget launch file dropped while the app was in the background is read on its resume.
  - A deleted preset says "This preset no longer exists" (Russian on the emulator) and starts nothing.
  - A failed apply (a leftover fault trigger in the emulator's database) says "Save failed", starts nothing and leaves the Setup page as it was.
  - On a cold start the dropped preset starts its 15-minute session, and the notification says "15 min left".
  - A five-line note shows two lines ending in "…".
- Hardware-only checks: in REFACTORING.md "Hardware tests after the refactoring" (android-tick-loop, three lines).
- Artifact: meditate-android/android/app/build/outputs/apk/debug/app-debug.apk (emulator build with MCP, not for the phone).

### Proposed commit message
```
android, core: tick loop reads drop files on demand, failures say why (P13 part 3)

The tick read six drop files five times a second, rebuilt the media
control's text every tick and leaked its timer on every recreate.
Drop files are now read after a resume or on Kotlin's "drop" event;
the media payload is built only when what it shows changes; the
tick timer is a thread-local.

A widget tap on a deleted preset or a Guided link says why and
leaves open dialogs alone; the widget lists only files that can
start. A file the folder scan can't look at keeps its place and is
counted (both apps). A pattern preview on a phone without a
vibrator says "Playback failed". The Log note shows two lines, as
on Linux. #433's small ones: the folder name from core's decoder,
chrono's month length, the dead import-file sweep gone.

REFACTORING #396, #433; OPEN-ISSUES #406, #409, #434, #551, #552.
```
