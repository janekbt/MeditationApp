# log-writes (P9: #334, #335)

## Why
Deletes that wait for Undo are written one transaction per row in both apps
(#335), so a failure halfway leaves some deleted and some not. Saving the
Log's edit or add dialog reloads the Log from page 1 (GTK through the dirty
mark and the dialog's close, Android by `reset_log_feed`), losing the pages
loaded with Load more; GTK rebuilds every card, and its failed save posts two
texts of its own instead of `write_ok` (#334).

## What changes
- Core `Database::delete_sessions(&[i64])`: one transaction, a tombstone per
  row that was there, unknown ids skipped. It replaces `delete_session` (its
  callers are the two Log commits and tests). Both apps' commits call it once:
  all go or none; a failure brings every pending card back with one
  "Delete failed".
- Core `db::LOG_PAGE_SIZE` (15, now in both apps by hand); a Save re-reads
  the rows already loaded, at least a page. (/simplify: core
  `log_page_from_db` reads one row past the limit and says whether Load more
  shows; the GTK save and delete write through `with_db_in_log`.)
- GTK: one `read_sessions(offset, limit)` behind refresh (page 1, all cards
  rebuilt), Load more (next page) and Save (from the top, the loaded rows):
  from the top it replaces the loaded sessions and keeps the card of every
  session that did not change. After a Save the dirty mark is cleared unless it
  was set before (as `commit_all_pending` does), so the dialog's close reloads
  only after a label rename or delete in its chooser. A failed save goes
  through `write_ok(.., Failed::Save)`: "Save failed" in the dialog, which
  stays open. (The two long texts stay: the Timer's save uses them.)
- Android: Save re-reads the loaded rows from the top instead of
  page 1. Its other rebuilds wait for #457.

## Decisions
- Janek, 2026-11-29: the package as said back (go).
- My call: Add uses the same re-read as Edit (the new row pushes the oldest
  loaded one onto the next page, so Load more stays in step).
- My call: all-or-nothing deletes, per AGENTS.md "Multi-step writes".

## Where it reaches
- Core: `db/sessions.rs` (and the tests calling `delete_session`).
- GTK: `log/imp.rs`, `db/mod.rs` (`Session` gets `PartialEq`), source tests in
  `log/mod.rs`, `application.rs`, `db/mod.rs`.
- Android: `ui.rs` (save handler, `commit_pending_deletes`, `load_log_page`),
  source tests in `app.rs`.
- Translations: none ("Save failed" exists in all nine).
- Docs: log spec (deltas), REFACTORING.md (#334, #335, P9 row, hardware lines).
- No schema, sync, migration or build-environment change; same tombstones.
