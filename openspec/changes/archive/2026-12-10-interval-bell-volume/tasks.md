# Tasks: interval-bell-volume

Base: 04d31deee3bb0bc46dcdceb9e535b5a01a98ee9b; suites on it: core 1753, GTK 247, Android 387 (2026-12-10)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-10, the maintainer "go")
- [x] 3 Build
- [x] 4 Review (rounds 1 to 3; our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list (no doc names the row line; #28 not in OPEN-ISSUES)
- [x] 6 Verify and hand over (the device checks went to REFACTORING.md "Hardware tests after the refactoring" at the maintainer's word, 2026-12-10)
- [x] 7 Ship

## Review Focus
- Unreadable sound names: no new code; the existing path stays as it is (the maintainer, 2026-12-10).
- A sound deleted: "Missing · 80%", from the existing name path; no new case.
- Another language: "{n}%" is translated in all nine (German "{n} %" etc. as the catalogue says); a long name plus volume at 360 px wraps as subtitles do today (emulator check in step 6).
- A synced volume change: the list rereads when shown, as for names today.

## Tasks
- [x] Linux: test `bell_pages_reread_names_when_shown` (80%), then the row subtitle
- [x] Phone: test `interval_bell_rows_name_their_volume`, then the row subtitle and the renamed field

- [x] Number and unit stay together: core `a_number_keeps_its_unit_on_one_line`, GTK title and row tests, phone pin

## Notes
- Step 6 found "80" / "%" split at 360 px (German, emulator, name of 14 m's); the maintainer chose to fix it and the title's "+5" / "Sek." too. Core `keep_numbers_with_units` test failed first; GTK title tests and the row test (now "Our Chime 2\u{a0}· 80%", English has no space before %) failed first; a mutation without the line's wrap made the row test fail; the phone pin failed first. Suites: core 1754, GTK 247, Android 388; clippy (three lines) clean.
- Build: both new tests failed first for the right reason (Linux: subtitles without the volume; phone: no volume in the line). `bell_pages_reread_names_when_shown` now expects "My Chime · 50%" / "Our Chime · 50%". Suites after: GTK 248, Android host 388; clippy (both lines and Android target) clean.
- Cold read (fresh agent), my calls:
  - The join stays in each shell, as every other " · " subtitle there (`preset_subtitle.rs`, `ui.rs` texts.join); a core helper for one filter-join is more code than it saves.
  - `bell_pages_reread_names_when_shown` checks the list row whole, with the volume written by hand ("My Chime · 50%" style, the default volume), so the rename check keeps its exact compare.
  - The phone test pins both `ui.rs` (the volume through `invoke_percent`) and `main.slint` (the row shows `item.subtitle`, no `item.sound` left).
- The "duplicates" in #28 is the copy a preset-rung bell gets on edit (`edit_interval_bell`, by design, with its toast); it stays.
- Reviews (round 1, our reviewer and /code-review): no bug. Fixed: the phone test's negative check was too broad; the two long subtitle lines split into `sound` / `volume`. Rejected: volume alone when the library is unreadable (the maintainer: no code for that case); the join in core (each shell joins its own subtitles, one `format!` each). Open for step 6: "80 %" (de, es, fr, ru) splitting across lines at 360 px, emulator check.
- /simplify: the separate Linux two-bell test dropped, the existing rename test now rings at 80% and checks "My Chime · 80%"; the phone test pins only `invoke_percent(` and `item.subtitle`. Efficiency, reuse, altitude: nothing.
- Fix review (round 2), /code-review: the glue ran over the user's sound name too ("Bowl 2\u{a0}Deep"); now only the volume is glued, the row test expects "Our Chime 2 · 80%". In English "{n}%" has no space, so on Linux the volume's glue shows only in de, es, fr, ru; the core test covers the function, the call is one line read in review. Rejected: two spaces or a unit before the number (no catalogue has that); the join in core (as round 1). Slint and Pango keeping U+00A0: emulator check in step 6.
- Fix review (round 2), our reviewer: Polish "W 120. minucie" and Russian "На 5-й минуте" missed (a dot or ending before the space). Now the space after any word holding a digit is kept; core test has both, it failed first. Unit before the number (es "minuto 5", pt_BR): left out and the requirement says so; gluing both sides would turn a whole title into one unbreakable block.
- Fix review (round 3), our reviewer: the core test fed a whole row line (gluing the name, the use round 2 removed); now "80 %". Kept: no GTK test fails without the volume's glue, since English "{n}%" has no space and GTK tests can't switch language; a source pin is what the /spec rules forbid for host-runnable code, so the call stays a one-line read (both reviews saw it).
- Fix review (round 3), /code-review: a no-break space a translator wrote kept the number's word open and glued the next space ("5\u{a0}min, +30 s"); any whitespace now ends the word (core case failed first). Slint struct comment names `subtitle`; the phone pin also checks the "{sound} · {}" order. Rejected: gluing unit-first languages (es, pt_BR "At" titles), outside the requirement on purpose.
- /simplify (after round 3): the phone's title wrap moved to its one call (no wrapper fn); GTK keeps `bell_title` wrapping, since its tests find rows by that title. Done from the altitude agent: preset subtitles keep "10 min" / "3 bells" together too, in both apps, label names untouched (GTK test and phone pin failed first). Skipped: the join in core (decided), a shared GTK percent helper (two one-line uses). Efficiency, reuse: nothing. Suites: core 1754, GTK 248, Android 389; clippy (three lines) clean.

## Step 6 hand-over (2026-12-10)
- Suites: core 1754, GTK 248, Android host 389; clippy (both lines and Android target) clean; check-specs green. Non-test lines about +20 against the base (one core function, the volume in two rows, the glue calls).
- Emulator (API 33, German, 360 px): the list reads "Singing Bowl · 50 %"; a long name wraps in full; at the length that split "80" / "%" before, "80 %" moves down whole; "+5 Sek." moves down whole in the title; the no-break space shows as a space; preset row "15 Min · Meditation".
- Laptop (throwaway widget test, not kept; German catalog from the build tree, 360 px window, off screen on Broadway; pictures in `~/.cache/meditate-test/gtk-before.png`, `gtk-after.png`): row "Alle 120 Sek. ±1 Min., +5 Sek." / "Tiefe tibetische Klangschale vom Dachboden · 80 %", the line wraps in full with "80 %" whole. A preset rang the bell; the volume slider in the bell's page set to 30, back: two rows, "… · 30 %" (the edited copy, on) and "… · 80 %" (the preset's, off, as before this change); the database holds 30 and 80.
- Phone, by hand on the emulator (German, 360 px): preset "Abend" saved from Setup (rings all three bells); Manage Bells, the second bell, volume slider dragged to 85, Speichern: the list shows "Alle 9 Min. +/-30 Sek." / "Singing Bowl · 85 %" (the edited copy, on) and below it the same title with "Singing Bowl · 50 %" (the preset's, off); the database holds 85 and 50.
- Artifacts: GTK `meditate-gtk/builddir/src/meditate` (12:57); phone APK `~/.cache/meditate-test/interval-bell-volume-phone-debug.apk` (12:58, arm64 debug).

Test steps for the maintainer:
1. Laptop and phone: Bells, Manage Bells (phone) / Interval Bells (laptop): each row reads its sound, " · " and the volume.
2. Change one bell's volume, go back: its row shows the new volume. A bell that a preset rings becomes a copy, and the two copies now differ by their volume.
3. Optional, German: a long title or sound name wraps without "80" / "%" or "+5" / "Sek." landing on different lines.

Proposed commit message:
```
bells: interval bell rows show the volume

Bells that differ only in volume, such as the copy a preset keeps
when its bell changes, looked the same in the list. Each row now
reads "Kansho · 80%". A number in these rows and in preset rows
stays on one line with its unit, so "80 %" and "+5 Sek." no longer
split at phone width.

Fixes #28
```
