# Tasks: log-feed

Base: 4eae1f9660c4293f29ce4e9513358db781633a21; suites on it: meditate-android 315 ok (2026-11-29; core and GTK untouched by this change). Non-test LOC 60,617.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back, Janek "go" 2026-11-29)
- [x] 2 Propose (pre-build questions answered below; approved: Janek "go" 2026-11-29)
- [x] 3 Build (android 318; Android-target clippy clean)
- [x] 4 Review (rounds 1 and 2: reviewer + `/code-review` each; round 2 changed only a test and wording; `/simplify` below)
- [x] 5 Specs, docs, list (check-specs green; translations spec names the renamed test; REFACTORING: #398 and #457 out, P9 row, one hardware line, #456's `put_rows` note)
- [x] 6 Verify and hand over (refactor package: android 319; clippy Android target and CI form clean; emulator check above; non-test LOC -38: app.rs +49 (put_rows moved in, LogNames), ui.rs -42, main.slint -45, counted without the test modules; loc.sh counts `log_feed_tests` as code; hardware checks in REFACTORING.md)
- [x] 7 Ship (delta merged, archived, check-specs green; commit after Janek's go)

## Review Focus
- Load more, a delete, Undo and the midnight tick with the list scrolled: no jump, the right card under the finger.
- Every path that changes a label or guided name the Log shows reloads the lookups (rename, delete, merge, sync, tab switch, import, Delete All).
- An empty Log, a filtered empty Log, a Log of exactly one page (no Load more row).
- `put_rows` callers that relied on a new model when the count changed.

## 1. Android
- [x] 1.1 (FAIL: "grown in place"; then PASS) `put_rows_changes_a_list_in_place` (android, host): a `VecModel` of [1, 2, 3] put to [1, 5, 3, 4] keeps the same model (the setter is not called), row 1 is 5, row 3 is 4; put to [1] leaves one row; on an empty non-Vec model the setter gets [7].
- [x] 1.2 (FAIL; then PASS) `the_log_is_one_virtualized_row_list` (android, source): main.slint has `in property <[LogRow]> log-rows`, one `ListView` whose only child is `for row[idx] in root.log-rows`, no `LogDaySection`, no `log-sections`, one empty state; `render_log_feed` uses `put_rows(ui.get_log_rows()`. Existing Log source tests follow.
- [x] 1.3 (FAIL; then PASS) `the_log_reads_its_names_on_reload_only` (android, source): `render_log_feed` calls no `load_label_name_map`/`lock_db`; `reload_log_feed` reads the lookups before rendering and keeps the last ones when a read fails; the label rename, delete and merge handlers and `refresh_after_pull`'s `refresh.log` call `reset_log_feed`.

## Pre-build questions (fresh agent), my calls
- A reset that shortens the list under a deep scroll: the offset stays and Slint's Flickable puts it back in bounds (`items/flickable.rs:104`, out-of-bounds handler), as today. No scroll-to-top.
- Rows after a delete or Undo shift their data in place; a small settle of the estimated heights below the touched row is fine (today every card was rebuilt). No index-exact insert/remove.
- A failed lookup read keeps the last lookups (scenario "The names cannot be read on a reload").
- The hardware line covers the Log and one look at a delete in the preset, label and guided lists (`put_rows` now shifts rows there too).
- Seen, already listed: `truncate_note_for_card`'s "…" is OPEN-ISSUES #434.

## Review round 1 (reviewer + /code-review)
- R1.1 (critical, reviewer) Material 1.0's `ListView` (an empty `inherits ScrollView`) lacks the `content-*` lengths Slint 1.18's compiler asks for (`object_tree.rs:2892`), so the rows were neither virtualized nor laid out. Now a `component ListView inherits Flickable` in main.slint with `visible-width`/`visible-height`, which the compiler accepts ("Custom ListView is OK"); the Material import goes. Its test asserts the component and that Material's ListView is not imported. Moot with it: /code-review's narrower cards (the ScrollView's scroll-bar gutter) and the thumb behind the bars; there is no scroll bar, as before. Proposal: "Visible: nothing".
- R1.2 (minor, reviewer) "Keeps the last names" was proven by a grep: the merge is `app::LogNames::update` with a host test `log_names_keep_the_last_on_a_failed_read` (failed against a no-op stub, then passed); `reload_log_names` is the three reads into it.
- R1.3 (minor/nit, both) A local guided rename or delete did not reach the cached names (only the tab switch did): `guided_files_changed` calls `reload_log_names()`, which also covers a sync's `refresh.guided`. Asserted in `the_log_reads_its_names_on_reload_only`.
- R1.4 (nit, /code-review) A header wider than the page could make the feed scroll sideways (the ListView sizes `content-width` from its widest row): `content-width: self.width`, as the old Flickable.
- R1.5 (nit, /code-review) `put_rows` added rows one by one: the tail is one `extend`.
- Accepted, hardware line (nit, /code-review): after a delete the next session's data moves into the tapped row's item, which may still show the trash button's ripple; the same for the other `put_rows` lists.
- Rejected (nit, /code-review): log the `lock_db()` None case in `reload_log_names`: no database at all is the startup failure, not a failed read (as decided in log-filter); the names stay as they were.
- Emulator check after R1 (MCP debug APK, slint-api35, 40 sessions): the feed lays out as before (headers, cards, insets above the nav bar, Load more last); 8 of 15 loaded cards built, 10 of 30 after Load more (virtualized); Load more appends without a jump and recounts the day; a delete drops the card and recounts its day without a jump; the timed-out Undo committed and the list stayed right.

## Review round 2 (fix reviewer + /code-review on R1)
- R2.1 (reviewer, "critical" by the TDD rule) R1.4's `content-width: self.width` had no test: asserted in `the_log_is_one_virtualized_row_list` (failed with the line removed, passes with it).
- R2.2 (minor, reviewer) "as GTK" held only for labels and places; GTK's `reload_guided_names` drops the guided names on a failed read. Wording fixed in the proposal. Not moved to core: it is how each shell caches its lookups, not a rule core decides; GTK's guided fallback (the stored name) is the same either way.
- Rejected, for Janek (important, /code-review): a finger held on a card or its trash button while a reload shifts the rows (a sync landing mid-press) releases on the row's new session. Before, the rebuild dropped the press. A sync finishing inside a tap's ~100 ms press is not a real case for one user; a wrong delete still shows "Session deleted" with Undo. Catching the id at press time would mean hooking Material's IconButton press; not done.
- Accepted, hardware line (nit, /code-review): the session ring's beads now glide between sessions when their count changes (`put_rows` keeps the items, `BellRingView` animates their place).
- Rejected (nit, /code-review): a failed names read only reaches the log: #545, as in the spec scenario.
- Rejected (nit, /code-review): `LogNames` into core: as R2.2.
- Pre-existing (/code-review): a long day header is clipped, not wrapped: OPEN-ISSUES #462 ("the Log section date has no wrap").
- R2 changed only a test and wording: no further round.

## /simplify (four angles)
- Done: `log-has-more` was a Slint property only Rust read: now `LOG_MORE` (thread-local next to `LOG_NAMES`); the property goes.
- Done: `push_log_sections_to_ui` folded into `render_log_feed`, its only caller.
- Done: `LogNames::update`'s three matches are one `keep` helper.
- Done: a duplicate assert left in `log_cards_name_the_guided_file`; `log_sections_render_through_core` renamed `log_day_headers_render_through_core` (translations spec follows); `with_borrow`/`with_borrow_mut` on the thread-locals.
- Skipped (efficiency, the agent advised leaving it): a sync with both `refresh.guided` and `refresh.log` reads the names twice; a few small queries per sync, not a hot path.
- Skipped (reuse): `LogNames` into core, as R2.2.
