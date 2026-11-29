# Tasks: log-writes

Base: dac6d447ccfd859bb4fb136c0e4f531baceb9b2c; suites on it: core 1670 + integration 4, 11, 3, meditate-android 314, meditate (GTK) 197 ok (2026-11-29).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (no `.slint` change)
- [x] 1 Understand (said back, Janek "go" 2026-11-29)
- [x] 2 Propose (pre-build questions answered, below; approved: Janek "go" 2026-11-29)
- [x] 3 Build (suites: core 1672 + 4, 11, 3; android 314; gtk 198; clippy host all-targets, CI form and Android target clean)
- [x] 4 Review (rounds 1 to 3: reviewer + `/code-review` each; round 3 minor-only, fixed; `/simplify` below)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: #334, #335 out, P9 row, two hardware lines; OPEN-ISSUES: #545 added; no other doc names a removed function)
- [x] 6 Verify and hand over (refactor package: core 1672 + 4, 11, 3; android 314; gtk 198; clippy host all-targets, CI form and Android target clean; non-test LOC 60,657 -> 60,692 (+35, of which 9 are Android `log_feed_tests` lines the counter misses: +26); hardware checks in REFACTORING.md)
- [x] 7 Ship (deltas merged, archived, check-specs green; Janek "go" 2026-11-29)

## Review Focus
- A delete batch with an id a sync removed meanwhile: skipped, no tombstone, the rest goes.
- A failing write mid-batch: nothing deleted, no tombstone, every card back, one "Delete failed".
- Save while a delete waits for Undo: the re-read row stays hidden; its card is kept.
- Save that moves a session past the last loaded row, or Add with older pages left: Load more continues without a duplicate or a gap.
- Save after a label rename in the chooser, or a sync during the dialog: the dirty mark survives, so the close reloads.
- A filter: the re-read uses the same filter.

## 1. Deletes in one write (#335)
- [x] 1.1 (FAIL: left [1, 2, 3] against the stub; then PASS) `pending_log_deletes_land_in_one_write` (core): three sessions and an unknown id: two deleted with two tombstones, the third kept; then a `RAISE(ABORT)` trigger on the second of two: Err, both kept, no new tombstone. Stub `delete_sessions` first.
- [x] 1.2 `delete_session` goes; its tests call `delete_sessions(&[id])`.
- [x] 1.3 (FAIL each: one call missing; then PASS) GTK `commit_all_pending` and Android `commit_pending_deletes` call it once; `a_failed_delete_brings_the_card_back` and `a_failed_log_delete_keeps_its_row` follow.

## 2. Save keeps the pages (#334)
- [x] 2.1 (FAIL: left 0; then PASS) `a_save_rereads_the_loaded_log_rows` (core); /simplify inlined `log_reread_rows` (`(loaded as u32).max(LOG_PAGE_SIZE)`) and the test went; Load more is proven by `load_more_shows_only_while_older_sessions_remain`.
- [x] 2.2 (FAIL: no `read_sessions`; then PASS) GTK `a_save_keeps_the_loaded_log`: one `read_sessions(`; Save calls it with `log_reread_rows(`; an unchanged session keeps its card; the dirty mark is cleared only when it was clear before; the close still calls the dirty-checked `refresh`.
- [x] 2.3 GTK failed save: `write_ok(&toolbar_view, "log.edit.save", saved, Failed::Save)`; `log_edit_keeps_failed_saves_and_long_sessions` follows.
- [x] 2.4 (FAIL: no `reload_log_feed`; then PASS) Android: Save calls `reload_log_feed` (re-read `log_reread_rows`), then `refresh_stats`; `saving_or_undoing_a_session_refreshes_the_streak` follows. Both apps use `LOG_PAGE_SIZE`.

## Pre-build questions (fresh agent), my calls
- The dirty mark is read right before the save's write (as `commit_all_pending`), so a rename or sync during the dialog keeps it and the close reloads.
- After a re-read of N rows, Load more shows when N came back (exactly N sessions: one tap hides it, as page 1 today).
- Android: `load_log_page` takes the row count; `reload_log_feed(ui, loaded, pending, rows)`; `reset_log_feed` stays for its other callers, passing `LOG_PAGE_SIZE`. Only the Log dialog's save (`edit_save_tap`) re-reads the loaded rows; the Done screen's Save and Recovery Undo stay on page 1 (they happen off the Log).
- `delete_sessions(&[i64]) -> Result<()>`, unknown ids skipped by `uuid_by_id` in one `tx()`. Every caller of `delete_session` moves, examples and integration tests too.
- GTK commit on failure: every card and session stays, `layout()`, one "Delete failed" by `write_ok`, `log: true`; the dirty clear only on success.
- GTK re-read: sessions only; labels, places and guided names change through the dirty mark (full reload on close).
- "Save failed" anchors on `toolbar_view`: its ToastOverlay ancestor is the dialog's, and its page is in the dialog's stack (`post_toast`). No app: the dialog closes, as today.

