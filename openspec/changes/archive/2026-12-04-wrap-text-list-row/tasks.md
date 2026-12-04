# Tasks: wrap-text-list-row

Base: 9f2f276b8b816c7e970a6d57f42b190548613532; suites on it: meditate-core 1673, meditate-android 318 ok (2026-12-04, the same code tested just before the guided-log-wrap commit).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back; Janek "ja, nimm mit" 2026-12-04)
- [x] 2 Propose (approved: Janek "go" 2026-12-04; pre-build questions: fixed rows left out, Name row would be 72 px; inherit vs contain ListRow checked in the first build; my calls)
- [x] 3 Build (android 319; emulator below)
- [x] 4 Review (round 1: reviewer + /code-review, minor, fixed; /simplify done)
- [x] 5 Specs, docs, list (check-specs green; no doc names the changed patterns; OPEN-ISSUES and REFACTORING untouched)
- [x] 6 Verify and hand over (refactor: emulator checks; Janek "go" on the commit message 2026-12-04)
- [x] 7 Ship (deltas merged, archived, check-specs green)

## Review Focus
- A row with a tap, drag or drop area: the area still covers the whole row, the trash or switch in the layout still gets its own tap, the drop indicator still shows.
- Rows whose right padding depends on state (a missing starred file 4 px, a Local Folder file 4 px, a folder 12 px).
- The ListView rows (Local Folder, starred files) still take their height at their own width (the list measures rows unwrapped).
- A WrapText that sets its own `min-width` or `wrap` at the use site.
- Russian at 360 px: every page with a changed row looks as before.

## Tasks
- [x] T1 `every_wrapping_text_can_break_a_word`: every `wrap: word-wrap;` outside `WrapText` belongs to one of the three exceptions (or the note's TextInput); WrapText holds `wrap: word-wrap;` and `min-width: 0px;`; more than 70 WrapTexts. FAIL first, then convert.
- [x] T2 The tests that look for `wrap: word-wrap;` in one block (AppBar title, dialog title, bar, name lists, Log card label, the Guided rows test) read `WrapText` instead.
- [x] T3 `every_growing_row_is_a_list_row` (new): ListRow holds `height: max(64px, layout.preferred-height)` and the paddings; no `max(64px,` is left outside it (the fixed 64 px rows stay, see proposal); the Guided rows test's row list reads ListRows. FAIL first, then convert.
- [x] T4 Emulator, Russian, 360 px: Setup presets, Guided (current file, starred, none starred), Local Folder (folder and list view), interval bells, the preset chooser, Manage Imports, a switch row and an expander header: same look, taps, drags and switches work, long names grow.

## Build notes
- T1/T2: seven tests failed for the right reason before the change (no WrapText); 73 Texts became WrapTexts. Break check: one WrapText turned back into a plain wrapping Text fails the rule test.
- T3: `every_growing_row_is_a_list_row` and the Guided rows test failed before ListRow existed. SwitchRow inherits ListRow: Slint puts an inheriting component's children into the base's `@children` (it compiled and renders). Rows with a tap, drag or drop area keep their Rectangle with `height: <row>.height`; the Local Folder row's spacing 14 -> 12 px (decision).
- T4, emulator, Russian: Guided current file (three lines) and no-starred hint; a starred row (drop, tap and row areas 64 px, the same); Local Folder list and folder view (rows grow, star toggles on and off, tap area covers the row); Setup presets (drop and tap areas = row); preset chooser (drop, tap = row); Session page (SwitchRows, one two-line row grows, a switch toggles, a disabled row greys out); Bells page (switch rows, expander group headers). Not reachable without new data: Manage Imports rows (no imported file) and interval bell rows (none); both use the pattern checked on the Local Folder (TouchArea) and starred (RowDrop) rows.
- Non-test LOC vs base: main.slint -217, app.rs 0.

## Review round 1 (reviewer + /code-review; both found the same three)
- R1.1 (important, reviewer; nit, /code-review) The requirement promised every list row 64 px and growth; 56 px rows and fixed 64 px rows exist by decision. The sentence now names the 64 px rows with wrapping text and the fixed ones that keep their height. Fixed.
- R1.2 (minor, reviewer) The row test only counted ListRows: it also names SwitchRow and the six wrapped rows. Fixed.
- R1.3 (minor, both) The "in a ListRow" and "row grows" checks didn't prove the text sits in its own row: `in_list_row()` walks out through the enclosing elements; the 56 px rows keep the old binding check. Break check: the Folder row as a plain layout fails it. Fixed.
- No second round: the fixes are tests and spec wording only.

## /simplify (reuse, simplification, efficiency, altitude)
- S1 (reuse, simplification, altitude: all three) The ExpanderRow and ExpanderGroup headers were hand-made SwitchRows: both are `SwitchRow`s now. Visible: a disabled End Bell group (Stopwatch mode) greys its whole header like every other disabled switch row, not only its title. Emulator, Russian: Bells page as before, the Start Bell expands (64 -> 121 px) and collapses, the disabled End Bell row greys out whole. Done.
- S2-S4 (simplification) Stale comments: the two "same metrics" header lines, three "Grows when a long name wraps" lines over `height: <row>.height`, SwitchRow's note on its removed transparent background. Done.
- S5 (reuse, simplification) The wrap rule test computed WrapText's own span twice to skip it: the definition now counts as one skipped head. Done.
- S6 (simplification) The Guided test's Local Folder title anchor repeated the `lr-row` id check: gone. Done.
- Skipped (altitude): delete `in_list_row`, the row count and the id list. Review round 1 asked for exactly these (a row turned fixed-height with another ListRow added elsewhere passed the negative checks).
- Efficiency: clean (one extra Rectangle per tap/drag row, needed for the single `@children` slot).
- Non-test LOC vs base: main.slint -264, app.rs 0. Suites: core 1673, android 319; clippy CI form and Android target clean; check-specs green.
- Outside the change, found by /simplify: the Manage Imports row's subtitle is a plain Text without wrap (main.slint, gm-row). Question for Janek at the hand-over.
- Manage Imports subtitle: Janek "mit hineinnehmen" (2026-12-04). Test first (`long_names_wrap_and_rows_grow`, FAIL), then a WrapText; android 319 ok. New delta: guided.

## Hand-over
- Suites: core 1673, android 319; clippy CI form and Android target clean; check-specs green. Emulator checks above. Device test: none needed (layout only, emulator).
- Commit message:
  android: share the wrapping text and the list row as components

  The wrapping text (wrap plus min-width 0) was written out 73 times and
  the 64 px list row that grows with its text twelve times. WrapText and
  ListRow in main.slint hold them once, and the expander headers reuse
  SwitchRow; the Slint library is untouched. Visible: the Local Folder
  rows use the 12 px spacing of every other row, a disabled End Bell
  header greys out whole like every disabled switch row, and the Manage
  Imports subtitle wraps instead of pushing the row's buttons out.
