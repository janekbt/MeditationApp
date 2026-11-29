# Tasks: log-sections

Base: b96d5ef0fcfc6c2026bf67ad87bbd97c1b11bfd8; suites on it: core 1669 + integration 4, 11, 3, meditate-android 313, meditate (GTK) 198 ok (2026-11-29, the count-and-minutes tree, committed unchanged). Base non-test LOC: 60,758 (counted to `#[cfg(test)] mod tests`).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (no `.slint` change; `app.rs` only)
- [x] 1 Understand (said back; decision: the laptop caption drops a session waiting for Undo and hides an emptied day, as on the phone, Janek 2026-11-29)
- [x] 2 Propose (pre-build questions answered, below; approved: Janek "go" 2026-11-29)
- [x] 3 Build (suites: core 1670 + 4, 11, 3; android 313; gtk 197; clippy host all-targets, CI form and Android target clean)
- [x] 4 Review (rounds 1 to 3: reviewer + `/code-review` each; round 3 minor-only, fixed; `/simplify` below)
- [x] 5 Specs, docs, list (check-specs: only the two removed GTK test names in the living log spec, which the MODIFIED delta replaces at ship; REFACTORING: #329, #236, #496 out, the #433 grouping bullet, P9 row, three hardware lines; no doc names a removed item; no OPEN-ISSUES item)
- [x] 6 Verify and hand over (refactor package: core 1670 + 4, 11, 3; android 314; gtk 197; clippy host all-targets, CI form and Android target clean; non-test LOC 60,758 -> 60,657 (-101); hardware checks in REFACTORING.md)
- [x] 7 Ship (2026-11-29: deltas merged, folder archived, check-specs green)

## Review Focus
- Paging: a day split across pages is one section; Load more continues at offset `sessions.len()`, also after committed deletes.
- Undo window: a rebuild keeps the hidden card hidden and out of the caption; Undo restores card, caption and header; a failed delete reloads.
- A day whose cards are all hidden, then a later page brings more of that day: the header shows again with the right caption.
- Time zones and DST: the day comes from the start instant in the current zone, in core, as before (`date_group_key`).
- Guided names: a file still in the library wins; a deleted file that no session played is not read; an old database has the same events table (no schema change).
- Empty list and a filter: the empty states as before.

## 1. One grouping (#329, #433)
- [x] 1.1 (FAIL: left [] against the stub; then PASS) `a_log_day_totals_what_its_cards_show` (core): 20:00 and 10:20 on one day, 5:00 the day before: two days, newest first, rows [0, 1] total 30 min and [2] total 5 min. Fails to compile without `log_days`: stub, watch it fail, then build.
- [x] 1.2 (FAIL: left [] against the stub; then PASS) `a_hidden_session_leaves_its_log_day` (core): a 10 min and a 5 min day with the 10 min hidden: count 1, total 5 min; a day whose only row is hidden is absent; a later row of that day after hidden rows still joins its day.
- [x] 1.3 GTK: `recaption()` from `log_days`; `DateSection` keeps `outer`, `caption`, `cards_box`; `loaded_count` goes; `commit_delete_in_place` removes the card and recaptions; Undo recaptions. Source tests in `log/mod.rs` and `application.rs` follow (`log_days(` once in `log/imp.rs`).
- [x] 1.4 Android: `group_log_sessions` on `log_days`; its spec-named tests stay and now prove the wiring. `a_day_caption_sums_the_card_minutes` folded into 1.1; the two GTK source tests on the counters became `the_log_captions_come_from_core_days`; GTK's pending deletes are ids only (the stored session had no reader left).

## 2. Guided names (#236, #496)
- [x] 2.1 (FAIL: `!names.contains_key("gf-2")`; then PASS) `guided_file_names_keep_a_deleted_files_last_name` gains a second deleted file no session played: FAIL (it is in the map), then the narrowed query by `query_rows`: PASS.

## Pre-build questions (fresh agent), my calls
- Neighbours only, as Android: after a time-zone change one day can show twice, as today on the phone; GTK no longer overwrites the first one's map entry (a `Vec` of sections replaces `sections_by_key`).
- A day's positions leave out hidden rows; GTK finds a card by `cards_by_id`, as now. (After /simplify, an all-hidden day is not in the list at all.)
- GTK still opens sections on append; `recaption()` zips the sections with `log_days(sessions)` and sets caption and visibility; a committed delete removes an emptied section, and its card's section is found by the card's parent. (Superseded by /simplify: `layout()` builds the sections from `log_days`.)
- Guided names: every session in the table counts, whatever the filter or pages; a payload that does not parse is still skipped (the row is read as text, parsed in Rust); events of files still in the library are not read.
- `LogDaySectionData` keeps `count` and `total_secs` (`ui.rs` reads them).

## Review round 1 (reviewer + /code-review)
- R1.1 (important, both) GTK paired sections and days by position: a deleted day between two sections of one date, or a zone change, shifted every caption below. `recaption()` now compares the keys and rebuilds (`refresh()`) when they differ; the `ponytail:` note goes.
- R1.2 (important, /code-review) Every loaded card waiting for Undo left a blank GTK page; the phone shows its empty state. `recaption()` now picks the page: the list while a card or Load more shows, else the empty state (one `empty_page()`); the copy in `commit_delete_in_place` and `refresh` goes. This also covers the pre-existing case of deleting every loaded card with more pages left: Load more stays instead of "No sessions".
- R1.3 Tests: Android's Undo test gains an all-hidden day; the GTK source test checks the header visibility, the rebuild, the empty state, Undo's recaption, the rebuild's hiding and the Load more offset, and is named in the two Undo scenarios; the core hidden test deletes the 10:20 session; `gf-2` is renamed before its delete.
- Rejected: Android splitting one date around a hidden row of another date (/code-review nit): it needs out-of-order day keys (a zone change, an unparseable start), where the phone already shows a day twice; see the pre-build calls.
- Not a finding: check-specs names the two removed GTK tests until the MODIFIED delta merges at ship (as in earlier packages).

## Review round 2 (fix reviewer + /code-review)
- R2.1 (important, both) A Load more that found nothing returned before `recaption()`: blank page with every card waiting for Undo. `load_page` now always ends in `recaption()`, which picks the page; `refresh`'s own empty check goes.
- R2.2 (important, both) Phone and laptop chose the page differently with older sessions left. Janek (2026-11-29): the phone keeps the list with Load more too; `main.slint` `log-shows-list` (cards or Load more). Proof: `the_log_keeps_load_more_while_older_sessions_remain` FAIL, then PASS. Scenario added.
- R2.3 (important, /code-review) Drifted sections reloaded page 1 and lost the loaded pages (#342): they are now rebuilt from the loaded rows (`clear_feed`, `append_cards`).
- R2.4 (/code-review, pre-existing made visible) A failed delete's card stayed hidden while the caption counted it: its card shows again at once (the reload follows as before).
- R2.5 Tests: Android's Undo test asserts both days come back; the GTK source test pins Load more before the empty-state choice and the rebuild from loaded rows; the odd-seconds scenario also names the hidden test.
- Rejected: the empty-state rule as a core function (/code-review nit): it is "cards or Load more", one line per shell where the view lives; core has no page state. Recomputing day keys of every loaded row per change (/code-review nit): about 2000 date formats at most, once per press.

## Review round 3 (fix reviewer + /code-review), minor only: fixed, no more rounds
- R3.1 `recaption()` called itself after a rebuild; it now falls through to the captions (no recursion).
- R3.2 Stale comments: `ui.rs` (`has_filter` line, `imp.rs:156-197`), `main.slint` (`n == PAGE_SIZE`), `load_more`'s doc; `LogDay.start_unix` says it can be a hidden row's (only its date shows).
- R3.3 (pre-existing) `commit_all_pending` took the pending ids before checking for the app: it checks first.
- R3.4 Tests: `load_page` has no early return; Android's commit leaves `log-has-more` alone.

## /simplify (four angles)
- Altitude: GTK grouped on append and then checked itself against core (the drift rebuild of R1.1/R2.3). Now `layout()` builds the sections from `log_days` on every change and parents the loaded cards into them; a card waiting for Undo is simply left out. Gone: `DateSection`, the section list and key check, `clear_feed`, `append_session_to_feed`, `is_pending_delete`, `commit_delete_in_place`, every `set_visible` on cards. Core drops hidden rows before grouping, so no all-hidden day and no `date_key` in `LogDay`; Android's filter goes with it.
- Simplification: Android's `LogDaySectionData.date_key` had no reader left: gone (its test reads the day from `start_unix`); `empty_page()` had one caller: inlined into `layout()`.
- Reuse: `local_noon` replaces the test closure in `the_longest_session_names_its_year_only_from_an_earlier_year`; `guided_session()` moved to `db::test_helpers` and builds the session in the guided-name test.
- Efficiency: nothing worth a change (every loaded row's day key per change, under a millisecond at 2000 rows). `layout()` re-parents every loaded card per change: a Librem 5 check with many pages loaded is in the hardware list.
- Suites after: core 1670 + 4, 11, 3; android 314; gtk 197; clippy host all-targets, CI form and Android target clean.

## Proposed commit message
```
core, gtk, android: Log days from one grouping

#329: core's log_days groups the Log into days and totals what the cards
show; both apps lay their sections out from it. The laptop drops a session
waiting for Undo from its day at once and hides an emptied day, as the
phone did, and both keep Load more while older sessions are left.

#236, #496: the Log reads the names of deleted guided files only for
files a session played.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```
