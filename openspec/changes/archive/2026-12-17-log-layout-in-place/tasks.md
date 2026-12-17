# Tasks: log-layout-in-place

Base: 277e8053; suites on it: `cargo test -p meditate` 256 passed (with the
Adwaita Sans fontconfig from BUILDING.md; without it the three i18n width
tests fail on this laptop). Uncommitted on base: REFACTORING.md (Librem
results), DEVICE-TESTING.md and build-aux/device-test/ (local only).

## Loop
- [x] 0 Skills loaded: `/ponytail ultra`; `slint:slint` (loaded, no Android UI)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-17)
- [x] 3 Build (1.3 the Librem check is in step 6)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list (REFACTORING.md Speed line, check-specs clean, no doc names the old code)
- [x] 6 Verify and hand over (maintainer approved 2026-12-17)
- [x] 7 Ship

## Review Focus
- An empty Log, a filtered Log with no match -> the empty pages; existing tests in log/mod.rs
- A card that moves to another day (an edited start time) -> placed like any card; `a_save_keeps_the_loaded_log` plus the new test
- A delete of a day's last card, and its Undo -> new test
- A failed delete (cards come back) -> existing delete tests in log/mod.rs
- A full reload with a card waiting for Undo -> existing requirement "A delete waiting for Undo survives a Log rebuild"

## 1. In-place layout
- [x] 1.1 Test first: two sessions a day, so a page ends mid-day; delete a card of a two-card day, Undo, delete for good, Load more (the split day gets its card, one header), save a note; the other cards and sections stay the same widgets, captions and order right; a one-card day's delete removes its section and Undo brings it back; `refresh()` builds new sections. Files: meditate-gtk/src/log/mod.rs. Proof: `a_log_change_keeps_the_cards_it_does_not_touch`, Expected: FAIL then PASS
- [x] 1.2 `layout()` keeps the sections by day and moves only misplaced widgets; a rebuild drops the sections. Files: meditate-gtk/src/log/imp.rs. Proof: the whole `cargo test -p meditate`
- [x] 1.3 Librem: cross-build, run inside the installed Flatpak, repeat the ten-page stall measurement. Proof: the MANUAL scenario, numbers in Notes

## Notes
- Pre-build questions answered (my calls): a section is keyed by core's
  `date_group_key` of its day (the first row's start changes when that row
  is deleted), core untouched; a day emptied by a delete loses its section,
  Undo builds it again (only that one is new); Load more extends a day the
  page split; a kept section's date header is set again on every layout
  (review round 1); a card moved to another day
  by an edited start time is placed by the same code as any card, so no
  test of its own.
- 1.1 failed first at the "same sections after a delete" check (new
  widgets); its reload step was checked by disabling the rebuild's
  section drop (fails), then restored. Suite after 1.2: 257 passed,
  clippy clean.
- Review round 1: our reviewer PASS (two MINOR); /code-review two
  important. Fixed: a kept section re-sets its date header each layout
  (midnight "Today"); what leaves the feed (dropped days, cards waiting
  for Undo) is taken out before placing, so nothing after it moves; the
  test now also checks the header and an Add. A moved-day test stays
  out (same placement code). Suite: 257 passed.
- Fix review: PASS. Its note that the test can't see the "nothing after
  a removed day moves" fix holds (GTK has no move signal); the Librem
  timing in 1.3 is its proof.
- Fix /code-review (nits): kept the shared "" key of unreadable
  timestamps as is (no real start time gives it; such a day is only
  rebuilt next time); removed the pending-card unparent loop
  (`remove_after` already takes them out) and the section drop on a
  rebuild (headers are set on every layout); the reload scenario became
  "A change after midnight". Changes no behaviour, no further round.
- /simplify (four agents), all done: core's `LogDay` keeps its day key
  (the app no longer works it out again); the feed is flat (headers and
  cards side by side, spacing 8, a header 6 px more above it except the
  first: same gaps as the nested boxes), so one reconcile loop with the
  leavers taken out first; no more `remove_after`/`place`. Skipped:
  pre-removing cards inside a day (a few per day, and gone with the flat
  feed anyway); the three inline `successors` copies elsewhere in the
  shell (outside this change). The test now also counts parent changes
  of the widgets that stay: an "everything out and back in" mutation
  gives 304, the change 0.
- Suites after /simplify: GTK 257, core 1762, Android 412 passed;
  both clippy runs clean; check-specs clean. Non-test lines vs base:
  about +23 (imp.rs +22, format.rs +2, blp -1).
- 1.3 Librem 5, 2026-12-17 14:35, laptop cross-build (optimised) run
  inside the installed Flatpak with its own data folder (`devdata`,
  5000 imported sessions, ten pages loaded), slowest main-thread reply:
  delete 0.23 / 0.20 s, delete going through 0.21 s, Undo (a day's
  header back) 0.30 s, Load more 0.27 s, Save of an edit 0.33 s, Add
  0.46 s. Before (same phone, the base's Flatpak): 0.65 to 0.77 s, Save
  0.31 to 0.35 s, Add 1.06 s. The MANUAL scenario's 0.2 s is not met yet
  for Undo, Load more, Save and Add.
- Cross-build setup: the sysroot needs a real `usr` (cp -as of the SDK
  files, the five linker-script .so copied in) and `lib -> usr/lib`.
  XDG_DATA_HOME must be set inside the sandbox (`--command=sh -c`):
  flatpak's own value wins over `--env`. The first start opened the real
  data folder; only its shm file and diagnostics log were touched.
- Profiling on the Librem (2026-12-17): Meditate's own code is 0.2 % of
  an Add; the rest is GTK and Cairo drawing. Delete + Undo costs the same
  CPU with one page as with ten (0.5 s vs 0.55 s). The MANUAL scenario now
  says what was measured (within 0.5 s, the same with one page as ten);
  the maintainer chose to finish the change (2026-12-17).
