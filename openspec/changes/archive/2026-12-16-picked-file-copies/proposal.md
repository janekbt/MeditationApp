# Picked file copies

## Why
On the phone, every file picked with Open File or for an import is copied into the app's storage as `transient.<ext>`, one per file type and folder, and nothing ever removes them. The app's data grows by the size of the largest file of each type picked (173 MB on the emulator after the sync tests); a reporter noticed it in GitHub #4 ("the user data grows"). Linux plays the picked file in place and keeps no copy.

## What Changes
- At the app's start, the copies of earlier picks are deleted, except one a pick still waits for or still writes (Android can close the app during a pick).
- Taking a new pick deletes the older copies in its folder, so while the app runs a folder holds the latest accepted pick's copy and copies from the last 10 minutes (one may still be written by an earlier pick).
- Each pick is copied under a name of its own, beside the selection's copy, so a failed or refused pick of the same type keeps the selection playing and leaves no copy of its own (found by the review: before, it overwrote or deleted the selection's copy). A pick briefly needs room for its copy next to the selection's.
- Left out: deleting the copy right after an import or a session (three separate paths); with the rules above a folder holds at most the latest accepted pick's copy plus copies from the last 10 minutes, and none of an earlier pick after a restart.

## Decisions
- The maintainer agreed to the two rules and the left-out part (2026-12-16, "go").
- The cleanup lives in the Android app, not core: only the phone makes these copies, and the "pick still waiting" check is Android's drop file (my call).

## Capabilities
### Modified Capabilities
- `guided`: picked file copies don't pile up on the phone.

## Impact
- Core: `audio_files.rs`, a shared helper deletes the files that start with a prefix (`cached_file` and the phone's cleanup use it); the startup sweep's doc comment points at the Android cleanup.
- GTK: none.
- Android: `src/app.rs` (the cleanup and its tests), `src/ui.rs` (called at the first open and when a pick is taken), `src/guided.rs` (drop-file names from one place), `kotlin/MeditateFilePickerActivity.kt` (the work copy).
- Translations: none.
- Data: none; only copies no row names are deleted.
- Android build environment: untouched.
- Docs: `REFACTORING.md` loses the "Removing the picker's transient copies" rejection.
