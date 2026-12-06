# Android tick loop (P13 part 3)

## Why
REFACTORING #396 and #433, with the bugs that wait for them: FF (#409, #551, #552) and KK (#406). The phone's tick loop checks six drop files five times a second even when idle, rebuilds the media control's text on every tick, and leaks a running copy of itself on every activity recreate (#406). A widget tap that can't start says nothing (#409); a single file the folder scan can't look at drops out of the lists (#551); a pattern preview on a phone without a vibrator shows Stop in silence (#552).

## What Changes
- Drop files are read once when the screen is built and then only when Kotlin says one was written (a "drop" event on MeditateEvents, posted by `MeditateDropFile.write`). The import-finalize branch becomes `poll_import_result`. The media control's payload is built only when what it shows changed (#396).
- The tick timer lives in a thread-local, like the snapshot timer, instead of `Box::leak` (#406). Checked while planning: each recreate runs `android_main` on a new thread and Slint leaves the old event loop on Destroy, so no second loop ever ticks; the leak is only memory (the closure with the old `AppState`), which the thread-local frees when the old thread ends.
- A widget tap on a deleted preset says "This preset no longer exists"; on one that can't be applied, or a Guided uuid, "This preset can't be read". The widget lists only starred files that can start (found, with a length); a row that can't start any more when tapped says "File not found", as a gone file does (#409).
- A scan that can't look at one file (Linux: `file_type`/`metadata` fail other than NotFound; phone: a row without a document id) keeps that file as it was, when its name is a guided audio file, and counts it in "N files couldn't be read" after a tapped refresh (#551). A dangling link stays "gone".
- `vibrateWaveform` returns whether it buzzed; a pattern preview that didn't says "Playback failed" (#552).
- The Log card note shows at most two lines and elides at the end, like Linux, instead of the hand-cut 120 characters (#433, #434).
- #433 small ones: the folder name from core's percent decoder (moved to core as `local_folder::tree_folder_name`); `remove_stale_import_files` deleted (the import writes no files since local-folder-job); `num_days_in_month`; `local_date` via `.single()`; `arc_param` inlined. `void_tap`/`media_tap` and the stale docs the item lists are already gone.
- Left out: nothing of the package.

## Decisions
- #434: the Log card note shows two lines like Linux, then "…" (Janek, 2026-12-06). The rule is no "…" from text cut off unintentionally; a chosen preview is decided per case.
- #409: a deleted preset says "This preset no longer exists", a new string in nine languages (Janek, 2026-12-06).
- Drop files signalled by an event rather than a flag per action: Kotlin knows when it wrote one, so no Rust caller can forget to set the flag (my call).
- A file without a length must not be in the widget (Janek, 2026-12-06); the rare row that went bad after drawing says "File not found" (my call, Janek: "simple").
- The media key includes the overtime Add label, so the notification's Add button keeps counting by the second in overtime as today; outside overtime the payload is built once a minute or on a change (my call).
- Only a skipped name with a guided audio extension is kept and counted, so an unreadable `cover.jpg` never reports (my call).
- Whether the phone draws the elide's "…" or a box is a hardware check for the list after the refactoring (my call).
- Leftover import files of an older release stay; they are a few bytes and only after an interrupted import (my call).

## Capabilities
### Modified Capabilities
- `guided`: a file the scan can't look at keeps its place; the widget lists only files that can start.
- `presets`: a widget tap that can't start says why.
- `vibration`: a pattern preview that can't vibrate says so.
- `log`: the note on a card shows two lines.

## Impact
- Core: `db/local_guided_files.rs` (walk, skipped files), `local_folder.rs` (count, `tree_folder_name`).
- GTK: none in its own code; the shared walk changes what a Linux scan keeps.
- Android: `src/ui.rs`, `src/app.rs`, `src/guided.rs`, `src/widget.rs`, `src/haptics.rs`, `src/kotlin.rs`, `ui/main.slint`; Kotlin `MeditateDropFile.kt`, `MeditateLocalFolder.kt`, `MeditateHaptics.kt`.
- Translations: Android "This preset no longer exists" in the nine languages; GTK none.
- Data: none (no schema, no sync event).
- Android build environment: untouched.
- Docs: REFACTORING.md (P13 row and #396, #433 out), OPEN-ISSUES.md (FF and KK done, #434 out, the open question narrowed to #452).
