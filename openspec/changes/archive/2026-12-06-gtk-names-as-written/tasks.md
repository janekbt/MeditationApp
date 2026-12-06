# Tasks: gtk-names-as-written

Base: 7a1fa59e1c78826db499ccc95cd3f5226f087ed7; suites on it: gtk 225 green (2026-12-06); core 1703 and android 369 green at the same commit (P14 part 2 hand-over), untouched here.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; no Android UI
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-06)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list
- [x] 6 Verify and hand over
- [x] 7 Ship

## Review Focus
- A name that is valid markup ("<b>x</b>") -> same scenarios: a row that reads no markup shows the tags as typed; the tests use "&" and "<" which also cover it.
- The screen reader -> `use-markup` off means it hears the plain name; no scenario, a property of the row.
- Rows that already escape (Setup's guided row, session summary, local folders) -> left as they are; escaping plus markup-off would show "&amp;".
- A label renamed while the Log dialog is open (its row's map refresh) -> same row, covered by the Log dialog scenario.
- #554 has no visible behaviour -> task 5 only, no scenario.

## 1. Test helper
- [x] 1.1 `gtk_test::shown_text(widget)`: `gtk::Label::text()` (not `label()`, which keeps the raw string when markup fails) of every label inside it, joined. Each test asserts the exact names are in it. Files: main.rs. Proof: used by every test below.

## 2. Choosers (#555)
- [x] 2.1 Rows of guided.rs, sounds.rs, labels.rs, presets.rs (title and label-name subtitle), vibrations.rs and bells.rs (sound-name subtitle) read no markup. Proof: `main.rs::every_chooser_shows_names_as_written`, seeds names with "&" and "<" in `chooser_host`'s DB, adds the "&"/"<" items to that test's DB only (other tests look rows up by title), opens each chooser, checks the row text. Expected: FAIL then PASS.

## 3. Bell rows
- [x] 3.1 `sound_row` and `pattern_row` in data/ui/bell_rows.blp: `use-markup: false`. Proof: `timer/bell_rows.rs::bell_rows_show_names_as_written`, loads the blp rows and sets their subtitles; Setup and Edit Bell both fill these rows with set_subtitle, the row decides (my call). Expected: FAIL then PASS.

## 4. Label rows and Stats
- [x] 4.1 `setup_label_chooser_row` in data/ui/timer_view.blp, and the starred preset rows in timer/imp.rs `rebuild_starred_presets_list` (found by the pre-read). Proof: `timer/imp.rs::each_mode_shows_its_own_setup` (merged there by /simplify).
- [x] 4.2 The Log dialog's `label_chooser_row`; the test runs with `chooser_host`'s app, turns the label on, taps the row and picks "Work & Study" in the dialog's own chooser. Proof: `log/mod.rs::the_log_dialog_shows_a_label_as_written`.
- [x] 4.3 Stats' label total rows. Proof: `stats/imp.rs::label_totals_show_names_as_written`.

## 5. The Log dialog frees itself (#554)
- [x] 5.1 The Label row's tap handler captures neither its row nor the view: it takes the tapped row, looks up the dialog's NavigationView from it (ancestor), and `on_selected` holds the row weakly. Files: log/imp.rs, main.rs (`assert_dialog_freed`'s body moves to `assert_dialog_freed_in(window, open)`, which it calls; its callers stay). Proof: `log/mod.rs::the_log_dialog_goes_when_it_closes`, opens Add Session on a LogView in an unshown window (with the app; the cycle exists without a tap), closes it, every widget freed. Expected: FAIL then PASS.

## Notes
- Pre-read (2026-12-06): starred presets row added; helper reads `text()`; fixtures per test; no app for the Log tests; `use-markup` stays on for rows that escape. All my call.
- Build (2026-12-06): every test failed first for the right reason (empty text from the failed markup; the dialog alive); mutation runs confirmed the presets, bells, pattern-row and starred-preset parts each on their own. `shown_text` reads all labels: in an unshown window none reports visible. The Log handler no longer needs the dialog's view, so its wiring moved up beside the row. gtk 231 green.
- Review round 1 (2026-12-06): our reviewer PASS, no findings; `/code-review` one nit (doc comment of `widgets_in` slid onto `shown_text`), fixed. No second round: no behaviour fix.
- /simplify (2026-12-06): efficiency nothing. Done: the rows that escaped names (Setup's guided and local-file rows, the current-file row, the session summary, the local-folder rows) now read no markup instead, so one rule holds and no gettext text there can blank a row; the Setup test merged into `each_mode_shows_its_own_setup` (its label is now "Work & Study"); `gtk_test::row_in(root, title)` shared by `row` and the Log test; the Log chooser's `on_selected` holds the row strongly (no cycle: the chooser page holds the row, the row holds neither page nor view). False positive: bell_rows.blp `use-markup` sits on the row, not the revealer. Not done, as the altitude agent itself called the per-row rule acceptable: a whole-window guard test for future rows (it would need every view built with data; each screen has its own test). No second review: the fixes change no behaviour, data or sync.
- Verify (2026-12-06): gtk 230 green (225 + 5 new), clippy clean, check-specs green; core and android untouched (no file under meditate-core or meditate-android changed). Non-test lines: +47 -39, net +8 (one `use-markup` line per row).
- Linux checks are widget tests (no hand test needed); no Android change.

## Commit message (proposed)
gtk: names with "&" or "<" show as written; the Log dialog frees itself

Rows read their titles as markup, so "Rain & Thunder" or "Work & Study"
showed blank in the choosers, the bell rows, Setup, the Log dialog and
Stats. Every row with a user's name now reads no markup; rows that
escaped names follow the same rule. The Log dialog's Label row looks
its view up when tapped instead of holding it, so the dialog is freed
on close. (OPEN-ISSUES #554, #555)
