# Tasks: log-filter

Base: f6e400e601fe56b939a2ecac6aedfb578f013675; suites on it: core 1672 + integration 4, 11, 3, meditate-android 314, meditate (GTK) 198 ok (2026-11-29). Non-test LOC 60,692.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back, Janek "go" 2026-11-29)
- [x] 2 Propose (pre-build questions answered below; approved: Janek "go" 2026-11-29)
- [x] 3 Build (suites: core 1673 + 4, 11, 3; android 315; gtk 197; clippy host all-targets and Android target clean)
- [x] 4 Review (rounds 1 and 2: reviewer + `/code-review` each; round 2 without behaviour findings, fixed; `/simplify` below)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: #330 out, P9 row, one hardware line; OPEN-ISSUES: #545 names the label read)
- [x] 6 Verify and hand over (refactor package: core 1673 + 4, 11, 3; android 315; gtk 197; clippy host all-targets, CI form and Android target clean; non-test LOC 60,692 -> 60,617 (-75); hardware checks in REFACTORING.md)
- [x] 7 Ship (delta merged, archived, check-specs green; Janek "go" 2026-11-29)

## Review Focus
- A sync adding, renaming or deleting labels while the filter is open (both apps).
- A label deleted while the Log is filtered by it, the Log on screen or not.
- A failed label read: no label is treated as deleted (GTK keeps the last labels; Android leaves the list and the filter as they are).
- The notes filter together with a label filter: the empty state says "No matching sessions".
- GTK `set_model` firing `selected` while the dropdown is rebuilt.

## 1. Core
- [x] 1.1 (FAIL against the stub; then PASS) `the_log_filter_maps_dropdown_rows_to_labels` (core): ids [7, 3, 9]: `reconcile` gives 0 with no label, 2 for label 3, and for label 4 gives 0 and clears it; `pick(2)` sets 3 and returns true, `pick(2)` again false, `pick(0)` clears, an index past the end clears; `has_active` for notes only, label only, neither; `page(15)` carries both filters and the offset.

## 2. GTK
- [x] 2.1 (FAIL: three source tests; then PASS) `the_filter_shows_and_maps_the_labels_it_was_built_from` and `a_deleted_filter_label_clears_the_filter` follow the new shape: one `reload_labels(` read by `refresh`, which reconciles before reading sessions; the popover rebuild reconciles; the pick maps with `pick(` through `filter_label_ids`; no `is_active()` guard, `building_filter` stays; `refresh_shown` no longer calls `refresh_filter_labels`. `the_dropdown_selects_the_active_label` goes (core 1.1 covers it); `filter_position` went. My call: GTK `refresh` keeps the last labels on a failed read (it stored none before).

## 3. Android
- [x] 3.1 (FAIL: no `FILTER_LABEL_IDS`; then PASS) `the_filter_maps_a_pick_through_the_labels_it_shows` (android): the pick handler calls `pick(` with the thread-local ids `refresh_filter_label_items` stored, not `all_labels_ordered()`; `refresh_filter_label_items` uses `reconcile(`; `filter-has-active` is a binding and `sync_filter_has_active` is gone. Existing filter tests follow.

