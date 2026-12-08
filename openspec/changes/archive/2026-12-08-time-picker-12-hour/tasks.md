# Tasks: the time picker's 12-hour clock and keyboard mode (#473)

Base: 095670b1921ca91512af446206174b7535554305; suites on it: green
(core 378 + android --lib 1736). GTK not run: nothing of it changes.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-08)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`, round 1), then `/simplify`: all four angles clean, nothing changed
- [x] 5 Specs, docs, list (third_party/README both PRs and their tests; OPEN-ISSUES #473 out, GG line; check-specs green; the delta merges at archive)
- [x] 6 Verify and hand over: emulator checks done (Build log 1.3); maintainer approved on them (2026-12-08)
- [x] 7 Ship

## Review Focus
- #14853's drag code fed a 1..12 hour (`clock_value`) instead of 0..23 -> #14853's own Slint test (`tests/cases/input/material_time_picker.slint` on branch material-time-picker-drag) runs against the merged file too (1.1).
- Midnight and noon on the 12-hour dial -> the #15417 test covers 12 AM and 12 PM.
- 24-hour clock unchanged except keyboard mode -> both tests run with 24 hours too; emulator check 1.3.
- Back with the picker open (#549 workaround in main.slint) -> unchanged; emulator check that Back still closes the picker.
- Old database, sync, other languages: not touched (a picked time is saved as before).

## 1. The merged time picker
- [x] 1.1 In a Slint worktree on material-time-picker-drag, put #15417's test file next to #14853's and run both on the unchanged #14853 file first. Proof: #15417's test fails (AM kept on the dial), #14853's passes.
- [x] 1.2 Merge #15417 onto `material-1.0/ui/components/time_picker.slint` (git merge-file, base = 5d90cff5e~1), resolve the one conflict as in the proposal; copy it into the worktree; both tests pass on the interpreter, Rust and C++ drivers; in #14853's test the two 12-hour hour-field expectations ("0" at 0:30, "15" at 15:30) become "12" and "3" in the worktree only. Proof: test output; `diff` of our file against the worktree's is empty.
- [x] 1.3 Meditate: core + android --lib tests, CI clippy, a debug MCP APK with a new timestamp; emulator: the three scenarios, plus Back closes the picker and the 24-hour dial.

## Builder's questions (fresh agent, 2026-12-08), my calls
- #14853's test asserts the old hour field ("0", "15"): changed in the worktree only, as local proof; the upstream PRs stay as they are (whichever merges second adjusts it).
- `index_of_hour`: #14853's `hour == 0` ternary is dead after #15417's early 12-hour return; back to `return 12`, as #15417 alone has it.

## Build log
- 1.1: worktree ~/.cache/slint-pr/merge-probe (branch merge-probe off material-time-picker-drag). #15417's test on the #14853 file, Rust driver: fails at its first assert, (8, 45) instead of (14, 30): the typed time dropped. #14853's test passes.
- 1.2: `git merge-file` gave one conflict (the dial item's accessibility), resolved as in the proposal; `index_of_hour` back to `return 12`. #14853's test: the 12-hour "0" and "15" expectations now "12" and "3" (worktree only; the 24-hour "15" stays). Both tests pass on interpreter, Rust and C++ drivers. Our file `cmp`-equal to the worktree's.
- 1.3: core 378 + android --lib 1736 green; CI clippy -D warnings clean; debug MCP APK 17:41. Emulator (slint-api35, 12-hour): an 11:06 AM session, PM tapped (11 stays), dial 2: "02" PM, OK: 2:06 PM, saved, Log 2:06 PM. Reopened: 02, PM selected, dial marks 2. Keyboard: 7 and 05 typed, AM then PM, OK: 7:05 PM, Log 7:05 PM. 24-hour: Log 19:05, dial with the inner ring as before, keyboard 8 and 30: 08:30. Back with the picker open closes it, Edit Session stays.

## Review round 1 (our reviewer + /code-review)
Both: the merge is #14853 plus #15417 exactly; nothing new from merging.
- Not fixed (maintainer, 2026-12-08: "only the PR"): with the 12-hour clock a typed hour of 0, 13+ or an empty field is taken as 12 AM/PM on OK. Part of #15417 as is (its description lists it as out of scope: OK doesn't call `ok_enabled()`); before, keyboard mode ignored every typed time.
- Not fixed (maintainer: "seconds don't matter"): a pick sets the session's seconds to 0; as before the change, invisible.
- Not fixed: Clock's 12-hour branches for 13..23 are dead after the merge; kept so the file stays #14853 + #15417.
- Not fixed: the hour/minute fields' accessible labels "hour"/"minute" are untranslated; upstream, before this change.
- Done in step 5: README names both Slint tests to re-run on the next Material refresh.

## Hand-over
- Non-test lines: time_picker.slint +37 -34 (the merge); docs aside.
- APK: meditate-android/android/app/build/outputs/apk/debug/app-debug.apk (MCP debug, 17:41, emulator only).
- Proposed commit message:
  android: the time picker keeps AM/PM and the typed time

  Takes Slint PR #15417 into material-1.0's time picker on top of #14853:
  with the 12-hour clock a dial pick keeps AM/PM, a PM time opens as PM
  with 1 to 12, and keyboard mode returns the typed time (24-hour too).
