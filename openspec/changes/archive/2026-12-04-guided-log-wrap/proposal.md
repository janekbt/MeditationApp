# guided-log-wrap

## Why
OPEN-ISSUES #462 (batch T): on a 360 px phone the Guided Setup cuts
"Tap Open File then Import File, or star a file in Manage Imports" and
a long current file name with "…", and the Log's day header (date and
"3 sessions · 1h 4m") neither wraps nor shrinks, so a long language
can cut it. The rule is that every text shows in full.

## What Changes
- Android only: the three texts wrap; the two Guided rows keep 64 px
  as their minimum and grow with the text. The Starred Files rows and
  the Local Folder rows, which wrapped but stayed 64 px, grow too.
  A word without spaces breaks in every wrapping text of the phone app
  (names, subtitles, Log cards) instead of pushing the row's buttons
  out, except the Stats tiles and side-by-side buttons; the Setup
  preset subtitle wraps too. Wording and translations
  stay. GTK already wraps these rows.

## Decisions
- All of #462, not only the starred-files hint (Janek, 2026-12-04).
- The starred and Local Folder rows with the same cut, found by review, go in too (Janek, 2026-12-04).
- A name without spaces breaks in all name lists, found on the emulator (Janek, 2026-12-04).
- No new Slint component for the rows (Janek, 2026-12-04: no new components to carry across Slint versions).
- The "No starred files" title and the Local Folder "Folder" title wrap
  too, in the rows this change makes grow (my call).

## Capabilities
### Modified Capabilities
- `guided`: the Guided Setup rows and the file rows show their text in full.
- `log`: the day header shows in full.
- `presets`: the Setup preset subtitle wraps.
- `appearance`: a long word breaks instead of pushing a row's buttons out.

## Impact
- Core: none
- GTK: none
- Android: `ui/main.slint`; in `src/app.rs` the source tests `the_guided_rows_and_log_headers_wrap` and `every_wrapping_text_can_break_a_word` (new) and `long_names_wrap_and_rows_grow` (extended)
- Translations: none
- Data: none
- Android build environment: untouched
- Docs: OPEN-ISSUES.md (#462 out)
