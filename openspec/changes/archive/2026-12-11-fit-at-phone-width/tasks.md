# Tasks: fit-at-phone-width

Base: 817a6828bb5b996814dee1d0d53ac322c095839e; suites on it: core 1754, Android 393, GTK 248 (the two suspend tests need a Wayland display: run on the private headless shell, not Broadway)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; no Android UI
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-10, the maintainer "go"; corrected: which languages wrap the mode switch is measured on the real Timer page, my stand-in gave its label more room than the app)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list
- [x] 6 Verify and hand over (the maintainer: "Do the tests yourself, then commit and push"; done in the headless shell 2026-12-11, all five steps passed: Esc and Abbrechen close the session editor, "Muster bearbeiten" wraps, the long name and Rückgängig whole)
- [x] 7 Ship

## Review Focus
- Short message (one line): stays one line, the bar not taller -> a short text in `a_long_message_stays_inside_its_bar`.
- Message with a button (Undo, Refresh): keeps its 14-character cap, untouched -> `every_toast_goes_through_the_shared_path`.
- Chinese (wide glyphs): the cap counts Latin character widths, so a CJK line holds fewer glyphs but still fits -> a Chinese text in the long-message test.
- Window narrower than 360 px: the app's minimum is 360, no case.
- Closing the session editor without the close button: Cancel and Esc still close it -> the existing dialog tests; Esc checked at the hand-over.
- Fonts: the tests set Adwaita Sans (the Flatpak's font); a machine without it falls back to its sans font and the tests are weaker there (named in a comment). The hand-over shows the app at 360 px in German, Polish and Russian with Adwaita Sans.

## 1. Message bar
- [x] 1.1 Test first: a plain message in an overlay laid out at 360, 600 and 1000 px (no window shown), font Adwaita Sans 11 and 13.75 (Large Text): the text's laid-out height fits the label's height; English, German and Chinese long texts and a short text. Files: `meditate-gtk/src/db/mod.rs`. Proof: `a_long_message_stays_inside_its_bar`, Expected: FAIL (de: text 71 px in a 34 px label at 360) then PASS.
- [x] 1.2 `plain_toast` caps the title at 20 characters; the source pin in `every_toast_goes_through_the_shared_path` drops the `.wrap(true)` check the widget test now proves.

## 2. Mode switch
- [x] 2.1 Test first: the Timer page laid out at 360 px; for each catalog (and English) its three mode texts put into the switch; each text shows whole (not cut, no "...") and a one-line label is vertically centred against a two-line one. Files: `meditate-gtk/src/i18n.rs`. Proof: `the_mode_switch_fits_a_phone_in_every_language`, Expected: FAIL (de "Box-Atmung" cut) then PASS.
- [x] 2.2 `timer_view.blp`: each toggle gets a wrapping, centred label as its child instead of `label:`; homogeneous stays.

## 3. Editor titles
- [x] 3.1 Test first: the editor header (Cancel, title, Save) laid out at 360 px for each catalog and English, each of the four titles: the title shows whole (not cut, no "..."), breaks only between words, and the header has no window close button. Files: `meditate-gtk/src/i18n.rs`. Proof: `editor_titles_fit_a_phone_in_every_language`, Expected: FAIL (a stub helper that builds today's header: de "Sitzung bearbeiten" cut) then PASS.
- [x] 3.2 One header helper (Cancel, wrapping centred title, Save, no window buttons) used by the session dialog (`src/log/imp.rs`) and the pattern editor (`src/vibration_editor.rs`).

## 4. Docs
- [ ] 4.1 OPEN-ISSUES #159: the "Seen so far" line names the mode switch and the editor titles as fixed.

## Notes
- Cause of the message overflow: libadwaita 1.7.6 `adw-toast-overlay.c` `allocate_toast` takes the toast's preferred size (height for its natural width), then clamps only the width to the overlay. A title whose natural width is above the room gets the height of fewer lines. Capping the natural width below the room fixes it at every width.
- Measurements (2026-12-10, headless GNOME Shell, Python GTK 4.18.6 / libadwaita 1.7.6, scripts in `~/.cache/hs/`): with Adwaita Sans 11 the message room at 360 px is 260 px; caps 25 and 26 fit, 27 and 28 overflow (de failure text); with 13.75 (Large Text) 20 and 22 fit, 26 overflows. Session dialog title room about 85 px (with the close button). Mode switch with wrapping centred child labels, homogeneous, Adwaita Sans: nl and pl two lines, all others one, none cut.
- Cold read (fresh agent), answered: (1) words longer than a field: the mode switch label wraps with WordChar, measured: no field needs a split inside a word in any catalog; (2) the font: Adwaita Sans from the Flatpak runtime; the GTK suite runs with `FONTCONFIG_FILE=~/.cache/hs/fc-adw.conf` (adds the runtime 51 font dir) so the tests measure it; (3) the close button: confirmed on screen, it goes (the maintainer); (4) another language failing: stop and ask, no translation is written without the maintainer.
- My call: the toggles keep `label:` next to the child label if libadwaita still uses it for the accessible name (checked at build; dropped if it does not).
- Build: each new test failed first for its reason (message: 54 px text in a 34 px label at 360; switch: de "Box-Atmung" cut; titles: the session editor's close button). Mutation checks: Word instead of WordChar fails the long-name case; a Timer label pinned to the top fails the centring; a title or mode label that does not wrap first PASSED (the header or switch grew past 360 px with no "..."): both tests now also check the edges (title between Cancel and Save inside 360 px; switch inside the window), and fail on it (de title, nl switch).
- With its own label the German switch fits on one line (the mutation run: only nl failed with no wrap); the real Timer page at hand-over shows which languages wrap.
- The `.wrap(true)` and WordChar source pins in `every_toast_goes_through_the_shared_path` went: the widget test proves both (long name with no space in it).
- Helper `editor_header` sits in `db/mod.rs` beside the toast and dialog helpers both editors already use (my call).
- Suites after build: GTK 251 passed (font: FONTCONFIG_FILE with the runtime 51 fonts, private Wayland display); clippy (`-p meditate -p meditate-core --all-targets`) clean.
- Review (reviewer + /code-review), all fixed in the tests only, no behaviour change:
  - Undo scenario named a test that no longer checked it (both): `a_long_message_stays_inside_its_bar` now also lays out `button_toast(long name, "Undo")` and checks the name and the Undo button whole inside the window; the scenario names it. Mutation: cap 14 -> 40 fails "Undo cut". The source pin on that cap went.
  - Message test used made-up de/zh texts (reviewer): it reads the real message from all nine catalogs; moved to `i18n.rs` with the other layout tests. Rejected part: "de.po has no translation" is wrong, the msgid spans two lines there.
  - Large Text for titles and switch (/code-review, important, estimated): both tests run at 11 and 13.75 pt; they pass, so no title or switch overflows with Large Text.
  - Equal fields unchecked (reviewer): field widths compared. Mutation: no `homogeneous` fails ([91, 100, 126]).
  - Centring compared widget bounds (/code-review): compares the text's own middle. Mutation: `yalign: 0` on Timer fails.
  - Host font passes falsely (/code-review): `with_font` fails unless Adwaita Sans loads (checked: "Noto Sans" without FONTCONFIG_FILE).
  - Toggle `label:` and child text could drift (/code-review): the switch test checks they match.
- No second review round: the fixes change tests only, not behaviour, data or sync. Suites after: GTK 251 passed, clippy clean.
- /simplify (4 agents), done:
  - Mode switch texts written twice in the blueprint: the blueprint keeps `label:` only, `TimerView::constructed` gives each toggle a wrapping centred label made from it (one source; the test's screen-reader check went, true by construction). Mutation: no wrap there fails (nl wider than the window).
  - The switch test reaches `mode_toggle_group` directly instead of the first ToggleGroup in the tree.
  - Catalogs read once per test (not per font size); the date test uses `in_every_language` instead of its own copy of the lookup.
  - `gtk_test::right_edge` replaces three spellings of the edge check; `shows_whole` reads the size once.
- /simplify, skipped:
  - Pass the toast cap as a parameter of `plain_toast` instead of 20 then 14 in `button_toast`: six callers would pass 20; each number sits with its reason.
  - Move `editor_header` out of `db/mod.rs`: the module already holds the shared toast and dialog helpers both editors use; a new module for one function is more code.
  - `field()` clones each msgid it compares: older test helper, test-only, cost negligible after the hoisting.
- Suites after /simplify: GTK 251 passed, clippy clean, check-specs fine. Non-test lines vs base: +13 (editor_header +12 and the toggle loop +6, the two editors -12, comments).
- Step 6 (2026-12-11): debug build `meditate-gtk/builddir/src/meditate` (00:14:06). Seen in the real app at 360 px with Adwaita Sans: de message 4 lines inside its pill; switch de one line, pl and nl two fields on two lines, the third centred; Edit Session de on two lines, ru and pl on one, no close button.
- Test steps for the maintainer (laptop, window narrowed to phone width):
  1. Timer page in German: "Box-Atmung" whole; in Polish the switch wraps, "Minutnik" centred.
  2. Verlauf, tap a session: "Sitzung bearbeiten" whole between Abbrechen and Speichern, no ✕; Esc and Abbrechen close it.
  3. Plus button: "Sitzung hinzufügen" whole, same header.
  4. Settings, Vibration patterns, new or edit pattern: title whole between Cancel and Save.
  5. A long message (e.g. delete a pattern with a long name): it wraps inside its bar, Undo whole.
- Proposed commit:
  gtk: messages, mode switch and editor titles fit a phone

  At 360 px a long message spilled out of its bar, the mode switch cut
  "Box-Atmung" and six more languages, and editor titles beside Cancel
  and Save were cut in five. Messages wrap after 20 characters, mode
  names and editor titles wrap, and the session editor drops its
  close button (Cancel and Esc close it). The layout tests measure
  with Adwaita Sans, the Flatpak's font.
