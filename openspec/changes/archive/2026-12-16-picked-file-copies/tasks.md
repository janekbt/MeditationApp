# Tasks: picked-file-copies

Base: 242c0cc4f26d689f05225b22a8a43bde8fdc6ddd; suites on it: core 1757 passed, Android 395 passed (2026-12-16); GTK untouched by this change. Uncommitted on the base, not part of this change: REFACTORING.md test-list trims, DEVICE-TESTING.md, build-aux/device-test/.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` loaded (no .slint touched)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-16, the maintainer "go"; cold read answered in Notes)
- [x] 3 Build
- [x] 4 Review (five rounds, the last minor-only), then `/simplify` (done) (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list (check-specs green; REFACTORING.md rejection removed; core and Kotlin comments; OPEN-ISSUES #564, #565 added)
- [x] 6 Verify and hand over (core 1757 and Android 400 passed, both clippy runs clean; emulator check passed; phone debug APK built; waiting for the device test)
- [x] 7 Ship (2026-12-16, the maintainer: emulator test is enough, commit and push)

## Review Focus
- A screen rebuild (`android_main` again, same process) with an Open File selection -> no cleanup there; "A screen rebuild keeps the copy in use".
- A process start with a pending `guided_pick` or `sound_pick` drop file -> "A pick that finished while the app was closed keeps its copy".
- A refused pick (no audio track, bell over 10 MB, `err:` drop file) -> no cleanup, the selection keeps its copy: "A refused pick keeps the selection". A no-audio copy Kotlin left goes with the next accepted pick or start.
- A start while the picker still copies (the picker activity is translucent, so after the process was killed Android starts the app's screen under it) -> copies changed in the last 10 minutes stay: "A copy still being written at the start stays".
- A cancelled import still reading its source when a new pick deletes it -> the open file stays readable until closed (Linux unlink); the run is already dropped.
- A pick taken during a running session or an import conversion -> the pickers open only from the Guided setup and Manage Files, which a session page and the import dialog cover; checked in step 3 against the two `open_picker` call sites.
- The CSV and export temp files (`import-transient.csv`, `export-transient.csv`) -> not picked audio; already removed after use; out of scope.
- Library and local-folder files -> named `<uuid>.<ext>` or played in place, never `transient*`; covered by the first scenario.

## 1. Startup
- [x] 1.1 Cleanup helper in `app.rs`: deletes the copies (a file named `transient` or starting `transient.`: the picker's `transient.<n>.<ext>` and older versions' names) in `guided/` and `sounds/`, except in a folder whose pick drop file (`guided_pick`, `sound_pick`, an `err:` one too) waits, and except a copy changed in the last 10 minutes. Files: `meditate-android/src/app.rs`. Proof: `picked_copies_go_at_startup`, `a_waiting_pick_keeps_its_copy_at_startup`, `a_fresh_copy_stays_at_startup`, FAIL then PASS.
- [x] 1.2 Call it from `open_database` on the first open only, before `open_for_app`. Files: `meditate-android/src/ui.rs`. Proof: `startup_clears_what_interrupted_imports_left` extended (the call sits in the first-open path, not the rebuild branch), FAIL then PASS.

## 2. New pick
- [x] 2.1 Taking an accepted guided or bell pick (the `Ok` arm, after the size cap) deletes the other `transient*` files of the pick's folder. Files: `meditate-android/src/app.rs`, `meditate-android/src/ui.rs`. Proof: `a_new_pick_drops_the_older_copies` (the helper) and `only_an_accepted_pick_drops_older_copies` (ui.rs can't run on the host, so it reads the two pick arms: the call only in the accepted ones), FAIL then PASS; emulator: open an MP3, then an OGG more than 10 minutes later (or after a restart): the MP3's copy is gone.

## Notes
- Cold read (2026-12-16), answered: cleanup only for an accepted pick (my call); a waiting drop file keeps every copy of its folder, an `err:` one too (my call, simpler, gone at the next start); a copy changed in the last 10 minutes stays at the start, for a copy still being written under the translucent picker (my call); names: exactly `transient` or `transient.<ext>` (my call); a cancelled import still reading a deleted source is harmless (unlink).
- Build: the six tests failed on stubs (nothing deleted, wiring absent), passed after the code. Android suite: 400 passed. `guided.rs` takes the two drop-file names from `app::PICKS`, so the cleanup and the picks can't name different files. Both picker call sites (Open File, Manage Files' create) sit on pages a session or the import dialog covers.
- Review round 1, our reviewer: (1) CRITICAL, fixed: a failed or no-audio pick of the selection's type overwrote or deleted the selection's copy (there before, but the new scenario promised otherwise). The picker now copies into `transient.new.<ext>`, probes that, and renames it over `transient.<ext>` only when accepted; a refused pick (or a failed rename) names the work copy. Test: `drop_files_take_one_path_and_report_failures` extended (Kotlin can't run on the host). (2) MINOR, fixed by (1): the start-up sweep unlinking a copy Kotlin had just opened; Kotlin now writes a fresh work file, kept by the 10-minute rule. (3) MINOR, fixed: the requirement now names the 10-minute rule and the refused pick's copy. (4) MINOR, fixed: the core doc comment re-wrapped.
- Review round 1, /code-review: (1) important = our (2), fixed the same way. (2) nit, fixed: a copy time ahead of now (clock set back) counts as fresh; `a_fresh_copy_stays_at_startup` covers it. (3) pre-existing = our (1), fixed. (4) nit, fixed: `only_an_accepted_pick_drops_older_copies` now looks after the match, so a call moved into the `Err` arm fails it. (5) nit, fixed: proposal and requirement wording.
- Left after the fixes: a leftover work copy older than 10 minutes that the picker truncates in the same millisecond the start-up sweep unlinks it; the pick then names a missing file and has to be repeated. Needs a process killed mid-pick plus a stale work copy of the same type; set aside.
- Suite after the fixes: 400 passed.
- Fix review (round 2), our reviewer: PASS, no findings.
- Fix review (round 2), /code-review: (1) important, fixed: the start-up sweep could still delete a copy renamed into place between its age check and its delete; a pick whose copy is gone is now refused like a failed copy (`pick_with_its_copy`, test `a_pick_whose_copy_is_gone_is_refused`). (2) nit, fixed: a no-audio pick deletes its work copy, so refused picks leave nothing. (3) pre-existing, set aside: the drop file write failing (full storage) after the rename leaves the selection's name on the new audio; needs a few bytes to fail right after a large copy succeeded, and it was so before. (4) nit, fixed: a failed rename is now a failed copy (work copy deleted, `err:`), so the selection never holds the work name. (5) nit, fixed: `GUIDED_PICK` and `SOUND_PICK` constants, `PICKS` built from them. (6) nit, fixed: a copy time far ahead of now is stale; only within 10 minutes either way counts as fresh. (7) nit, fixed: the refused-pick scenario names the Kotlin test, a scenario each for the gone copy and the other-type rule, requirement reworded.
- Suite after round 2 fixes: 401 passed.
- Fix review (round 3), our reviewer: PASS; (1) MINOR, set aside: a gone copy shows "Couldn't import this file. Try another audio file." although the same file would work again; only after a copy stalled 10 minutes while the app started.
- Fix review (round 3), /code-review: (1) important, fixed by a redesign: the start-up race came back through the fixed copy names (a rename or truncate between the sweep's age check and its delete). Each pick now writes `transient.<nanoTime>.<ext>`, a name no earlier list holds and no later pick writes; the work copy and the rename are gone. (2) nit, set aside: the "try another file" text for a gone copy, as above; the rename failure it also named is gone. (3) nit, accepted and written into the proposal: a pick briefly needs room for its copy beside the selection's (before it overwrote a same-type copy); a full disk shows the existing copy-failed text, as before. (4) nit, set aside: after a failed database open each screen rebuild sweeps again; the failure page selects nothing, so nothing in use can go. (5) pre-existing, set aside: core's sweep deletes `*.part`, so a picked file named `.part` whose pick waits across a restart loses its copy; no audio file is named `.part`. (6) nit, fixed: `a_waiting_pick_keeps_its_copy_at_startup` also checks a landed guided pick (passed at once: the behaviour existed, the test only lacked the case).
- Suite after round 3 fixes: 401 passed. Debug APK built 2026-12-16 21:40 (Kotlin compiles).
- Fix review (round 4), our reviewer: PASS; (1) MINOR, fixed: the requirement sentence now names the waiting-pick exception. (2) MINOR, fixed: the core and `MeditateGuidedPicker.kt` comments name `transient.<n>.<ext>`.
- Fix review (round 4), /code-review: (1) important, fixed: Back during a long copy, then a second pick, deleted the first copy mid-write; an accepted pick now spares copies written in the last 10 minutes, the start-up rule (`a_new_pick_drops_the_older_copies` extended; failed first, then passed). (2) nit, set aside again: the "try another audio file" text for a gone copy (only after a copy stalled 10 minutes, or the case in (1), now fixed). (3), (4) nits = our reviewer's, fixed. (5) pre-existing, set aside: a drop-file write failing right after a large copy logs only; now the copy stays until the next accepted pick or start instead of overwriting one. (6) pre-existing, set aside: `.part` names, as in round 3.
- Suite after round 4 fixes: 401 passed.
- Fix review (round 5, the last), our reviewer: PASS; (1) MINOR, fixed: proposal, scenario title and task 2.1's emulator step no longer promise a single copy. Trade-off for the maintainer: a wrong pick followed at once by another leaves the first copy until a pick 10 minutes later or the next start.
- Fix review (round 5), /code-review, no important finding: (1) pre-existing, onto OPEN-ISSUES as #564: a pick left with Back lands later and replaces the newer selection. (2) pre-existing, onto OPEN-ISSUES as #565: a guided and a bell pick in one tick lose the guided import. (3) nit, set aside (fourth time): the "try another audio file" text for a gone copy, now only after a copy stalled 10 minutes. (4) nit, accepted as the limit: a copy whose source sends nothing for 10 minutes counts as finished; its pick is then refused, not silently broken. (5) nit, fixed: task 1.1's naming.
- /simplify: reuse (1) done: core `remove_starting_with`, used by `cached_file` and the picked-copy cleanup (prefix `transient`; the invented `transients.txt` fixture went). Reuse (2), `ImportKind::folder()` for the folder names, skipped: it adds a function for two literals that were spread before. Simplification: the guided.rs alias constants went (one pair in app.rs, `PICKS` private); the Kotlin probe left the `try` (it catches its own errors); `pick_with_its_copy` and its test went: with one name per pick only a copy stalled 10 minutes can go missing, and Start then says "Couldn't start playback ... try again" (checked in ui.rs), so the scenario "A pick whose copy is gone says so" left the delta; one `FRESH` constant holds the 10 minutes and its reasons. Efficiency: clean. Altitude (1, 2) skipped: a folder of their own and an in-progress name move the problem rather than remove it (a copy killed mid-write still needs the age rule at start, and old `transient*` names still need the sweep), and would need a sixth review round; (3) done with the guard's removal; (4) the source test stays, as for every ui.rs wiring. Android suite: 400 passed.
- Emulator check (2026-12-16, MCP build): before the update the app held 175 MB of old copies (guided: transient.wav 93 MB, transient.ogg 80 MB; sounds: two); after install and start they were gone (329 MB to 162 MB). Ton-A.mp3 picked: `transient.<n>.mp3`; backdated, then a video without audio picked: refused with the no-audio message, Ton-A stayed selected and kept its copy, the video left none; Ton-B.ogg picked: the MP3 copy went, Ton-B selected and played (MediaPlayer started), session discarded. Not tried there: a bell-sound pick (same helper and call shape).

## Hand-over

Artifact: `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (debug, arm64).

Test steps on the phone:
1. Before installing, optionally note Meditate's storage use in Android's app info.
2. Install and open Meditate: the storage use drops by the size of files opened with Open File or imported earlier (their copies); every library file, star and bell sound is still there and plays.
3. Guided, Open File, pick an audio file: it shows and plays as before.
4. Open File again and pick a video without sound (or any file the app refuses): the message says so, the first file stays selected and still plays.
5. Import a bell sound (Bells, a sound chooser, Import) and a guided file in Manage Files: both import and play as before.

Proposed commit message:

```
android: picked-file copies no longer pile up

Every file opened with Open File or picked for an import stayed in
app storage as transient.<ext>, one per type, for good (#4: "the
user data grows"). Each pick now gets a copy of its own name; taking
a pick drops the older copies of its folder, and the app's start drops
those earlier picks left. A copy written in the last ten minutes, or
one a waiting pick names, stays. A refused or failed pick no longer
overwrites or deletes the copy the selection plays.
```
