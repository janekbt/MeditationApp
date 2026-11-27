# One CSV reader

## Why
P7, first part. The three CSV importers (Meditate backup, Insight Timer, Meditation Assistant) each repeat the same reader loop, so a fix lands in one and not the others (REFACTORING #300). One line with invalid characters (for example a broken text encoding) stops the whole import with "CSV error", although the question "import the readable part?" exists for exactly that (#305). A database decode error during import or export is reported as a "CSV error" (#310; latent: no path reaches it today). The Linux app keeps a copy of core's error type only to translate its English variants.

## What Changes
- One row loop in core for all three formats; each format keeps only how it reads its columns.
- A line with characters that aren't valid text (invalid UTF-8) is imported, each bad character shown as "�"; no session is lost and nothing is asked. A file that can't be read at all (an I/O error) still fails the import.
- An unreadable line (bad start time or duration) is named by its own line also after blank lines; before, each blank line right before it shifted the number down by one.
- Core's error type carries the database error itself; a decode error is a database error. A read or write failure inside the CSV reader or writer (a folder picked, a full disk on export) is a file error; on Linux the toast then says "File error" where it said "CSV error". Since the reader takes any bytes and the writer writes fixed rows, nothing else can fail there, so the "CSV error" kind and its Linux text go, with the unused "Parse error" and the unused rusqlite conversion.
- Linux: the mirror of core's error type goes; the toasts keep their texts ("File error", "Database error", "Database unavailable").
- The Insight Timer reader loses its public test parameter (a private seam instead).
- Export sorts with a cached key and converts each start time once; import lowercases each label name once per line, not once per known label.
- Left out: #300's `Session::timer` constructor for the many test literals outside the importers (only the importers and the three tests the item names use it); the rest of P7 (library files, guided selection, Local Folder) as agreed.

## Decisions
- Split P7 into four changes, this one first (Janek 2026-11-27: "go").
- A bad character is replaced, the session kept, with no question and no new text (Janek 2026-11-27, after review round 2; it replaces the first answer, a new question line "Line {line} can't be read.").
- An I/O error stays fatal, since the reader would repeat it forever (my call).
- The CSV library's I/O failures count as file errors, not CSV errors (my call, found by the pre-build questions).
- The lowercase label map lives in the row loop, not on `ParsedImport`, whose fields stay public (my call).
- #310 is fixed by construction (the error holds the `DbError`), proved by one conversion test (my call).

## Capabilities
### Modified Capabilities
- `backup-import`: a bad character keeps its session; unreadable lines keep their number after blank lines; a file that can't be read still fails.

## Impact
- Core: `data_io.rs`; `db/sessions.rs` (`Session::timer`); tests in `insights.rs`, `goal.rs`.
- GTK: `data_io.rs` (mirror goes); `Cargo.toml` drops `csv` and `rusqlite`, which only the mirror used (Janek 2026-11-27); `Cargo.lock` loses the two lines in `meditate`'s list, no crate added, removed or bumped.
- Android: `app.rs` (`read_picked_csv`).
- Translations: none new; GTK's "Parse error" and "CSV error" become obsolete entries in the .po files.
- Data: none.
- Android build environment: untouched.
- Lines: expected about 60 to 80 fewer non-test lines (whole app 58,809 at base); counted at hand-over.
- Docs: `openspec/specs/backup-import/spec.md` (delta), REFACTORING.md (#300 out), OPEN-ISSUES.md (#305, #310 out).
