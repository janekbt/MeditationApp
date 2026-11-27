# Tasks: one-csv-reader

Base: c9ff81c (core, gtk, android: one chooser category); suites on it 2026-11-27: core 1572 + integration, GTK 189, Android 299 green. Whole-app non-test lines at base: 58,809 (scratchpad `loc.sh`).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (main.slint, ui.rs)
- [x] 1 Understand (said back, Janek 2026-11-27: "ja, stimmt"; wording chosen, later replaced: see round 2)
- [x] 2 Propose (approved 2026-11-27, Janek: "go")
- [x] 3 Build (after round 2: core 1577 + integration, GTK 188, Android 299 green; clippy GTK+core all-targets and CI clippy clean)
- [x] 4 Review (our reviewer and `/code-review`): 3 rounds, the last minor only; then `/simplify` after the last review
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: #300 and #379's mirror bullet out, P7 row; OPEN-ISSUES: #305, #310 out)
- [x] 6 Verify and hand over (2026-11-27: core 1577 + integration, GTK 188, Android 299 green; clippy GTK+core all-targets, CI clippy and Android-target clippy clean; emulator run below; non-test lines 58,809 -> 58,812, +3)
- [x] 7 Ship (Janek 2026-11-27: "go", without the phone test; delta merged, archived)

## Review Focus
- An empty file, or one with only a header: no rows, no question, as today.
- A bad byte inside a quoted note that spans lines: the session is kept, the note keeps its line break.
- An I/O error mid-file: the import fails once and returns, never loops.
- A bad byte in a structural column (start, duration): that column fails its own parse and the line is reported as start time or duration.
- A backup imported twice, Meditation Assistant's under-a-minute rule, Insight Timer's DST rows: unchanged, pinned by the existing tests.
- Label names differing only in case: still one label, first spelling wins (existing tests).
- A header line with invalid UTF-8: the first data line still reads (test).
- A label with a bad byte: imported as its own label with "�" in its name.

## 1. Core
- [x] 1.1 Proof first, as rewritten after round 2: `a_character_that_cant_be_decoded_keeps_its_session` (three files written as bytes, line 3 holds `\xff` in a note or activity; expected: 3 rows each, nothing unreadable, the note or label holds U+FFFD). Failed first with `Err(Csv)` in its first form and with 2 rows in its second.
- [x] 1.2 `a_file_that_cant_be_read_fails_the_import` (a temp dir as the path, each reader returns `Err(DataIoError::Io(_))`). Fails today: the csv reader's Io kind arrives as `Csv`. `From<csv::Error>` sends an I/O error to `Io` (`is_io_error`, then csv's own conversion to `io::Error`, which wraps it as kind `Other` with the same message; nothing reads the kind), for the writer too.
- [x] 1.3 `a_database_decode_error_is_a_database_error`: `DataIoError::from(DbError::Decode(..))` is `Db(DbError::Decode(_))`. Fails today (it is `Csv`).
- [x] 1.4 One private row loop `read_rows(path, |rec, labels| ...)`: reads the file into memory and its byte records, decodes each lossily, takes each line's number from its own start (`line_at`), any reader error returns, `line_of`, the `field` closure and the two unreadable pushes; the three readers keep their column rules. `Session::timer(start_iso, secs, notes)` in `db/sessions.rs`, used by the three readers (the backup one then sets its own fields) and the tests at `insights.rs:308, 339`, `goal.rs:162`.
- [x] 1.5 `parse_insighttimer_csv(path)`; the `parse_dt` stand-in moves to a private `parse_insighttimer_csv_with` for the tests. GTK `data_io.rs` and Android `app.rs::read_picked_csv` follow.
- [x] 1.6 `DataIoError { Io, Db(DbError) }` (after round 3; `Csv` went too): `Parse` and `From<rusqlite::Error>` go; English `Display` stays for the logs.
- [x] 1.7 Export: each start converted once into a `(start_unix, session)` pair, sorted by it (stable, same order). Import: labels are found through a lowercase-name map kept in the row loop (not a field on `ParsedImport`, whose public literal and `Debug` stay) instead of lowercasing every known label per line. Covered by the existing export and label tests.

