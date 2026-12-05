# Tasks: android-previews-editor

Base: b65926a4; suites on it: meditate-core 1690, meditate-android 358, green (2026-12-05); GTK 205 green at the same commit.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back, Janek "go" 2026-12-05)
- [x] 2 Propose (approved: Janek "go" 2026-12-05)
- [x] 3 Build (android 359; clippy Android target clean)
- [x] 4 Review (three rounds: reviewer + `/code-review high` each; rounds 2 and 3 minor or pre-existing only, fixed; `/simplify` after round 2 and after round 3, applied)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: #416, #420 out, P13 row `#396, #433`, #369 points at the new names, three hardware checks; OPEN-ISSUES: #552 into FF)
- [x] 6 Verify and hand over (core 1690, android 361; clippy CI form and Android target clean; emulator checked; non-test lines -130 vs base; refactor package: commits after the simulated tests and Janek's go on the message)
- [x] 7 Ship (deltas merged into bells and vibration; archived; Janek "go" 2026-12-05)

## Review Focus
- A preview whose item is deleted on another device before the tap (pattern gone, bell file missing): "Playback failed", the row shows Play.
- Two taps in quick succession on different rows, and on the same row: one plays, or none; the old end timer must not reset the new row.
- A page closed or a session started while each kind plays (`stop_all_previews`): sound and vibration stop, every row shows Play.
- The Volume row released twice on the same slot: the second release restarts the bell (it is not a toggle), the first one's end does not reset the pill.
- The editor: Save or Cancel while previewing; a preview started, then the points changed (the preview keeps playing the old curve, as today).
- A session's vibration cue with a lead-in: it still waits for the sound and is dropped when Stop came first.
- The x labels after: open (new and edit), a resize, a duration change that clamps the points, a points change; not after a drag or a Bar/Line switch.
- No strings, no translations, no data touched.

## 1. Previews (#416)
- [x] 1.1 `vibrate_pattern(app, &p) -> u32` for the editor, the pattern chooser and `dispatch_effects`. Files: `src/ui.rs`. Proof: existing suite.
- [x] 1.2 `PreviewKind { Bell, Pattern, Editor }`, `toggle_preview`, `stop_preview(ui, kind, only)` (`only`: a deleted item stops its own); `VE_PREVIEW_GEN` and `ve_stop_preview` go; the editor's toggle reads its points from the window. Files: `src/ui.rs`. Proof: existing suite (`a_preview_that_cannot_play_says_so`, the chooser toggle tests) with the moved text.
- [x] 1.3 The Volume row on a `PreviewToggle`; `VOLUME_PREVIEW_GEN` goes. Files: `src/ui.rs`. Proof: existing suite.
- [x] 1.4 `stop_guided_preview(ui)` for Back, Delete, the row tap and `stop_all_previews`. Files: `src/ui.rs`. Proof: existing suite.

## 2. Vibration editor (#420)
- [x] 2.1 Labels apart from the curve: `ve_rebuild_labels` runs from open, the size, duration and points handlers only. Files: `src/ui.rs`. Proof: `a_drag_rebuilds_only_the_curve` (new, source: the drag and kind handlers call `ve_rebuild_curve` and not `ve_rebuild_labels`). Expected: FAIL then PASS.
- [x] 2.2 Save stores `ve_transient_pattern`; `ve_kind`/`ve_kind_index`; `ve_inner`; the drag callbacks lose the size; `write!` for the paths. Files: `src/ui.rs`, `ui/main.slint`. Proof: existing suite.

## Notes
- Pre-build questions (fresh agent, 2026-12-05): none open. Noted for the build: the Volume release calls `stop()` then `request(slot)` (a restart, not a toggle), the Lead-in test calls `request`; the Volume row keeps no failure notice (unchanged); the editor uses one fixed id; `dispatch_effects` looks the pattern up before the lead-in wait and calls `vibrate_pattern` in the timer; the open handlers build the labels themselves (the size callback doesn't fire again at the same width); the inset written in Slint is #471's, out of scope.
- Built (2026-12-05): `a_drag_rebuilds_only_the_curve` failed first (no label builder of its own), then passed. The source tests that pinned the moved text now pin the new helpers: `a_deleted_bell_takes_its_file`, `deleting_a_guided_file_stops_its_preview`, `a_bell_vibrates_when_its_sound_starts`, `a_preview_cut_short_shows_play_again`, `a_preview_that_cannot_play_says_so` (now all three toggles, and a pattern gone plays nothing).
- The editor's preview reads its points from the window (`ve-intensities` is the editor's model), so `ve_transient_pattern` serves Preview and Save without the model handle; Save trims the name inside it.
- The x labels' divisor is `n.max(2) - 1`, the same as the old `(n - 1).max(1)` for every n ≥ 1, and safe at 0.

## Review round 1 (reviewer + `/code-review high`)
- Reviewer (minor): the pattern delete stopping only its own preview and the Volume row's restart on a second release had no test: `pattern_delete_tap_confirms_and_offers_undo` and `a_preview_cut_short_shows_play_again` now pin both.
- code-review (nit): a new pattern's chart kind wrote the chip index by hand: through `ve_kind_index`.
- code-review (nit, accepted): deleting a pattern no longer stops a Volume-row bell ringing under the chooser (opened from the interval bell editor); it rings to its end, a few seconds. That is the decision "only its own preview"; proposal corrected (it claimed nothing differs).
- code-review (pre-existing, Janek: fix here, 2026-12-05): the Volume row said nothing when its bell couldn't play. Bells delta, task 3.1.
- code-review (pre-existing, Janek: fix here, 2026-12-05): the editor's Preview cut a chooser preview's buzz but its row kept Stop. Vibration delta, task 3.2.

## 3. Found in review
- [x] 3.1 The Volume row's bell that can't play says "Playback failed" (as the toggles). Files: `src/ui.rs`. Proof: `a_volume_preview_that_cannot_play_says_so` (new). Expected: FAIL then PASS.
- [x] 3.2 Starting the chooser's or the editor's pattern preview stops the other one (they share the motor). Files: `src/ui.rs`. Proof: `previews_on_one_output_stop_each_other` (new). Expected: FAIL then PASS.
- Built: both new tests failed first (no notice; no `shares_with`), then passed. android 361; clippy Android target clean.

## Review round 2 (fix reviewer + `/code-review high`)
- Reviewer (minor): the bells scenario named a Play button the Volume row doesn't have: "shows no Stop".
- Reviewer (minor): the Volume test now also pins that the check comes before the Stop pill shows.
- code-review (pre-existing, fixed): a pattern with nothing to buzz (no points, from a sync or an import) showed Stop for its length in silence. `vibrate_pattern` returns 0 then, so "Playback failed" shows (bells scenario "A sound whose file hasn't arrived yet": a pattern that cannot play). Test first: `a_preview_that_cannot_play_says_so` extended, failed, then passed. A failed JNI call still only logs (the haptics bridge returns nothing; out of scope).
- code-review (nit): the Volume row's reset of its toggle says why, with `let _ =`.
- Round 2 found minor and pre-existing items only: fixed, no more rounds.

## /simplify (four agents)
- Reuse, simplification, altitude (all three): the Volume row wrote the toggles' start, failure, end and stop out again. Now a fifth kind, `PreviewKind::Volume(slot, volume)`; a release stops it first, so it rings again rather than toggling; `stop_volume_preview` is `stop_preview` of that kind, `stop_all_previews` one loop.
- Altitude: the Pattern/Editor pair stood in for "same output". Kinds on one output (motor or speaker) now cut each other: `on_motor()` decides that, `silence` and `when_ends` too. Behaviour this adds, UX better: a bell chooser preview and a Volume-row bell now stop each other's Stop pill as they already cut each other's sound.
- Efficiency, simplification: the motor was cancelled two or three times per start. The start path no longer silences on its own; `play` cuts what played on its output (`audio::stop` for a sound, `vibrate_pattern`'s cancel for a buzz).
- Simplification: `ve_inner` takes the plot size as Rust holds it; `ve_x` takes the inner width.
- Skipped, altitude: the guided preview onto a `PreviewToggle`. Its end comes from the player's own events (ended, failed, focus lost), not a timer; a toggle would only keep a second copy of the playing id next to the row's.
- android 361; clippy Android target clean.

## Review round 3 (fix reviewer + `/code-review high`, on the /simplify fixes)
- Reviewer (minor, pre-existing): deleting a sound left a Volume row ringing it (bells "Deleting a sound stops its preview"). The delete stops the Volume kind's preview of that sound too; test first (`a_deleted_bell_takes_its_file` extended, failed, then passed).
- code-review (pre-existing, rejected in part): a pattern drawn flat at 0% shows Stop for its length: that is the pattern the user made, played as silence, like a silent sound. A phone without a vibrator (or a failed JNI call) is a real silent failure, but needs `vibrateWaveform` to report back (a JNI signature change): OPEN-ISSUES #552, batch FF.
- code-review (nit, rejected): the "one preview per output" rule in core. It is about Android's outputs (one audio slot, one motor); Linux keeps one preview button for every kind (`preview_button.rs`), so there is no shared decision to lift.
- Round 3 found minor and pre-existing items only: fixed or answered, no more rounds. `/simplify` ran before this round; its fixes were what this round reviewed, and the one line added since (the delete) is the same call as the Bell line above it.

## /simplify after round 3 (four agents, on the delete line)
- Efficiency, reuse: clean.
- Simplification and altitude: the stop placeholder `Volume(None, default)` was written three times, and each delete named its kinds by hand. Now `PreviewKind::volume()` and `stop_previews_of(ui, id)` (every kind, stopping only that id): the sound and pattern deletes both call it.

## Verify (2026-12-05)
- core 1690, android 361 green; clippy in CI form (core + android lib, -D warnings) and for the Android target clean; GTK untouched (205 at the base).
- Non-test lines: ui.rs and main.slint -423 +293, so -130 vs the base.
- Emulator (API 35, headless, Russian), debug APK with MCP built 2026-12-05 23:39: pattern chooser: Play shows Stop, another row takes over, Stop stops, a 3 s pattern reverts on its own after 3 s. Editor: the curve sits on the dots; a drag moves one point (snapped) and leaves the x labels; Bar draws the steps; Points 8 and Duration 21 rebuild the labels (0.0 to 2.1 s). A chooser row playing, then the editor's Preview: the row shows Play at once, the editor shows Stop and reverts after 2 s. Volume row: a release shows Stop while the bell rings, Stop ends it. (A system "not responding" dialog of the emulator ate the first taps; closed, then all of the above.) The edited bell was cancelled, not saved.
- Hardware-only checks: REFACTORING.md "Hardware tests after the refactoring", three android-previews-editor lines.

## Commit message (proposed)
android: one preview protocol, vibration editor cleanup (P13 part 2b)

The bell chooser, the pattern chooser, the vibration editor and the
Volume row run one Play/Stop protocol over core's PreviewToggle; their
two hand counters go. Previews on one output (speaker or motor) stop
each other's Stop; a deleted sound or pattern stops every preview of
it. One vibrate_pattern for previews and session cues; a pattern with
nothing to buzz and a Volume bell that can't play say "Playback
failed". The vibration editor builds its x labels only when the
length, the points or the width change, Save stores the pattern the
preview plays, and the inset and chart-kind math are written once.

REFACTORING #416, #420; #552 (no vibrator) onto OPEN-ISSUES.
