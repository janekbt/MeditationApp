# Tasks: Starred Files move when they hold only local files (#29)

Base: d4836b4b6393d1679d8ff9df5b9616ab887b3cc7; suites on it: green (core 1737, android --lib 378).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (cause found from Janek's video: three local files, no imported one)
- [x] 2 Propose (approved: 2026-12-09)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list (check-specs green; no doc names the changed code; #29 is a GitHub issue, not in OPEN-ISSUES)
- [x] 6 Verify and hand over (steps run by me on the emulator at Janek's word; waiting for his go on the commit)
- [x] 7 Ship

## Review Focus
- Old database with unkeyed starred local files and no library file:
  first move keys them in name order, then moves -> scenario 1 starts
  from exactly that state.
- Presets and Manage Imports also call `key_between`: they only reach
  (None, None) with a single row, where a move is a drop on its own
  place and writes nothing -> no scenario.
- Sync: local keys never sync -> scenario 1 checks no event.

## 1. Tasks
- [x] 1.0 Base suites: core + android --lib, green
- [x] 1.1 `local_files_alone_move_on_the_first_try`: fails first, then the `key_between` fix
- [x] 1.2 `a_star_with_only_local_files_comes_last`: fails first, passes with 1.1's fix
- [x] 1.3 Emulator (API 35, MCP build with the fix, 19:43): four starred local files, no import; dragged the last onto the first: drop line on top, it stands first, also after Stats and back; dragged back down: it moves; three new stars appear last in star order, not by name
- [x] 1.4 Janek asked me to run the hand-over steps myself (2026-12-09): done on the emulator as 1.3; phone APK built (arm64, 19:42) at ~/.cache/meditate-29-phone-debug.apk

## Notes (pre-build questions, my calls)
- 1.1 starts from today's phone state: star x, y, z, then clear their
  `star_key` (SQL in the test), as on a database written before the fix.
- 1.2 stars x, y, then a: unfixed, name order puts a first.
- `key_between`: one arm `(lo, None)`, now unless the clock is behind
  `lo`; its doc comment's "None only for ..." line updated.
- Existing `a_newly_starred_local_file_comes_last` re-checked after the fix.
- Build: both tests failed first with the video's symptom (order unchanged; a sorted first), pass after the fix; full suites green (core 1739, android --lib 378), a_newly_starred_local_file_comes_last included.

## Review (round 1: our reviewer + /code-review)
- Fixed: the delta copied only the new scenarios under MODIFIED; it now
  carries the whole requirement.
- Fixed: test 1.2 also starts from unkeyed rows (an old database).
- Fixed (nit): `key_between`'s doc names neighbours out of order too.
- Rejected: a library file starred after local files sorts by its import
  time, above them. Unchanged by this fix (before it, unkeyed locals
  sorted after it too), and the spec's "comes last" is about local files;
  library keys sync, so changing them is a sync-visible change. Shown to Janek.
- Rejected (nit): a unit test of `key_between(None, None)` in order_key.rs;
  both starred_order tests fail without it already.
- No second round: the fixes touch tests, spec text and a comment only.

## /simplify
- Fixed: the tests moved to local_folder.rs next to their siblings and
  reuse `starred_setup` and `local` (the copied scan-and-star helper is
  gone); `unkey_locals` uses `test_helpers::sql`. Both re-checked: they
  fail with the fix stashed, pass with it.
- Fixed: `key_between`'s doc comment, no duplicate of the arm's comment.
- Skipped: a shared `unkey` for the two SQL lines (now one helper anyway).
- After: core 1739 + android --lib 378 green; clippy core --all-targets
  -D warnings clean; check-specs green.
- Non-test lines: +4 in order_key.rs (one arm with a match instead of
  two arms, plus a comment line).

## Hand-over
Test on the FP5 (debug APK, `adb install -r`):
1. Guided, Starred Files with only local files (as in the video): drag
   the last row onto the first. It stays at the top, also after leaving
   the page and coming back.
2. Drag it back down. It moves again.
3. Star another local file from the folder: it appears last.

Commit message:
    core: Starred Files move when they hold only local files

    With no imported file in Starred Files no row had an order key, and
    a key was only given next to a keyed neighbour, so a drop changed
    nothing and a new star sorted by name. With no neighbour the key is
    now the current time, as at the list's end.

    Fixes #29
