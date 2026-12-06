# Names as written, a Log dialog that frees itself

## Why
#555: on Linux a name with "&" or "<" ("Rain & Thunder", "Work & Study")
shows as an empty row, because libadwaita reads row titles and subtitles
as markup. The user can't tell which row to rename or delete. #554: the
Log's Add/Edit Session dialog is never freed after it closes, because
its Label row's tap handler holds the dialog's navigation view.

## What Changes
- Every Linux row that shows a name the user chose shows it as written:
  the choosers (guided files, sounds, labels, presets with their label
  names, vibration patterns, interval bells' sound names), the sound and
  pattern rows of Setup's bells and of Edit Bell, Setup's starred presets,
  the Label row of Setup and of the Log dialog, and Stats' label totals.
- The Log dialog's Label row finds its view when tapped and holds its
  own row weakly; the dialog is freed when it closes. Nothing visible.
- Left out: rows that already escape names (Setup's guided row, the
  session summary, local folders) stay as they are; Android is not
  affected (Slint text is not markup).

## Decisions
- #555 covers every row with a user's name, not only the four choosers
  of the issue (Janek, 2026-12-06).
- Rows stop reading markup (`use-markup` off) instead of escaping each
  name, so the screen reader also hears the plain name (my call).

## Capabilities
### Modified Capabilities
- `names`: a name shows on Linux exactly as written.

## Impact
- Core: none
- GTK: guided.rs, sounds.rs, labels.rs, presets.rs, vibrations.rs,
  bells.rs, timer/imp.rs, data/ui/bell_rows.blp, data/ui/timer_view.blp, log/imp.rs,
  stats/imp.rs; test helpers in main.rs
- Android: none
- Translations: none
- Data: none
- Android build environment: untouched
- Docs: OPEN-ISSUES.md (#554, #555 leave the MM row)