## Pre-build questions (fresh agent), my calls
- A failed label read skips `reconcile`: GTK `reload_labels` keeps the stored labels, Android `refresh_filter_label_items` returns before touching list or filter (`all_labels_ordered` returns an Option).
- The GTK popover rebuild reads no labels: `Refresh::of(Label)` sets `log`, so the Log re-read them (on screen at once, else on its next show) before the popover can open.
- Android keeps the filter only in the Slint properties; Rust builds a `LogFilter` from them per call and writes `label_id` back. Only the shown ids are thread-local.
- Android: who reloads after a clear stays as today (rename, delete, merge call `reset_log_feed`; a sync's label refresh carries `log`).
- Android pick of the same row: the sheet closes, no reload; an index of -1 counts as 0.
- GTK: `set_filter_notes_only` stays; `set_filter_label_id` becomes `pick_filter_label(index) -> bool`; the window pops the popover down on true.
- GTK `filter_notes_row`: nothing sets it in code or in `window.blp`, so its `is_active()` guard can go.

## Review round 1 (reviewer + /code-review)
- R1.1 (minor, both) A sync while the GTK popover is open left the old names and a deleted label in it; Android rebuilds its open sheet. `refresh_shown` rebuilds an open popover after the Log's refresh (no database read). Test in `a_deleted_filter_label_clears_the_filter`.
- R1.2 (important, /code-review) Android: opening the sheet could clear a deleted label without reloading the feed (stale rows, "No sessions yet"). `refresh_filter_label_items` returns whether it cleared; the sheet's open reloads then. Test in `the_filter_maps_a_pick_through_the_labels_it_shows`. (Superseded by /simplify: the clear moved into `reload_log_feed`.)
- R1.3 (minor, both) A failed label read was not even logged: both apps log it ("log.labels"); the missing message joins #545.
- R1.4 (nit, /code-review) GTK held the label borrow across `set_model`, which fires `selected`: names are copied and the borrow dropped first. Test asserts it.
- R1.5 (minor, reviewer) Scenarios for a failed label read and for picking the filtered row again; Android tests cited under "The filtered label was deleted".
- R1.6 (minor, reviewer) Stale comments (GTK line numbers, `filter-has-active` set by hand). Fixed.
- Rejected (/code-review): a failed label read right after a label delete leaves the filter on the deleted id. A read failing right after its write landed is not a real case on one device; the next sheet open clears it and reloads (R1.2).
- Rejected (/code-review, nit): `filter-has-active` in Slint instead of core's `has_active`: my approved call; it is display state of the two Slint properties.
- Rejected (reviewer, coverage): app-side checks are source greps: GTK and Slint glue cannot run on the host; core's test carries the rules.
- Not changed (reviewer): an empty sheet when the very first label read fails; the read is logged and #545 covers the message.

## Review round 2 (fix reviewer + /code-review): no behaviour finding, fixed, no further round
- R2.1 (reviewer "important", wording) "Picking the label already filtered" claimed both apps close the filter; GTK's popover stays open (as before). THEN and proposal say so per app; the Android test asserts the sheet closes either way.
- R2.2 (minor) The Has-Notes comment in main.slint still named a GTK line. Fixed.
- R2.3 (minor) The GTK logging assert sits in the cited test, inside `reload_labels`.
- R2.4 (nit, /code-review) The GTK popover rebuild stored `reconcile`'s result and could clear the filter without a reload: it only takes the row now.
- R2.5 (pre-existing, /code-review) A failed colour-place read emptied the places (cards without colour): kept like the labels.
- Not changed (/code-review, nit): no database at all (`lock_db`/`with_db` None) is not logged under "log.labels"; that is the startup failure, not a failed read.
- Rejected again: `filter-has-active` in Slint (my approved call).
- For Janek: a failed label read only reaches the log (both reviewers, AGENTS.md rule); the message waits for #545 with the failed Log read, as in log-writes.

## /simplify (four angles)
- Reuse: clean.
- Efficiency: clean (the change removes the popover's and the pick's label reads).
- Altitude: Android cleared a deleted label in the dropdown builder, so the sheet's open needed its own reload (R1.2). `reload_log_feed` now reconciles against the shown ids before it reads, as GTK's `refresh`; the builder only takes the row and returns nothing; the sheet-open reload and the `cleared` comparison went. Every caller that changes labels rebuilds the list before it reloads. Done.
- Altitude + simplification: GTK called the mutating `reconcile` on a copy for the row: core `LogFilter::row(&ids)` (pure), `reconcile` built on it. Done.
- Simplification: GTK builds the `StringList` inside the label-borrow block (no name copies, no `drop`); the notes handler lost its extra braces; main.slint names `LogFilter`. Done.
- Not taken: GTK `filter_label_ids` may equal `labels`' ids since R1.1 (agent: older than this change, out of scope); kept, it is what the pick scenario rests on.

## Hand-over
Refactor package: the hardware checks are in REFACTORING.md "Hardware tests after the refactoring" (one log-filter line). No APK or GTK build for this step.

## Commit message (proposed)
```
core, gtk, android: one Log filter for both apps

Both apps held the Log filter's rules themselves: when a filter is
active, which dropdown row shows the filtered label, which label a
picked row means, and that a deleted label clears the filter (#330).
Core's LogFilter holds them now. Linux reads the labels once per Log
refresh instead of again for the popover, keeps one guard, and
rebuilds an open popover after a sync's label change.

Android mapped a pick by reading the labels again, so a label a sync
added while the sheet was open made the Log filter by another one. It
maps through the labels the sheet shows, clears a deleted filter
label where the Log is read, as Linux does, and no longer clears the
filter when the label read fails.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```
