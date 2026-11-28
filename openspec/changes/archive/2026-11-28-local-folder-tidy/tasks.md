# Tasks: local-folder-tidy

Base: acfdca8. Suites at base: core 1623 + integration, GTK 204, Android 310 green (local-folder-run's last run). Non-test lines at base: 58,740.

## Loop
- [x] 0 Skills: `/ponytail ultra`, `slint:slint` (loaded this session)
- [x] 1 Understand: Janek chose "Jetzt nachziehen" for #538-#542, with smaller code as the goal
- [x] 2 Propose (Janek "go" 2026-11-28, after: behaviour may change if the UX stays as good; worse is asked first)
- [x] 3 Build (2026-11-28): core 1623 + integration, GTK 204, Android 310 green; clippy GTK+core and Android target clean; non-test lines 58,740 -> 58,694 (-46)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` (all its suggestions done here; a rare skip has its reason)
- [x] 5 Docs and the list
- [x] 6 Verify (suites, clippy, lines vs base; a short emulator check of the snackbar actions)
- [x] 7 Ship (2026-11-28: Janek "go"; archived, check-specs green)

## Review Focus
- A test whose claim changes says why here; the behaviour change is named at the hand-over.
- The refresh mark still clears exactly when a refresh ended (the tests of local-folder-run cover every path).
- Undo and Refresh on the phone's snackbar: each tap does its own action, a new notice drops the old action.

## Build notes
- One test claim changed with the phone's behaviour (below): `a_walk_that_cant_start_keeps_the_reads_running` is now `a_walk_that_cant_start_says_so_over_the_reads` (same assert: "Folder not reachable"). The tests that called `walk_failed` now end the walk as unreachable through `scan_done`: a tapped walk that finds the folder unreachable gives up its tap (said once as "Folder not reachable", not as "Folder refreshed" after a later walk), as `walk_failed` did, so `Run.unreachable` stays next to `run.tapped`.
- Behaviour changes on the phone (named for the hand-over; the UX is as good, it now matches Linux): a walk that can't start drops the reads still running, as an unreachable walk does on Linux, so a file read then isn't reported as unreadable and is read again by the next walk; and a tapped refresh that can't start says "Folder not reachable" at once instead of after those reads.
- The mark tests settle the job before asking `walk_at_start` (`walks_at_start`), as the apps do after every change; the other tests settle on a throwaway database (`settle`).
- Android's start check now runs in `build_ui`, so also after an activity recreate; it only walks while a refresh is marked open, so at most one quiet walk more (my call, the UX is the same).
- The Start lookup stays in the shell: a core function for it would add lines, not remove them.

## Review round 1 (2026-11-28: our reviewer and `/code-review`)
Fixed:
- A. Reviewer: the unreachable branch now gave up every tapped walk's tap, also on Linux, so a tap made during that walk ended with no message. It keeps the tap made meanwhile (`run.tapped = again`). `a_tap_during_an_unreachable_walk_still_reports`.
- B. Reviewer: the phone's behaviour changes are named above; REFACTORING.md lost #538-#542; local_guided_files.rs's own helpers are `sized`/`walk` on top of `test_helpers::scanned`; the start walk sits above the recovery comment; the stale `snackbar-show-undo` comment and the `scan` alias are gone.
- C. `/code-review`: a new folder's refresh mark could be cleared by a `settle` right after `folder_chosen` (`clean` left from the old folder). `folder_chosen` resets `clean`. `a_new_folder_keeps_its_refresh_mark`.
- D. `/code-review`: the snackbar's action ran Refresh whenever no Undo was pending; it now goes by the label it shows. `walk_finished` no longer copies the unread list to keep the error for its match. The process rule went with an AGENTS.md doc-map line ("A refactor done"), and the skill and AGENTS.md change ship in their own commit.

## Review round 2 (2026-11-28: fix reviewer and `/code-review`)
- Fix reviewer, minor: the snackbar's label routing gets a source check in the existing handler test; the test renamed as above.
- `/code-review`, minor: `an_unreachable_folder_reports_no_refresh` now drives the phone's can't-start case through `walk_finished(&db, &FolderScan::Unreachable)` instead of repeating a block; the `local_scan` comment says when the page shows it.
- Set aside (`/code-review`): the label comparison (a language change recreates the activity, so the label and `Tr` never differ while a notice shows); "Save failed" when the chosen folder can't be read at a walk that can't start (the failure is told; `again` is always false there, nothing tapped in between); the start check once in `build_ui` (`open_database` and the app handle are set before it, checked); a tap whose reads are dropped by a later untapped walk that can't start (pre-existing silence, unchanged); the #540 Start lookup bullet (Janek approved "#538-#542 out" with the lookup staying in the shell, which is the shorter code); GTK `notify` without a database (the database is set once at start and never taken away).
- Round 2 found only minor points: fixed without a third round, as the rules say.

## /simplify (2026-11-28, four agents; every suggestion done)
- Reuse: `guided.rs`'s helper calls `test_helpers::found`; tests in local_guided_files.rs whose size and date don't matter use `found` too (`sized`/`walk` stay for the three that compare them).
- Efficiency: neither app takes the database lock for `settle` while the job runs.
- Simplification: `take_all` is `next_read` in a loop (one rule for "wait for the old version's read"); `finish_read` has one `length_done` and one match; `walk_finished` ends with one match on the save error.
- Altitude: `scan_done` takes the database result by reference (`Result<&Option<..>, ()>`, the base's `Ok`/`Err` meaning in the tests, no list copy, no split); the snackbar action goes back to "no pending Undo means Refresh" (`show_notice` commits any Undo before Refresh is shown, so the label compare added in round 1 D bought nothing; its source check now pins the Refresh fallback); the tests' `settle` uses one database per thread.
- Skipped: none.
- Non-test lines 58,740 -> 58,689 (-51).

## Commit messages (proposed)
1. spec: refactor list only shrinks

/simplify's suggestions are done in the change itself, also a
behaviour change that keeps the user's experience as good; one that
makes it worse is asked first, and only a plainly wrong one is
skipped. No new refactor item goes onto REFACTORING.md.

2. core, gtk, android: the Local Folder refresh tidied

Android ends a walk that can't start the way Linux ends an
unreachable one, the refresh mark is cleared in one place (when
nothing runs any more), the start check runs once when the window is
built, and the phone's snackbar has one action button for Undo and
Refresh. A tap made during an unreachable walk still reports. Tests
share one Local Folder file helper. -51 non-test lines.

REFACTORING #538-#542.

## Tasks
- [x] 1 #540 `scan_done` shape
- [x] 2 #539 mark cleared in `settle(db)`
- [x] 3 #538 one unreachable path on Android
- [x] 4 #540 start check once in `build_ui`
- [x] 5 #542 one snackbar action
- [x] 6 #541 shared test helpers
