# Tasks: library-files

Base: fc776a0 (core, gtk, android: one CSV reader); suites on it 2026-11-27 (ship check of one-csv-reader): core 1577 + integration, GTK 188, Android 299 green. Whole-app non-test lines at base: 58,812 (scratchpad `loc.sh`).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (ui.rs)
- [x] 1 Understand (said back 2026-11-27; Janek: one change, not two; three decisions answered)
- [x] 2 Propose (approved 2026-11-27, Janek: "go")
- [x] 3 Build (2026-11-28: core 1579 + integration, GTK 191, Android 300 green; clippy GTK+core all-targets, CI clippy and Android-target clippy clean; check-specs green; non-test lines 58,812 -> 58,232)
- [x] 4 Review (our reviewer and `/code-review`): 3 rounds, the last minor only; then `/simplify` (applied: core `sound::import_target(path)` for the seed and the phone's import, GTK `resource_path` once; skipped: the delete's folder scan under the phone's DB lock, under a millisecond; deferred: the pattern editor's own Preview button, REFACTORING #531)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: P7 row, #288/#355/#356/#375/#402/#440 and #61's transcode out, #372 trimmed to its guided delete, #441's passthrough bullet and a #157 bullet out, #531 deferred; OPEN-ISSUES: #390 out, #493 and its question rewritten, the #85 question out, #529 and #530 added; ARCHITECTURE seed line; CREDITS.md path)
- [x] 6 Verify and hand over (2026-11-28: core 1578 + integration, GTK 192, Android 301 green; clippy GTK+core all-targets, CI clippy and Android-target clippy clean; check-specs green; non-test lines 58,812 -> 58,243, -569; emulator run below; hardware checks deferred to REFACTORING.md, Janek 2026-11-28)
- [x] 7 Ship (specs merged, archived 2026-11-28; hardware checks moved to REFACTORING.md)

## Review Focus
- A synced peer's bell sound (row without a local file yet): keyed lookup returns the row, playback finds no file and says so, as today.
- A bundled bell after Wipe Local and on a fresh database: seeded from the one core list with the same uuids, names and paths as today (existing seed tests).
- An import cancelled on Linux mid-conversion, and on the phone: the half-written file goes, no row, no toast (existing cancel tests; `Cancelled` replaces the string).
- A phone before Android 10 importing a WAV: a bell is copied as `.wav`; a guided WAV is copied into its `.ogg` name as today (no converter there).
- A bell file named in upper case ("CHIME.WAV"): stored as `.wav`.
- Deleting a sound that isn't previewing while another one is: that preview keeps playing.
- The pattern list's preview (vibration, ends on a timer, not a player): same button, same revert.
- Another language: the "Import failed" catalogue entries come back from obsolete in all nine GTK languages.
- The end bell after a settings change during a session's Done page: Save/Discard already stop it; nothing preloads any more.

## 1. Behaviour, test first
- [x] 1.1 `a_wav_bell_import_keeps_its_wav_name` (Android `app.rs`, host-testable): `ImportKind` and a pure `import_dest(meditate_dir, kind, uuid, src_name) -> PathBuf` from core's `target_extension_and_mime` (bells) and `guided_file_path` (guided), both in `app.rs`. `ui.rs` Confirm uses it; `finish_import` takes the type from the destination's extension (core `target_extension_and_mime` on `dest`), so a retried save after a failed store keeps `audio/wav` (my call); Kotlin copies when the source and destination extensions match (or a WAV where it can't convert), converts otherwise; the folder-name test goes.
- [x] 1.2 `deleting_a_sound_stops_only_its_own_preview` (core `preview.rs`): `PreviewToggle::stop_if(id) -> PreviewAction` (StopOnly only when `id` is active). `the_sound_delete_stops_its_preview_first` (GTK `sounds.rs`, source test: GTK widgets aren't initialised in the tests): the GTK delete handler calls it through the preview helper before `delete_bell_sound_with_files`; Android's inline check becomes `stop_if`.
- [x] 1.3 `an_unexpected_audio_error_says_import_failed` (GTK `sound.rs`): one `audio_error_text(&AudioFileError) -> String`, `Other` and `Cancelled` give "Import failed", `Other`'s message goes to `meditate_core::log` (checked by a source line in the same test: the log is process-wide); the three GTK matches use it, and "Import worker died" becomes "Import failed" too (my call). Callers keep checking the cancel flag first, so a cancel shows nothing, as today. "File picker error: {error}" (the dialog itself failing, not an import) stays. Then `build-aux/update-translations.sh` and the GTK `i18n::` tests.
- [x] 1.4 `every_preview_plays_through_one_slot` (GTK `sound.rs`, source test: audio can't run on the host): `play_in_preview_slot(media)` holds the replace, `notify("playing")` and `start`; `play_preview` and the guided preview both call it; `play_preview_for_guided_file` is gone.

## 2. No visible change (pinned by the existing tests)
- [x] 2.1 GTK one preview button (#356, #375): `add_preview_button(row, id, tooltip, state, stop, play -> RevertWhen)` with one `PreviewState { toggle, active_btn }`; sounds, guided, vibrations call it; the busy spinner once.
- [x] 2.2 GTK one transcode (#61): `transcode_to_ogg(src, dest, cancel: Option<&AtomicBool>)` with the 250 ms loop, no loudness branch; guided's copy and its wrong doc go. Tests: `bell_transcode_*`, `guided_transcode_*`.
- [x] 2.3 GTK `sound.rs` (#375): `preload_end_bell` and its three calls and stale comments go; `lookup_bell_sound_by_uuid` and Android's `bell_sound_path` use core's keyed lookup `Database::find_bell_sound`, now public (my call: it already was the keyed method, a free-function twin would be a copy).
- [x] 2.4 Core `sound.rs` (#288): `AudioFileError::Cancelled` (GTK; Android's text arm only, see Notes); `is_passthrough_ext` and `mime_matches` to the tests; the redundant `"ogg"` arm; `safe_copy_no_follow` over `std::io::copy`, keeping the remove-on-error; extension checks with `eq_ignore_ascii_case`; the `preview` re-exports go, four GTK files import `meditate_core::preview`; `display_name_from_path` without its English fallback, used by GTK guided and Android.
- [x] 2.5 Paths (#355, #372, #402): GTK imports build their destination with `custom_sound_path`/`guided_file_path` over `local_sounds_dir`/`local_guided_dir`; Android gets one `drop_file::meditate_dir(app)` used by `ui.rs`, `guided.rs`, `widget.rs`, `drop_file.rs` (no `sounds_dir()`: the remaining `"sounds"` joins sit next to a `dir` already in hand, a helper would not shorten them; DB open keeps its own logging branch); `local:` keys through `StarredGuidedId`.
- [x] 2.6 Android `ImportKind { Guided, Bell }` (#402) in place of the `u8` cell and `NameTarget::Import(u8)`; the second kind cell goes; mime from 1.1.
- [x] 2.7 Bundled bells (#440): core `seeds::BUNDLED_BELL_SOUNDS: &[(uuid, name, file_stem)]`; GTK joins its resource prefix, Android its folder and a file-to-bytes table; the seed keeps writing the same paths; stale docs in `seeds.rs` and Android `sounds.rs`.
- [x] 2.8 Delete with files (#355): core `delete_bell_sound_with_files(uuid, sounds_dir)`, files only after the row delete worked (core test with a temp folder: a failed delete keeps the file), both apps; the source tests `meditate-gtk/src/application.rs` and `meditate-android/src/app.rs` that look for `remove_sound_files(` follow.

## Notes
- 1.1: failed first with the destination stub ("/data/meditate/u1"). 1.2: core test failed first on the `NoOp` stub; the GTK source test first had no `stop_if` call. 1.3: compiled after the `Cancelled` arm; made to fail by showing the raw message again (restored). 1.4: failed first (no `play_in_preview_slot`). 2.8's core test failed first on the file still being there.
- 1.2 (my call): GTK tests can init GTK through `gtk_test::run`, but the delete handler sits in a dialog response; the source test pins its order, core's test pins `stop_if`.
- 2.4 (my call): Android's parser does not map a "cancelled" result: Kotlin writes none on a cancel. Its text arm shows "Import failed" for `Cancelled`, which no Android path produces.
- 2.7: a bundled file that fails to extract is now still seeded (the seed is one-shot, so before, that bell was never seeded again); playback finds it by uuid once a later start extracts it.
- The CSV import's "Import failed: {error}" in `preferences.rs` stays: not an audio import, outside this change.
- GTK source-text helpers moved to `main.rs::source_test` (sound.rs's private `mod tests` marker is what other source tests cut at).
- 2026-11-27: `gst-inspect-1.0 audioloudnorm` inside the installed Meditate Flatpak (GNOME 51 runtime): "No such element or plugin"; none of its 1562 listed elements mentions loudnorm. The code comment claiming it is in the runtime is wrong.

## Review round 1 (2026-11-28: our reviewer and /code-review)
Fixes:
- R1.1 (both, important): Linux made a new preview state on every list rebuild (rename, import, delete), so a sound previewing across a rebuild wasn't stopped by its delete. The preview is now made once per chooser page, as guided and patterns already did; `the_sound_delete_stops_its_preview_first` pins it (failed first). Delta scenario reworded.
- R1.2 (reviewer, minor): the phone's stop-before-delete is pinned in `a_deleted_bell_takes_its_file` (fails when the `stop_if` call goes); its own scenario in the delta.
- R1.3 (reviewer, minor): `every_bundled_bell_is_compiled_in` (Android `app.rs`): every file of core's bundled list is in the phone's byte table.
- R1.4 (both, nit): doc comments of `stop_if`, `seed_bundled_bell_sounds` and `seed_bell_sounds_with_paths` sit on their own functions; module doc of `db/seeds.rs` updated; the stale Android "0 = guided, 1 = bell" comment went.
- R1.5 (reviewer, minor): the test-only `is_passthrough_ext` and its own test went; `only_wav_and_ogg_keep_their_extension` checks the rule on `target_extension_and_mime` directly; double blank lines gone.
Set aside:
- Open File on Linux now says "Import failed" for an unreadable file (both, nit): the phone's Open File says the same (`try_guided_pick` goes through `audio_file_error_text`), so the two apps match, as the proposal decided.
- A GTK bell with no extension is copied as WAV (code-review, pre-existing): not this change; listed in OPEN-ISSUES.
- `mime_matches` stays as a test helper: the picker-MIME tests use it.

## Review round 2 (2026-11-28: fix review of R1 and /code-review)
Fixes:
- R2.1 (both, important): since R1.1 the page's one preview outlives a rebuild, but the rebuilt row showed Play while its sound rang, and a tap stopped it silently. `add_preview_button` now gives the row of the playing preview Stop and makes it the active button, for all three lists (the guided and pattern lists shared the flaw in effect). `preview_button.rs::a_rebuilt_row_of_the_playing_preview_shows_stop`, a GTK test (failed first: Play).
- R2.2 (both, nit): stale docs: `seed_all_non_audio`, `TEST_BELL_SOUNDS`, `Database::open*` (seeds), `preview.rs` module doc, GTK guided `do_import_io`.
Set aside:
- Deleting a guided file or a pattern on Linux while it previews keeps playing (code-review, pre-existing): beyond the approved scope (sounds); listed as OPEN-ISSUES #530.
- `import_dest` in core (code-review, nit): the rule is core's (`target_extension_and_mime`, `custom_sound_path`, `guided_file_path`); GTK's import already takes it from there, `import_dest` only picks the folder of the phone's layout and the dest's mime.
- A picked display name starting with a dot (".mp3") now starts the name field as ".mp3", not "" (code-review, nit): such names don't come from real files; one rule for both apps wins.

## Review round 3 (2026-11-28: fix review of R2 and /code-review), minor only, so no further round
Fixes: the rest of #372 (guided delete with Undo in core) stays in REFACTORING as its own entry instead of being struck; a bell delete on the phone without a data folder still deletes the row (files are only skipped); the bundled seed takes each file's type from its extension; stale docs (`preview.rs` re-export sentence, `PREVIEW_MEDIA`, guided `do_import_io` wrapped); the phone's import log line uses the kind's tag; OPEN-ISSUES blank lines; the rebuild test also checks the tooltips.
Set aside: a bundled bell that fails to extract is only logged (code-review, pre-existing: before, it was only logged too, and the bell was never seeded again); see the 2.7 note.

## 3. Docs
- [x] 3.1 REFACTORING: #355, #356, #372, #375, #402, #440, #288 and #61's transcode bullet out; P7 row. OPEN-ISSUES: #390 out; #493 rewritten (no device normalises); the #85 end-bell question out.

## Hand-over (2026-11-28)

Emulator (API 35, MCP build), done by Claude: a 1 s mono WAV picked as a bell sound opens the name dialog with "Chime", imports as `sounds/<uuid>.wav` (44,144 bytes, copied unchanged), the row says `audio/wav`; the chooser lists the eleven bundled bells and Chime, its preview plays (Stop shown, no error); Delete removes the row and the `.wav`.

Artifacts: phone debug APK `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (2026-11-28 00:30, arm64); Linux `meditate-gtk/builddir/src/meditate` (00:31), started with `XDG_DATA_HOME=~/.cache/meditate-libtest`.

Hardware test steps (moved to REFACTORING.md "Hardware tests after the refactoring", done after the last package):
1. Linux, Bluetooth headphones, lead-in on (Preferences): import a guided file in Manage Files, press its Play: the start is heard in full after the short noise. Preview a bell in a bell chooser first, then the guided file: the bell's row shows Play again.
2. Linux: in a bell chooser preview a sound, rename another sound, then the playing row shows Stop; delete the playing sound: it goes quiet.
3. Phone (optional): import a WAV as a bell sound, preview it; after a sync it plays on the laptop too.

Proposed commit message:

    core, gtk, android: one library-file path

    Bell sounds and guided files were imported, previewed and deleted
    by copies that had drifted apart: one preview button on Linux, one
    OGG conversion (without the loudness step the Flatpak runtime never
    had), one bundled-bell list in core, core paths and keys in both
    apps, and the import kind as a type on Android.

    Fixed on the way: a guided preview on Linux gets the Bluetooth
    lead-in and turns the replaced row back (OPEN-ISSUES #390); a WAV
    bell imported on the phone is stored as WAV, not as .ogg labelled
    audio/ogg; deleting a sound on Linux stops its preview; an
    unexpected import error says "Import failed", the details go to
    Diagnostics.

    Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
