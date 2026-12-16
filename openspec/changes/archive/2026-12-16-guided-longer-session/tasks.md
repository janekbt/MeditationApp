# Tasks: guided-longer-session

Base: 885acc8dffa91d089b125e70b9c922543d45d2fa; suites on it: core 1754 passed, Android 395 passed (2026-12-16); GTK 251 passed (2026-12-16)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-16, the maintainer "Go"; Auto-Finish at the set length only when it is on)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`: two rounds, the second minor only), then `/simplify` after the last review (done)
- [x] 5 Specs, docs, list (check-specs green; ARCHITECTURE.md and README updated; OPEN-ISSUES: nothing fixed, #518 still applies at the file's length)
- [x] 6 Verify and hand over (suites, clippy, builds 2026-12-16 12:37; waiting for the device test)
- [x] 7 Ship (2026-12-16: the maintainer chose to commit now; the phone checks went to REFACTORING.md "Hardware tests after the refactoring")

## Review Focus
- A file's length read again (Local Folder) while Duration is longer -> Duration stays, at least the new length (rename test covers "same file keeps it"; the max rule covers a longer new length).
- The chosen file deleted, or Undo of its delete -> a delete clears the choice and with it the Duration; Undo selects it again at its own length (follows from "nothing remembered").
- An Open File pick whose length is still read -> Start waits as today; the Duration row shows the old choice until the new one lands.
- The widget starts a starred file -> it is a new choice: file length (nothing remembered).
- Stopwatch on in Guided -> no end: the track's end and the set length are both ignored; the old test `guided_counting_up_still_stops_the_track_at_its_length` is replaced by `a_guided_stopwatch_runs_on_until_stopped`.
- Recovery after a crash in the silent part -> the backup holds the start and the shape's length like any session; no special case.
- Pause in the silence, Resume -> no replay (manual scenario; build checks both players).
- Another language -> no new text.
- The Session summary, End Bell and Auto-Finish in Guided with Stopwatch -> as in Timer (proposal); the Linux comment "Guided's file always ends, so Auto-Finish stays" goes.
- The Guided stopwatch's crash backup and save -> the length when stopped, like a Timer stopwatch.

## 1. Core
- [x] 1.1 Test `the_guided_duration_starts_at_the_file_and_never_goes_below`: the Guided choice gives the session length: the pick's length until one is set; a set length below it gives the pick's length. Files: `meditate-core/src/guided.rs`.
- [x] 1.2 Test `another_file_starts_at_its_own_length_and_a_rename_keeps_it`: a different pick resets the set length; following a rename of the same file keeps it. Files: `meditate-core/src/guided.rs`.
- [x] 1.3 Test `a_longer_guided_session_runs_on_past_its_track`: the Guided shape carries the track's length; a track end before a longer length only stops the audio's part (no Completed, no end bell); the tick at the set length ends it with `Ended { duration_secs: set length }`. Existing `guided_track_ending_first_also_stops_it_before_the_end_bell` keeps passing. Files: `meditate-core/src/session/settings.rs`, `session/mod.rs`.
- [x] 1.4 Test `the_guided_summary_follows_its_stopwatch` (the visibility flag `duration` went: always shown). Files: `meditate-core/src/preset_config.rs`, GTK `apply_setup_visibility`.
- [x] 1.5 Test `a_guided_stopwatch_runs_on_until_stopped`: Guided with Stopwatch has no target: the track's end only stops the audio, no Completed, no end bell, no Auto-Finish; Stop saves the elapsed length. `each_mode_builds_its_shape` changes its Guided count-up expectation. Files: `meditate-core/src/session/settings.rs`, `session/mod.rs`, `bells.rs` if the end bell rule needs it.

## 2. Linux
- [x] 2.1 Test `a_longer_guided_duration_shows_and_starts`: Duration row visible in Guided, greyed out with Stopwatch on, Auto-Finish greyed with Stopwatch as in Timer, the dialog sets the choice's length, the row and hero show it, Start uses it. Files: `meditate-gtk/src/timer/imp.rs`, `mod.rs`.
- [x] 2.2 Test `a_track_ending_before_a_longer_duration_lets_go_of_its_player`: the GTK player at EOS goes (it stayed when core no longer ends the session there). Files: `meditate-gtk/src/timer/imp.rs`.

## 3. Android
- [x] 3.1 Duration row and hero tap in Guided, the same dialog, Start passes the set length. Files: `ui/main.slint`, `src/ui.rs`. Proof: suite green; I check the layout on the emulator; device test for the silence and resume.

## Notes
- Cold read, my calls: (1) the Guided shape carries the track's length; a set length above it (by even 1 s) makes a track end only stop the audio, equal lengths end with the track as today. (2) In Guided the dialog writes nothing to the database: Set goes into the Guided choice only (Android's `on_duration_set` and GTK's dialog get a Guided branch; Timer's stored length stays untouched); the dialog opens at the current Duration in whole minutes. (3) Row and hero show HH:MM as in Timer, as the Guided hero already does today; the dialog's minutes snap up to the file's length. (4) superseded by the maintainer: Stopwatch in Guided works as in the other modes (row greyed, no end). (5) A new reading of the same file's length (same key) keeps the set length, at least the new length; only another file resets it (`select` and `follow` both). (6) The lock screen / media bar total is the set length; no "track finished" line. (7) Android gets the session length beside `guided-duration-secs`, which keeps gating Start.
- Build, core: the two choice tests, the shape test, the longer-session and the guided-stopwatch tests failed on stubs for the right reason, then passed. The shape is `Guided { duration_secs, track_secs, stopwatch }` (`SessionShape::guided`); `from_db`/`start_from_db` take the `GuidedChoice`. The guided stopwatch already had no end bell (its display mode). Old tests of the old count-up behaviour changed with it: `guided_counting_up_still_stops_the_track_at_its_length` and `guided_counting_up_stops_counting_in_overtime` deleted (replaced by `a_guided_stopwatch_runs_on_until_stopped`), the media and ring tests now count the guided stopwatch among those without an end (timer deltas for both requirements; setup delta for the hero tap). `ModeSetupVisibility::duration` was always true now and went; the summary test failed with Guided's old stopwatch guard put back (breaking check). Core suite 1757 passed.
- Build, Linux: `a_longer_guided_duration_shows_and_starts` failed on the label (00:00), then passed; the Duration label now reads `setup_target_secs` in every mode and follows every hero refresh (a new file). The dialog in Guided opens at the Duration, writes only the choice. Auto-Finish greys with Stopwatch in Guided too. `a_track_ending_before_...` (woodblock.ogg, Duration 600 s) failed: the player stayed after EOS, since StopGuidedAudio no longer comes with a longer Duration; the EOS callback now drops it. GTK suite 253 passed.
- Build, Android: Android-only glue, no host test (core decides): Duration row and hero tap in Guided too (Slint gates went), Auto-Finish greys with Stopwatch, `guided-duration-secs` now carries the Duration, the dialog's Set in Guided writes only the choice (Timer's page copy untouched), Start passes the choice to core. The Kotlin player already releases itself at completion, so a Resume in the silence can't replay it. Source pins updated (`session_settings_come_from_core`, `a_start_with_unreadable_settings_starts_nothing`, Auto-Finish row, shared setup rows); two old count-up tests rewritten: `hero_label_of_a_guided_stopwatch_counts_on_past_its_track`, `a_guided_stopwatch_has_no_end`. Android 395 passed; aarch64 clippy and host clippy (both lines) clean.
- Review round 1 (our reviewer and `/code-review`, same findings): fixes, each with a test that failed first or a breaking check:
  1. IMPORTANT, accepted: a delete then Undo brought the longer Duration back (`follow`'s Clear kept it): Clear drops it. Breaking check: without it the choice test fails "at its own length".
  2. IMPORTANT, accepted: choosing the same file again (the widget, a tap) kept the Duration, against "nothing remembered": `select` now always drops it; only a rename (`follow`) keeps it. The proposal's "a new reading of its length keeps it" went: no path reselects on a re-read.
  3. IMPORTANT/MINOR, accepted: Import of an opened file dropped its Duration (same file): new `GuidedChoice::imported`, used by both apps' import. Breaking check: the choice test fails "imported, it is the same file".
  4. MINOR, accepted: the Duration row and hero were tappable in Guided without a file (dialog at 00:00, Set lost): greyed out until a file is chosen, GTK in `refresh_duration_value_label` (now the one place that sets the row's sensitivity), Android in `time-tappable`, which the row now uses too. GTK test asserts it (failed first).
  5. MINOR, accepted: the timer spec's "A guided file ends by itself" said the file's length: MODIFIED delta; ARCHITECTURE.md's shape and start lines updated; the stopwatch scenario split (summary: core test; greyed rows incl. End Bell: GTK test, End Bell assert added).
  6. MINOR, rejected: a sync changing the choice while the Duration dialog is open sends Set to the new choice. Needs a sync delete during an open dialog; too unlikely (likelihood first), and the value still never goes below the file.
  Suites after the fixes: core 1757, Android 395, GTK 253; host and aarch64 clippy clean; README features line says Guided can run on in silence.
- Review round 2 (fix reviewer PASS; `/code-review` again):
  1. MINOR, accepted (fix reviewer): GTK and Android disagreed for a 0 s file (Linux let a Duration be set that Start can't play). Core decides: `GuidedChoice::session_secs` is `None` for a 0 s file, and both apps grey the row on it. Test assert added, failed first.
  2. IMPORTANT, rejected: "an import finishing after another file was chosen keeps that file's Duration": both apps' import dialog is modal while it converts, so the choice can't change in between (the fix reviewer checked the same).
  3. MINOR, accepted: on Android the Duration could be set while Start opens the file (the session had already read its length): `time-tappable` also waits for `!guided-opening`. Pinned in `setup_rows_are_shared_by_every_mode` with the row's `enabled` (failed first).
  4. MINOR, rejected: the Guided row shows HH:MM, dropping a file's seconds: the hero does the same since before this change (my call in the proposal); the dialog's minutes snap up to the file anyway.
  5. MINOR, done by 1: the "has a file" rule is core's `session_secs()` now; the dialog's start value is that value in both apps.
  6. PRE-EXISTING, fixed (one line, in the touched callback): an import finishing during a running session rewrote the running time on Linux; it now refreshes the hero only on Setup.
  Minor-only after the fixes, so no third round. Suites: core 1757, Android 395, GTK 253; host and aarch64 clippy clean.
- `/simplify` (4 angles): done: (1) altitude: dropping the player past a longer Duration is core's now: `enter_overtime` gives `StopGuidedAudio` for a stopwatch or a longer Duration (tests assert it, failed first), the GTK EOS line went; (2) the "never below the file" clamp lives only in `GuidedChoice::session_secs`; `SessionShape::guided` only checks the 0 s file and `from_db` maps the choice; (3) `GuidedChoice::session_secs` field is a plain `u32` (0 = none set); (4) GTK's doubled Duration refreshes went (load_setup, edit_breathing; the stopwatch refresh calls it once); (5) stale count-up comments and the Android test helper's parameter renamed; (6) Android's dialog seed reads `configured_duration`. Skipped: Android `on_duration_set` calling `show_guided_sel` (one source for what Guided shows; a tap, under 1 ms); a core helper for the dialog's read and write per mode (the writes are each app's own setters; the read branch is three lines); a core "Duration settable" answer (the substance, a file to set it for, is `session_secs()` in core; Android's extra `guided-opening` wait has no GTK counterpart).
- Non-test lines vs base: core +35 (the Duration in the choice, the shape's track), GTK -1, Android +9, Slint 0, blp -2: a new feature, nothing left to fold.
- Suites after /simplify: core 1757, Android 395, GTK 253; host and aarch64 clippy clean.

## Hand-over (2026-12-16)
- Built: debug APK `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (12:37); GTK `meditate-gtk/builddir/src/meditate` (12:36). Gradle daemon stopped.
- Linux checks are tests (`a_longer_guided_duration_shows_and_starts`, `a_track_ending_before_a_longer_duration_lets_go_of_its_player`); the phone needs a person.
- Not done: the emulator layout check of the Duration row in Guided (the same row and texts Timer already shows at 360 px).
- Phone test steps (FP5, a short file from Music/Meditate-Test):
  1. Guided, choose a short file: Duration shows its length (HH:MM). Tap the time or Duration, set fewer minutes: stays at the file's length. Set two minutes more: row and time show it.
  2. Start: the track plays, ends, the time counts on in silence; the end bell at the set time; with Auto-Finish on, "Session saved" with the set length.
  3. Again, pause in the silence and resume: the track does not start again.
  4. Stopwatch on: Duration, End Bell and Auto-Finish grey out. Start: counts up, the track ends, it runs on until Stop; the saved length is the time until Stop.
  5. Choose another file, or the same one from the widget: Duration is back at the file's length. Guided with no file: Duration greyed out.
- Proposed commit message:
  guided: a Duration longer than the file, and a real stopwatch

  A guided session lasted exactly as long as its file. Guided now has the
  Duration row like Timer: it starts at the file's length and can't go
  below it; a longer one runs on in silence after the track, with the end
  bell and Auto-Finish at the set time. Nothing is remembered: every file
  choice starts at its length.

  Stopwatch Mode in Guided only counted the file's length up; it now has
  no end, as in Timer and Box Breath.
