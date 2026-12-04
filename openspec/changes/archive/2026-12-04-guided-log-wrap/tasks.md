# Tasks: guided-log-wrap

Base: 5cf075383bb3a1b4e520551a3b0a58d74aa4b416; suites on it: meditate-core 1673, meditate-android 316, meditate 197 ok (2026-12-04, run on the same code just before the commit).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back, all of #462, Janek "das passt so" 2026-12-04)
- [x] 2 Propose (pre-build questions answered below; approved: Janek "go" 2026-12-04)
- [x] 3 Build (android 318; emulator below)
- [x] 4 Review (seven rounds: reviewer + `/code-review` each; rounds 5 and 7 minor-only; `/simplify` three times)
- [x] 5 Specs, docs, list (check-specs green; OPEN-ISSUES: #462 out, batch T updated)
- [x] 6 Verify and hand over (suites, clippy, emulator, phone APK 13:04; no device test needed)
- [x] 7 Ship (deltas merged, archived, check-specs green; Janek "go" 2026-12-04)

## Review Focus
- Russian and German at 360 px: the hint wraps to three lines; the row grows, its text stays centred.
- A file name without spaces (one long word): `word-wrap` alone keeps the word's width as the minimum; `min-width: 0px` lets it break (B2, B3).
- Landscape and wide screens: the rows stay 64 px when the text fits on one line.
- The Log header with a short date: date and caption stay on one line, as today.

## 1. Android
- [x] 1.1 (FAIL: the name doesn't wrap; then PASS; after 1.2 FAIL again for the row height; then PASS) `the_guided_rows_and_log_headers_wrap` (android, source; Slint doesn't run on the host): the hint, the current file's name and subtitle, the "No starred files" and "Folder" titles, the Setup preset subtitle and the Log header's date and caption wrap and aren't elided; the date has a `max-width`; the Guided and Local Folder rows take their height from their named layout. The app bar title's elide stays.
- [x] 1.2 Emulator (MCP debug APK) at 360 px in German and Russian: the hint and a long name (also one without spaces) in full; a Log header with a long date and caption.

## Pre-build questions (fresh agent), my calls
- (Superseded by B1: `min-height` did not let the rows grow; they use `height: max(64px, layout.preferred-height)`.) The two Guided rows get 8 px padding top and bottom; the inner `alignment: center` stays, so a one-line row is 64 px as today.
- Log header: date and caption stay side by side (as GTK) and both wrap; the date takes at most half the row (R1.1).
- A name without spaces: checked in 1.2 (the starred rows use the same wrap for file names).
- The test finds each text by its anchor (`@tr("No file selected")`, the hint's `@tr`, `text: row.date-display;`, `text: row.caption;`) and checks the lines after it; the app bar title keeps its elide.

## Found while building
- B1 With `min-height: 64px` the empty Starred Files row stayed 64 px on the emulator: in Russian the hint's third line was cut. The rows now take `height: max(64px, layout.preferred-height)`, the pattern the other rows in main.slint use; the test checks it (FAIL, then PASS).

## Emulator check (MCP debug APK, slint-api35, 360 px wide)
- German: the hint wraps to two lines inside the row.
- Russian: the hint wraps to three lines and the row grows to hold them (with `min-height` it was cut); "Gong" keeps a 64 px row.
- Russian Log: the day headers ("Сегодня 1 сессия · 1 мин", "29 нояб. 3 сессии · 32 мин") stay on one line as before.
- Not reachable on the emulator: a long current-file name (adb taps don't reach the app, the Local Folder refresh isn't in the first 1000 MCP elements); left for the device test.

## Review round 1 (reviewer + /code-review)
- R1.1 (important, /code-review; minor, reviewer) A wrapping Log header squeezed the caption: only it could shrink. Equal stretch would move every one-line caption to the middle of the row, so the date takes at most half the row (`max-width: (parent.width - 8px) / 2`); a one-line header is unchanged (seen in Russian). Fixed, test first.
- R1.2 (minor, reviewer; nit, /code-review) Date top-aligned, caption centred: both `vertical-alignment: center`. Fixed.
- R1.3 (pre-existing, /code-review) The Starred Files rows and the two Local Folder rows wrap names but sized with `min-height: 64px`, the pattern B1 showed cutting: Janek chose to include them (2026-12-04, new scenario in the guided delta); `height: max(64px, layout.preferred-height)` on named layouts; the row check (now one loop, S2) ties each row's height to its named layout. Fixed, test first.
- R1.4 (minor, reviewer; nits, /code-review) The test read fixed byte windows (a "—" at the cut would panic), missed the "No starred files" title and didn't tie the height to the row: it now reads whitespace-collapsed blocks to their `}`, has the title's anchor, and checks the row Rectangle's height right before its named layout and padding. Fixed.
- Emulator after the fixes (Russian): the empty Starred Files row 81 px; Log headers unchanged on one line; no binding-loop warning in logcat. The starred and Local Folder rows aren't reachable through MCP (past its 1000 elements): device test.

## Review round 2 (fix reviewer + /code-review): minor only, fixed, no further round
- R2.1 (nit) The starred and Local Folder row check didn't tie the height to the row's own Rectangle: it now reads from the nearest `Rectangle {` before the named layout. Fixed.
- R2.2 (nit) The date's `max-width` is negative while a row has no width yet: `max(0px, ..)`. Fixed.
- R2.3 (nit) Two stale lines in proposal.md and tasks.md (min-height, the subtitle decision). Fixed.
- R2.4 (pre-existing) The Local Folder row's "Folder" title didn't wrap in the row this change made growable: wraps now, tested. Fixed.
- Rejected (pre-existing, /code-review): CuesRow's fixed 64 px title row. No case: its titles are "Type", "Cues", "Chart", short in all nine languages and seen in full (Russian, German) on the emulator.
- (Resolved by B2/B3: a name without spaces kept its full width; seen on the emulator and fixed.)

## /simplify (reuse, simplification, efficiency, altitude)
- S1 (reuse) The starred rows' check duplicated `long_names_wrap_and_rows_grow`: `root.guided-files` joined its list; the new test keeps only the rows that list can't hold. Done.
- S2 (simplification) The row checks were written three ways: one loop that looks back from each named layout to its Rectangle; the padding string and the file-wide `min-height` ban are gone; the date check only asks for a `max-width`. Done.
- Skipped (altitude): a shared `ListRow` component for the nine 64 px rows. Janek: no new Slint components, they have to be carried across Slint versions (2026-12-04).
- Efficiency: clean.

## Emulator, second pass (Russian, Local Folder reached through its subtree)
- The Local Folder page lost its folder grant on reinstall; chosen again through the system picker (adb on Android's own UI).
- A Russian file name wraps to three lines and its row grows, the star in view.
- B2: a name without spaces ("Morgenmeditation_mit_langer_Einleitung_und_Koerperreise_fuer_Anfaenger.wav") didn't break: it ran out of the row and pushed the star out. A wrapping Text's minimum width is its longest word; `min-width: 0px` lets Slint's word-wrap break inside the word. Janek chose all name lists (2026-12-04); `long_names_wrap_and_rows_grow` and the new test check it (FAIL, then PASS).
- Emulator after B2 (Russian): the name without spaces breaks inside the word on the Local Folder page, as the current file and in Starred Files; rows 70, 89 px and more; star, check mark and drag handle stay in view.

## Review round 3 (fix reviewer + /code-review on B2 and S1/S2)
- R3.1 (important, both) B2 held only for the nine names: a subtitle in the same column (a folder name without spaces in the Local Folder list or the current file's subtitle), the Log card's guided name and label chip, the interval bell's sound, the Label row's subtitle and the Stats label name still kept their longest word as the row's minimum. B3 below fixes the cause for all.
- R3.2 (important, reviewer) The Setup preset subtitle neither wrapped nor elided: a long label made it wider than the row. It wraps now, tested.
- R3.3 (nit, /code-review) `long_names_wrap_and_rows_grow` read a fixed 6500-byte window and accepted any `height: max(` before the name: it reads from the list to its name and takes the nearest `height: max(` before it. Fixed.
- R3.4 (nits, /code-review) Stale lines in tasks.md (1.1, R1.3, the round 2 open point): updated.

## B3: one rule for every wrapping Text
- A wrapping Text's minimum width is its longest word, so every `wrap: word-wrap` Text can hold its row open. Every wrapping Text in main.slint got `min-width: 0px` (65 added, narrowed by R4.1 to all but the WrapButton label and the Stats tiles; the note's TextInput fills its row and is left out), pinned by `every_wrapping_text_can_break_a_word` (FAIL with 65 missing; then PASS); the per-list `min-width` checks went into it.
- Emulator (German, after B3): Setup in Timer and Guided, Stats from top to the label list, the Log: everything as before, no text squeezed.

## Review round 4 (fix reviewer + /code-review on round 3 and B3)
- R4.1 (important, both) `min-width: 0px` on every wrapping Text let equal-stretch neighbours with translated words shrink alike: in a tight Stats row "Sitzungen" or a 4-digit count would break mid-word where "12 Std 30 Min" could wrap at a space; the same for side-by-side buttons. The Stats tile value and caption, the WrapButton label and the streak chip keep their default minimum; the test names them as exceptions and fails if one gets `min-width: 0px` back. Fixed, test first.
- R4.2 (nit, both) The rule test skipped non-`Text` heads silently: it now asserts the only skip is the note's TextInput and counts the exceptions. Fixed.
- R4.3 (nit, /code-review) `block()` read from the anchor on: it reads the whole element from its `{`. `long_names_wrap_and_rows_grow` stops at the next list. Fixed.
- R4.4 (nit, /code-review) The B3 scenario sat only in `guided`: moved to `appearance`; the preset subtitle got a scenario in `presets`; Capabilities, Impact and the Review Focus updated. Fixed.

## Review round 5 (fix reviewer + /code-review on round 4): minor only, fixed, no further round
- R5.1 The guided scenario for starred and Local Folder rows had two proof lines: split into one scenario each. Fixed.
- R5.2 The streak chip sits alone in its row, so it is no exception: `min-width: 0px` back, out of the exception list; the requirement names its exceptions (side-by-side buttons, Stats tiles). Fixed, test first.
- R5.3 The exception check counted a total: each exception must match exactly one Text, and the WrapButton anchor includes `label := Text` (TimeButton's `text: root.text;` can't slip in). Fixed.
- R5.4 Both row checks accepted `min-height: max(`: they look for " height: max(". Fixed.
- R5.5 The preset scenario promised a growing row its test doesn't check: THEN says the subtitle wraps; the WHEN names Russian. Fixed.
- R5.6 Stale counts in tasks.md (317, "every wrapping Text"). Fixed.
- Not taken: a MANUAL line on the appearance scenario (formats.md allows one proof line per scenario); the side-by-side buttons and Stats tiles keep the layout they had at the base commit; the emulator pass for the hand-over checks them.

## /simplify, second pass (after round 5)
- S3 (reuse) The "element around an anchor" scan was written twice in the new tests: one `element()` helper beside `component()`. Done.
- S4 (simplification) One spelling: the AppBar title's `min-width: 0;` is `0px` (its test follows); the "not elided" check moved into the rule test, for every wrapping Text; the row-growth check reads the unique layout ids; the list-end expression without `+1/-1`. Done.
- Skipped (altitude): a `WrapText` component holding `wrap` and `min-width`: no new Slint components (Janek, 2026-12-04).
- Skipped (simplification, optional): moving the starred rows from `long_names_wrap_and_rows_grow` to the layout-id list; that test also checks the name wraps.
- Efficiency: clean.

## Emulator, all six hand-over checks (Janek: no hardware needed, 2026-12-04)
- Data: long file names with and without spaces, a subfolder named without spaces, the label renamed in the emulator database to "Achtsamkeitsmeditation_fuer_Fortgeschrittene_am_Morgen" (restored afterwards).
- Russian: the Starred Files hint in full (three lines); starred rows, the current file (three lines), Local Folder rows in Folder and List view with the folder in the subtitle: names break inside the word, rows grow, star, chevron and check mark in view.
- Setup preset subtitle with the long label wraps and breaks the label; the Log label chip breaks, the trash stays; Stats: the tiles keep whole words, the label list breaks the name.
- Overtime running page: "Сохранить" beside "+ 00:09 и сохранить", both whole.
- B4: a guided Log card with a two-line file name didn't grow (the list measures rows unwrapped): the note sat on the card's bottom edge. The card takes `height: max(84px, card-layout.preferred-height)`; a three-line name now gives a taller card with its padding (Janek: in this change, up to three more review rounds, 2026-12-04). Test first: `card-layout` in the row list (FAIL, then PASS).
- The emulator's `com.example.material_gallery` was uninstalled for space (Janek's OK).

## Review round 6 (fix reviewer + /code-review on B4, S3, S4)
- R6.1 (important, /code-review) The Log day header sits in the same list as the card, which measures rows unwrapped: a header that wraps would draw over the card below. Not reproducible with real data at 360 px (the app ignores the system font scale; date and caption stay on one line), but the scenario promises a wrapping header: it sits in a Rectangle with `height: hdr-layout.preferred-height`. Test first; on the emulator (Russian) the Log looks as before.
- R6.2 (nits, both) Stale `min-height` comments on the card: updated.
- R6.3 (nit, /code-review) The row check matched anywhere in the file, comments included: it now strips comment lines and requires the last ` height:` before each named layout to be that layout's binding. Fixed.
- R6.4 (nit, /code-review) The card scenario's THEN promised more than its source test checks: it says the card takes its height from its content at its width. The header requirement says it grows. Fixed.
- R6.5 (nit, /code-review) OPEN-ISSUES #434's line pointer moved: it names the comment by its text. Fixed.
- R6.6 (pre-existing, /code-review) The empty Log's title ("Keine passenden Sitzungen", 22 px) neither wrapped nor elided: wraps now, under the rule test. Fixed.

## Review round 7 (fix reviewer + /code-review on round 6): minor only, fixed, no further round
- R7.1 The empty Log title's wrap had no test: its anchor joined `the_guided_rows_and_log_headers_wrap` (removing the wrap fails it, checked). Fixed.
- R7.2 The row check dropped only whole-line comments: it cuts every `//` comment. Fixed. (Tying the binding to the layout's direct parent with `element()` was not taken: the card's TouchArea sits between them; the reviewer found the check sound as is.)
- R7.3 #434's clip-wrapper sentence and #461's matching stale-comment pointer described a comment that no longer exists: both removed.
- R7.4 Stale hand-over figures and the commit body: updated below.

## /simplify, third pass (after round 7)
- S5 (reuse, simplification, altitude, efficiency: all four named it) `the_guided_rows_and_log_headers_wrap` built the flattened source twice: one comment-free copy serves the anchors and the row check. Done.
- S6 (reuse, simplification) `every_wrapping_text_can_break_a_word` repeated `element()`'s brace search: `element()` returns where the element opens too. Done.
- S7 (simplification) The Log day header's Rectangle only carried the height: the `HorizontalLayout` takes `height: self.preferred-height` itself (no binding loop; the test asks for it, and fails with a fixed height). Emulator, Russian: the Log looks as before. Done.
- S8 (nit) The card's first height comment repeated the second: gone. Done.
- Skipped: a `flat()` helper for `split_whitespace().join(" ")`: after S5 only two uses are left, and a helper would not be shorter. Building the row check's height strings from `(64, "cf-layout")` pairs: the header row no longer needs one, and the spelled-out strings read clearer.

## Hand-over (step 6)
- Suites: core 1673, android 318 ok; clippy CI form and Android target clean; GTK untouched (197 on the base). check-specs green.
- Non-test LOC: main.slint +85 (the `min-width: 0px` lines, the wraps, the named row layouts), app.rs 0.
- APK: rebuilt for the phone after /simplify (step 6).
- Device test: none needed; every check is layout and was run on the emulator (see above, Janek 2026-12-04).
- Commit message:
  android: show long names and hints in full instead of cutting them

  On a 360 px phone the Guided hint and a long file name ended in "…",
  rows with a wrapping name stayed 64 px and cut their last line, and a
  word without spaces held its row open and pushed the star, a switch or
  the trash out. The Guided, Starred Files and Local Folder rows grow
  with their text, the Log day header and the preset subtitle wrap, and
  every wrapping text may break a word too long for its space, except
  the Stats tiles and side-by-side buttons, which keep their words whole.
  A Log card and day header take their height from their content, so a
  wrapped name no longer pushes the note out; the empty Log's title wraps.
