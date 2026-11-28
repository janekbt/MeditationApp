# Library files

## Why
The bell-sound and guided-file libraries are written twice: three near-identical preview buttons on Linux, two copies of the OGG conversion, the eleven bundled bells listed in both apps, file paths built by hand next to core helpers, and an import kind kept as a bare number on Android. The copies have drifted into bugs: a guided preview on Linux skips the Bluetooth lead-in and leaves another row on Stop (OPEN-ISSUES #390), a phone stores an imported WAV bell under an `.ogg` name as `audio/ogg` and syncs that label to every device (found while planning), Linux shows GStreamer's raw message when an import fails, and deleting a sound on Linux while it previews keeps it playing. REFACTORING P7 part 2: #355, #372, #402, #288, #440, #356, #375, with #61's transcode bullet.

## What Changes
- Linux: one preview button for sound, guided and pattern rows; guided previews play through the same slot as bell previews (lead-in, the replaced row reverts).
- Linux: deleting a sound that is previewing stops it, as on the phone.
- Linux: an import that fails for an unexpected reason says "Import failed" (bells, guided files and the guided picker's check); the technical message goes to Diagnostics, as on the phone.
- Phone: a WAV bell is stored as `<uuid>.wav` with `audio/wav`, as on Linux; Rust decides the stored name, Kotlin copies when the names match and converts otherwise.
- No visible change: one OGG conversion on Linux with an optional cancel; the loudness branch that never runs goes; `preload_end_bell` goes; bell sounds are looked up by uuid; one bundled-bell list in core; core path, key and display-name helpers in both apps; `ImportKind` on Android; an `AudioFileError::Cancelled` variant; #288's test-only and copied helpers.
- Left out: Gradle assets for the bundled OGGs (needs approval, #440 note stays); GTK bell imports stay non-cancellable (the dialog is locked while converting, as today); WAV bells already stored as `.ogg` on phones stay as they are (they play; renaming them is a data migration for a label nobody reads).

## Decisions
- Linux import error text: as on Android, "Import failed", the message to the log (Janek, 2026-11-27).
- Bundled OGG files: both copies stay in the repo; only the list moves to core (Janek, 2026-11-27).
- Deleting a previewing sound on Linux stops it, as on Android (Janek, 2026-11-27).
- One change, not two (Janek, 2026-11-27).
- #390 is fixed here: the refactor-first rule puts a bug tied to a refactor into it (my call).
- The guided picker's "Couldn't read audio file: {error}" and "Import worker died" become "Import failed" through the same one helper, as on Android (my call). "File picker error: {error}" stays: it is the file dialog failing, not an import.
- `display_name_from_path` returns the file stem, or an empty name when there is none (no English "Custom sound"/"Untitled"; a path without a stem can't come from a file picker) (my call).
- `audioloudnorm` is deleted: `gst-inspect-1.0` inside the installed Meditate Flatpak finds no such element, so it never ran. #493's question ("normalise on both or neither") is answered by the code as "neither"; its entry is rewritten, not closed (my call).
- `preload_end_bell` is deleted: the end bell is already cut by Save/Discard before Setup can be reached, so the "keep ringing on a settings change" question of #85 can't arise (my call).

## Capabilities
### Modified Capabilities
- `bells`: phone WAV imports keep their name; a deleted sound stops its preview; plain import error text.
- `guided`: a guided preview on Linux plays like a bell preview.

## Impact
- Core: `sound.rs` (#288, `Cancelled`, display name), `audio_files.rs` (import target), `seeds.rs` + `db/seeds.rs` (bundled list), `db/bell_sounds.rs` (public keyed lookup), `local_folder.rs` unchanged.
- GTK: `sounds.rs`, `guided.rs`, `vibrations.rs`, `sound.rs`, `vibration_editor.rs` (import path), `db/mod.rs`, `timer/imp.rs`, `window/imp.rs`.
- Android: `ui.rs`, `app.rs`, `sounds.rs`, `guided.rs`, `widget.rs`, `drop_file.rs`; Kotlin `MeditateGuidedImport.kt` (passthrough rule).
- Translations: GTK "Import failed" (in every catalogue as an obsolete entry, comes back with `update-translations.sh`); "Import failed: {error}", "Couldn't read audio file: {error}" and "Import worker died" go obsolete. Android: none.
- Data: none (no schema, no event change; seeds keep their paths).
- Android build environment: untouched.
- Docs: REFACTORING (items out, P7 row), OPEN-ISSUES (#390 out, #493 and the #85 question rewritten), ARCHITECTURE if it names the moved helpers.