## Review round 1 (reviewer + /code-review)
- R1.1 (important, both) A save re-read of every loaded row showed a dead Load more (N rows back = "full"). Core `log_page_from_db` reads one row past the limit and says whether more follow; both apps use it (also fixes a Log of exactly 15). Test `load_more_shows_only_while_older_sessions_remain` (FAIL against the stub, then PASS); new scenario "An edit with every session loaded".
- R1.2 (important, /code-review) GTK: a failed re-read after a save emptied the Log and cleared the dirty mark. `read_sessions` returns false and keeps what was loaded (refresh keeps its cards too); the save clears the mark only after a read that worked. Android's `reload_log_feed` and `extend_log_feed` keep `loaded` on a failed read the same way. New scenario "The re-read after a save fails".
- R1.3 (pre-existing) No message for a failed Log read: OPEN-ISSUES #545 (the message needs a new string in both apps).
- R1.4 (nit) Stale comments: `read_sessions`'s old doc, main.slint's `load_page`, sessions.rs's `delete_session`, `reset_log_feed`'s callers. Fixed.
- Rejected: Save with no app (`get_app()` None) closes the dialog silently (pre-existing): a dialog is open only on a window with its app, so it cannot happen.
- Rejected: the tests are source greps (reviewer, minor): GTK has no display in tests; the core tests carry the decisions.

## Review round 2 (fix reviewer + /code-review)
- R2.1 (important, both) R1.2's "a failed read keeps what was loaded" also kept rows across a filter change (old filter's cards under the new one, Load more from the wrong offset), and on GTK a failed refresh had already taken the mark, so stale cards stayed. Back to the old behaviour everywhere: a failed read is an empty page with Load more hidden (#545 tracks the missing message). GTK `read_sessions` still returns whether it read, so a save whose re-read fails keeps the dirty mark and the dialog's close reads again. R1.2's Android part reverted; the scenario is now laptop only ("The re-read after a save fails on the laptop"): Android has no dirty mark and reads again on its next entry into the Log.
- R2.2 (nit) The failed read's log line now carries the cause (no database or the error), in both apps.
- R2.3 (nit) `render_log_feed` and `push_log_sections_to_ui` docs name the readers and core's `log_page_from_db`.
- Rejected (pre-existing): `update_session` on a row a sync deleted returns Ok, so the edit is lost silently. One user, mostly backup: an edit on one device while the other deletes the same session is the two-device case DECISIONS keeps out; no stale card stays any more (R2.1).

## Review round 3 (fix reviewer + /code-review): minor only, fixed, no further round
- R3.1 The failed read's log line says "no database" or the error, as `write_ok` (both apps).
- R3.2 Tests guard R2.1: GTK's from-the-top replace is not behind the read's result; Android assigns the read rows unconditionally.
- R3.3 #545's wording, `reset_log_feed`'s doc, and the requirement's label-chooser exception.
- Pre-existing, tracked: no message for a failed Log read (#545).

## /simplify (four angles)
- Reuse + altitude: `delete_sessions` loops `delete_session_by_uuid` inside its transaction (savepoints), one tombstone rule. Done.
- Altitude: the "was the mark set before" dance in the save and the delete commit became `with_db_in_log` (the write leaves the Log's mark as it was); `log_dirty()` had no caller left and went. A failed re-read after a save marks the Log. Done.
- Simplification: the card reuse drops changed or gone cards in place (no second map, no take and reinsert); `log_page_from_db` takes the limit as an argument; `log_reread_rows` inlined; the Android test's two body lookups share `fn_body`. Done.
- Efficiency: `DELETE .. RETURNING` per id: superseded by the reuse fix (one shared rule beats one statement less for a handful of rows). The refresh's empty-card map and `Vec::contains` on a handful of pending ids: skipped, microseconds.
- Non-test lines +26: one transaction for the deletes, core's Load more decision for both apps and the save re-read are new behaviour; the two page-size copies, the save's own toasts, the per-row delete loops and `log_dirty()` went.

## Hand-over
Refactor package: the hardware checks are in REFACTORING.md "Hardware tests after the refactoring" (two log-writes lines). No APK or GTK build for this step.

## Commit message (proposed)
```
core, gtk, android: Log deletes in one write, saves keep the pages

Deletes waiting for Undo were written one transaction per row, so a
failure halfway left some deleted (#335). Core's delete_sessions
writes them all or none; both apps call it once, and a failure brings
every card back with one "Delete failed".

Saving the Log's dialog reloaded from page 1 and, on Linux, rebuilt
every card (#334). Both apps now re-read the rows already loaded, and
Linux keeps the card of every unchanged session; a failed save shows
"Save failed" in the dialog. Core's log_page_from_db reads one row
past the limit, so Load more shows only while older sessions remain
(it came back after such a re-read, and for a Log of exactly 15).
The page size is one core constant.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```