## 2. GTK
- [x] 2.1 (dropped after round 2: no new question text.)
- [x] 2.2 `data_io.rs`: the mirrored enum becomes `Core(meditate_core::data_io::DataIoError) | NoDatabase`; its `Display` gives the same four texts as today. Its `Display` matches the core variants and writes the translated prefix plus the inner error (core's English `Display` is not reused, it would double the prefix); `delete_all`'s `DbError` goes through `Core(Db(e))`. The source test `insight_timer_import_uses_the_core_time_conversion` goes: the core signature takes no converter, so the shell can't pass its own.
- [x] 2.3 Translations: `build-aux/update-translations.sh` (only "Parse error" goes obsolete), `cargo test -p meditate i18n::`.

## 3. Android
- [x] 3.1 (dropped after round 2: Android only follows the Insight Timer call.)
- [x] 3.2 Emulator: import a backup with a bad byte in a note and a blank line before a bad duration; the session shows with "�" in the Log, the question names the right line.

## Decisions made while building
- 1.1, 1.2, 1.3 failed first as planned (`Err(Csv)`, `Csv` for a folder, `Csv` for a decode error).
- Extra guard `a_header_with_invalid_characters_still_reads_every_line` passed at once: the reader already skips a bad header and keeps the first data line; kept to pin the Review Focus item.
- `insighttimer_started_at` stays public: Android's `each_picked_csv_kind_reads_with_its_own_format` uses it for its expected value.

## Review round 1 (our reviewer + /code-review)
- Fixed (/code-review, important): a bad first data line was reported as line 1, the header. csv's UTF-8 error carries the reader's position from before the read, which on the first call is the file's start. The loop now reads byte records and decodes each itself, taking the record's own start line. Proof `an_undecodable_first_line_and_one_after_a_blank_line_keep_their_lines` (FAIL `[(1, Line), (5, Line)]`, then PASS); the blank-line half already held.
- Fixed (our reviewer, minor): `an_undecodable_note_over_two_lines_is_named_by_its_first` pins a two-line note's start line (4, not 5 or 3). Passed at once: the behaviour existed; the file makes start, end and record count each give a different number.
- Changed (/code-review, nit): `io::Error::other(e)` became `e.into()`; round 2 showed csv wraps it as `Other` too, so the kind is not kept. Nothing reads it; left so.
- Fixed (/code-review, nit): tasks 1.2 and 1.7 now say what the code does.
- Fixed (/code-review, nit): the GTK source test no longer asserts the call text, only that no shell-side `DateTime::new` conversion exists.
- Question for Janek (our reviewer, minor): GTK no longer uses the `csv` and `rusqlite` crates; dropping them from `meditate-gtk/Cargo.toml` changes `Cargo.lock` (ask-first list). Not done.
- Set aside (our reviewer, minor): `a_database_decode_error_is_a_database_error` checks the conversion only; no import or export path produces a decode error today, so the conversion is the whole fix.

## Review round 2 (fix review + /code-review)
- Fixed (fix reviewer, important): a line right after a blank line got the blank line's number, for any unreadable line (older bug for start time and duration). csv stamps a record before it skips blank lines; `line_at` now adds the line breaks it skipped (file read into memory). Proof `an_unreadable_line_keeps_its_number_after_blank_lines_and_long_notes` (in its first form FAIL `[(2, Line), (4, Line), (6, Duration)]` against 2, 5, 8, then PASS).
- Decided by Janek (/code-review, nit, a product question): a bad byte no longer drops the session. Lines are decoded lossily (U+FFFD); `Unreadable::Line`, its question text and its translations go from both apps. Janek 2026-11-27: "Behalten, Zeichen ersetzen". The two-line-note test of round 1 folded into the blank-line test.
- Fixed (both, nit): the `line_at` fallback no longer counts records (`index + 2`); a reader record always has a position.
- Fixed (both, nit): the GTK source test `insight_timer_import_uses_the_core_time_conversion` goes; the signature without a converter is the guard.
- Fixed (/code-review, nit): stale test comment and task wording.
- Note: while editing, a script of mine wrote the round-2 test text between every character of `data_io.rs`; restored exactly (checked by rebuilding the broken file from the result), and a cut that took the GTK test `a_partly_unreadable_file_asks_before_importing` along was restored from the base.

## Review round 3 (fix review + /code-review), minor only: fixed, no more rounds
- Fixed (/code-review, nit): `DataIoError::Csv` could no longer occur (byte records with `flexible`, a writer of fixed rows); the variant and GTK's "CSV error" text go, every csv error is `Io`. Proof `a_csv_library_failure_is_a_file_error` (passes on the round-2 code too, which mapped an I/O csv error to `Io` already; it pins that a csv failure is a file error, not "CSV error" as at base).
- Fixed (our reviewer, minor): the header test `a_header_with_invalid_characters_still_reads_every_line` goes: it passed on the base too and could not fail for a likely change.
- Fixed (our reviewer, minor): `write_csv` uses `write_bytes`.
- Kept with a `ponytail:` note (both, nit): the whole file is read into memory, so a huge file picked by mistake is read whole (before, it stopped at its first bad byte). Told Janek.
- Rejected (/code-review, nit): "a file with replaced characters says nothing to the user": Janek chose "Behalten, Zeichen ersetzen" over "Behalten und Hinweis" (2026-11-27).
- Done after Janek's word ("die nicht mehr benoetigten bausteine entfernen", 2026-11-27): `csv`/`rusqlite` out of `meditate-gtk/Cargo.toml`; core keeps `rusqlite` with `bundled`, so the SQLite linking is unchanged; GTK 188 green, clippy clean.

## /simplify (after round 3)
- Fixed (efficiency): `StringRecord::from_byte_record_lossy` instead of a per-field copy; it reuses the buffer for valid UTF-8 and keeps the position.
- Fixed (simplification): export uses `Session::start_unix()`.
- Skipped (simplification): `line_at` taking `&Position`: the `Option` would only move to the one call site with the same fallback.
- Skipped (reuse, simplification, altitude): moving more test literals (`data_io.rs::row`, `orchestrator.rs::insert_session`, `local_changes.rs::session`) to `Session::timer`: the proposal limits it to the importers and the three tests #300 names. `Session::timer` keeps its name, as #300 asked for it.
- Accepted (altitude): `line_at` leans on how csv stamps positions; the blank-line test is its guard.

## Hand-over (2026-11-27)
- Emulator (API 33): "Import from Meditate CSV" with a backup holding a Windows-1252 "é" in a note on line 3, a blank line 4 and a bad duration on line 5: the question said "Line 5: the duration can't be read." (base: 4); "Import the Rest" put three sessions in the Log, one as "Caf� nach dem Sitzen".
- Lines: whole app 58,809 -> 58,812 non-test lines (+3; estimate was -60 to -80). GTK data_io -26, core data_io +13 (the shared loop, `Labels`, `line_at` for the blank-line fix), `Session::timer` +16; the test literals it replaced (-28) are test code.
- Artifacts: `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (23:17), `meditate-gtk/builddir/src/meditate` (23:18). Test file: scratchpad `test-import.csv`.
- For Janek (phone): import the test file on the FP5; the Log shows the note with a replacement mark, not an empty box or a missing session; the question names line 5.
- Commit message:

  core, gtk, android: one CSV reader

  The three CSV importers share one row loop. A byte that isn't UTF-8
  no longer stops the import: it becomes U+FFFD and the session is
  kept. An unreadable line keeps its own line number after blank
  lines. Every CSV library failure is a file error and a database
  failure a database error; the GTK copy of the error type goes.

  Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
