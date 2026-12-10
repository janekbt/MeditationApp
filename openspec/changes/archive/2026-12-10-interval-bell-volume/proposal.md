# Interval bells show their volume (#28)

## Why
Changing a bell that a preset rings saves a copy, so the preset keeps
the old one. Bells that differ only in volume then look the same in the
Interval Bells list: same time, same sound.

## What changes
Each row's line under the title names the sound and the volume, as
"Kansho · 80%", in the Interval Bells list on Linux and on the phone.

## Where it reaches
- GTK `bells.rs` (`build_bell_row`), Android `ui.rs`
  (`populate_interval_bells`); `main.slint` row field renamed
  `sound` → `subtitle`.
- Translations: none new; "{n}%" (Linux) and "{}%" (phone) exist in
  all nine languages.
- Core: `format::keep_numbers_with_units` (a space after a digit becomes a no-break space). No schema, sync or build-environment change.

## Decisions
- The maintainer: "go" on the say-back (2026-12-10).
- My call: " · " as separator and sound first, as every other subtitle
  in both apps; the editor and Setup's bell rows stay (they show a
  volume slider already).
- The maintainer: no code for an unreadable sound library; that case keeps today's path untouched.
- The maintainer (2026-12-10, after the emulator showed "… · 80" / "%"
  at 360 px in German): keep a number with its unit, in the line and in
  the bell's title too ("+5" / "Sek." split before this change). Done in
  code, one core function both apps call, so no translation changes.
- /simplify: preset subtitles' minutes and bells get the same no-break space (the same split, a few rows up the same screens).
- Dropped: showing the volume elsewhere, telling copies apart by name.
