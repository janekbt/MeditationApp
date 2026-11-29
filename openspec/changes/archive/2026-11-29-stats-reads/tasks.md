# Tasks: stats-reads

Base: 9dfb3b957a3400a983729dc3d8cf5dede6bbaf3f; suites on it: meditate-core 1680 + integration 4, 11, 3 ok (2026-11-29, rerun now); meditate-android 312 and meditate (GTK) 196 ok at the commit of this same code. Base non-test LOC: 58,505.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Stats page in `main.slint`, `ui.rs`)
- [x] 1 Understand (P9 split into four changes, Janek "go"; decisions in proposal.md)
- [x] 2 Propose (approved: Janek "go" 2026-11-29)
- [x] 3 Build (suites: core 1672 + 4, 11, 3; android 313; gtk 197; clippy host all-targets, CI form and Android target clean; check-specs green; non-test LOC 58,505 -> 58,286)
- [x] 4 Review (one reviewer plus `/code-review`; three rounds, the third minor-only; `/simplify` applied)
- [x] 5 Specs, docs, list (check-specs green; ARCHITECTURE: the read snapshot; REFACTORING: #297, #220, #332, #294 out, #398 Log half and #496's guided rest kept, #338's Stats bullet trimmed, #58's heatmap bullet out, P9 row, three hardware lines; OPEN-ISSUES: #308 moved to P15 with its other reads, #462's Stats part out)
- [x] 6 Verify and hand over (refactor package: simulated tests after /simplify: core 1673 + 4, 11, 3; android 313; gtk 197; clippy host all-targets, CI form and Android target clean; check-specs green; non-test LOC 61,062 -> 60,891 (-171, counted to `#[cfg(test)] mod tests`); hardware checks in REFACTORING.md)
- [x] 7 Ship (deltas merged, folder archived, check-specs green; committed and pushed on Janek's "go")

## Review Focus
- An empty log -> the page reads as today: placeholders, NoData insight, empty chart bars of zero, heatmap level 0; covered by the existing insights and contrib tests plus `the_stats_page_counts_one_history_everywhere`'s empty half.
- A session dated in the future -> streaks, goal, 30-day sums and chart stop at today; the total and count include it, as today (`total_seconds_from_db`, `count_sessions_from_db` counted every row).
- A start stored in another text form (a space instead of "T") -> the day is still its first ten characters; the since-range uses `start_iso >= 'YYYY-MM-DD'`, which orders the same.
- An old database -> no schema change.
- A second device -> a sync's write at reload: WAL reads don't block; a failure is the new message.
- Another language -> the new message in nine languages per app; long German values wrap (MANUAL).
- Midnight -> the day watch reloads; `today` is taken once per reload and passed to every figure.
- The chart period toggle while the log is unreadable -> message, chart kept.

## Pre-build questions (fresh agent), my calls
- Android notice: the bell names' path (`show_notice_when_free`, a still-due re-read that fills the page instead of a false alarm), so it never replaces an Undo offer; a guard per kind (R1.2).
- Android: the notice only while Stats is on screen; entering Stats refreshes anyway, so a failure off-screen is said on arrival.
- GTK: a failed reload marks Stats dirty again, so the next visit retries.
- A failed period change: the toggle goes back to the period the bars show (both apps). GTK's Bars/Line redraws the chart on screen (R1.4); Android's Bars/Line and size re-read stay for #456.
- Labels: placed by fraction of the row (Android `x`/`width` from index/span over n, GTK homogeneous `Grid`, column spacing 0); a label of span 1 is centred on its bar, a wider one starts at its bar's left edge.
- A start that can't be parsed stays skipped in every day figure, as today; Total and Sessions count every row (R1.7).
- GTK with no database: the same toast, placeholders kept.
- The streak rules become pure functions in `db/sessions.rs` (current and best over the days); `Database::streak` and the page use them, so GTK's Timer chip and Android's streak line (from the page) share one rule; the existing streak tests keep their names and file.

## 1. One read (#297, #220, #332, #398 Stats half, #496)
- [x] 1.1 `insights::stats_page_from_db(db, today, now_unix, week_start_dow, period) -> Result<StatsPage>` and `chart_from_db(db, today, period) -> Result<Vec<(NaiveDate, i64)>>`; streaks as pure functions over the days; `input_from_db`, `goal::today_from_db`, `get_best_streak_from_db`, `get_running_average_secs_from_db`, `total_seconds_from_db` out (`get_daily_totals_from_db` stays: the page's one history read) (their tests move to the pure functions or the page test). Median by `LIMIT 1 OFFSET`; the since-read a plain range; `query_rows` for day totals, active months and days, distinct days; `query_one` for the median and the hours. Proof: `the_stats_page_counts_one_history_everywhere` (stub first, FAIL then PASS); existing streak, median, chart, insight and contrib tests stay green.
- [x] 1.2 Errors (#308): Proof: `an_unreadable_log_is_an_error_not_an_empty_page` FAIL (the stub returns an empty page) then PASS; the log made unreadable by renaming the sessions table.

## 2. Dates as dates (#294, #338 month list)
- [x] 2.1 `chart_series` and `aggregate_for_chart_period` on `NaiveDate`, months by year and month; `ContribCell.date: NaiveDate`; `week_over_week` and `InsightInput.daily_totals` on `NaiveDate`. Refactor: the existing tests change their inputs only.
- [x] 2.2 `chart_x_labels(bars, days) -> Vec<XLabel { index, kind, span }>`, only labelled bars, each spanning to the next; replaces the per-bar month list in both apps. Proof: `each_chart_label_reaches_to_the_next_one` FAIL then PASS; the `x_label_kind_*` tests move onto it.

## 3. GTK (#332)
- [x] 3.1 `reload_all` one `with_db` over the page; each `reload_*` takes its part; the toggle calls `chart_from_db`; a failure: `show_in_view(gettext("Stats can't be read"))`, nothing overwritten. x labels in a homogeneous `gtk::Grid`, each label spanning its columns. Mini-stat values `wrap`, no `ellipsize`. Proof: `a_failed_stats_read_says_so_and_keeps_the_page` (source test: the view only runs in a window) FAIL then PASS; `a_weekday_label_is_the_whole_short_name` moves onto the new labels.

## 4. Android (#398 Stats half, #462 Stats part)
- [x] 4.1 `refresh_stats` one lock over the page, renders the chart from it; `refresh_chart` = lock + `chart_from_db` + the same render; a failure or no database: the "can't be read" notice, nothing overwritten. Chart labels as a model of `{ text, index, span }`, placed by `x`/`width` on the bar row's slots. `wrap: word-wrap` on the goal line, the tile values and the label rows. Proof: `a_failed_stats_read_says_so_and_keeps_the_page` (source test: `ui.rs` doesn't run on the host) FAIL then PASS.

## 5. Translations
- [x] 5.1 "Stats can't be read" in nine languages, both apps; `build-aux/update-translations.sh`, `cargo test -p meditate i18n::`, `msgfmt --check`.

## Build notes
- 1.1/2.1 were done together: the page test needed `ContribCell.date` as a date. `the_stats_page_counts_one_history_everywhere` failed on the stub (line 314, the empty page's NoData), then passed.
- 1.2: the page's reads all use `?`; the test was checked by turning the chart's read back into `unwrap_or_default()`: it failed, then passed again.
- 2.2: checked by dropping the span growth: both label tests failed.
- `DbError::DateOutOfRange` is gone: the best streak compares `pred_opt()` with the day before, so no date at the calendar's end needs an error.
- Removed with their tests (covered by the page test): `get_best_streak_from_db` (the best-streak tests use the pure function in the same file, same names), `get_running_average_secs_from_db`, `total_seconds_from_db`, `goal::today_from_db`, `insights::input_from_db`.
- Shell tests (3.1, 4.1) were written after the code; on the base they fail (the functions they read don't exist).
- GTK po: msgmerge marked the new msgid fuzzy with "Sounds and patterns can't be read"; replaced with the translation, no fuzzy entry left.

## Review round 1 (reviewer + `/code-review` high)
Fixed:
- R1.1 GTK Week toggle named "7d", `ChartPeriod::Week` is "1w": a failed change from Week selected nothing. Renamed to "1w"; the GTK test now checks every toggle name round-trips (failed on "7d", then passed).
- R1.2 Android: one guard for both "can't be read" notices, so a waiting names notice swallowed the Stats one. A guard per kind (`NAMES_SAYING`, `STATS_SAYING`).
- R1.3 The goal setting's read swallowed its error inside the page. `goal::daily_goal_mins_from_db` returns `Result` (one reader; Preferences in both apps keep the default on a failure). `an_unreadable_log_is_an_error_not_an_empty_page` now also breaks the labels and the settings table alone (settings failed, then passed).
- R1.4 GTK Bars/Line re-read the database and, on a failure, showed bars under "Line". It now redraws the chart on screen, no read; the period revert no longer reads twice (`reread_chart` returns when the toggle is back on the shown period).
- R1.5 GTK said "Stats can't be read" over the Timer at startup (the warm-up reload). The toast only while the view is mapped, as Android only on its Stats page; the stale mark has the next visit say it.
- R1.6 Android's waiting notice: not after leaving Stats, and one read (it fills the page from it) instead of two. `refresh_stats` split into the read and `show_stats`.
- R1.7 Total and Sessions now come from one `COUNT`/`SUM` over every row, so an unparseable start no longer leaves the Total short of the count.
- R1.8 Notes in tasks 1.1 and 4.1 corrected; the GTK test also checks the period-change failure arm.
Rejected: none.

## Review round 2 (fix reviewer + `/code-review` high)
Fixed:
- R2.1 No test had a start that isn't a date, so R1.7 could revert unseen. The page test adds one: Total and Sessions grow, no day does (checked by restoring the old sum: failed, then passed).
- R2.2 The page's reads ran as separate statements; a sync committing in between showed Sessions with today's new session and the ring without. `Database::snapshot` runs the page in one read transaction. Proof: `a_read_snapshot_sees_one_moment_of_the_log` (db/mod.rs; failed with the BEGIN taken out, then passed). New scenario in the delta.
- R2.3 Android put the toggle back to Week when no chart was shown yet; `SHOWN_PERIOD` is an `Option`, as GTK's `shown`.
- R2.4 The GTK source test now checks R1.4 (Bars/Line redraws, no read) and R1.5 (toast only when mapped).
- R2.5 `count_sessions_from_db` had only test callers left: `#[cfg(test)]`.
- R2.6 Notes above corrected (guards, Bars/Line, Total, `query_one`).
- R2.7 Android chart label row: its height from a sample label in the language's font, not a fixed 12px (CJK line height).
- R2.8 GTK heatmap caption: its right month from the page's today cell, as Android, not a second clock read.
Rejected, with reason:
- Preferences (both apps) show the default goal when its read fails, and a tap then saves over it (pre-existing). Janek: not worth a fix, the setting only fails to read with a damaged file; the reader class stays with #502 (P15).
- Android Bars/Line and plot-size changes re-read the database (a failure says "can't be read" for a redraw): #456, change android-stats-log-ui of this package, rebuilds exactly that path.

## Review round 3 (fix reviewer + `/code-review` high): minor only, fixed, no further round
Fixed:
- R3.1 The snapshot scenario's test only ran the helper; the page could drop `snapshot` unseen. `a_sync_writing_mid_read_lands_in_no_figure` (insights.rs) has a sync connection write between the page's first read and the rest (a test-only hook); failed with the snapshot taken out, then passed. The helper-only test went.
- R3.2 The week card took its day from `now_unix`, the rest from a second clock read (`today`): `stats_page_from_db` takes only `now_unix` and derives today from it.
Rejected, with reason:
- Android's Timer streak line stays as it was when a Stats read fails off the Stats page, without a message: the same unreadable-file case Janek ruled not worth handling (above); entering Stats says it.
- Longest and typical session count a session dated in the future: pre-existing and the same rule as Total and Sessions (every row); the day figures stop at today.
- The shell source tests were written after their code (noted under Build notes); said at the hand-over.

## /simplify (four angles), applied
- One clock read for the chart too: `chart_from_db(db, now_unix, period)`; both apps' read helpers hand the closure `unix_now()`, no `today`.
- `chart_x_labels(bars, period)` matches on `ChartPeriod`, not on 7 and 28.
- The GTK Timer chip's streak reads the same day totals as the page (`get_streak_from_db`); `distinct_session_days_ascending`, `Database::daily_totals` and `Database::streak` gone.
- The period read once per reload in both apps (Android passes the index to `stats_page`, `show_stats`, `render_chart`).
- The page read cuts its windows out of the sorted history by `partition_point` instead of copying it; the heatmap gets 13 weeks, the chart its window.
- GTK: the empty placeholder per bar out of the label grid (the labels cover every column); the caption's two month chains one closure; `ShownChart` alias.
- Android: `ChartBar` with one field is a plain `[float]`; stale comments and an empty block scope out.
- Tests: `noon` through `time::local_naive_to_unix`; the date_math test helper `day()` replaced by `ymd`.
Skipped: a core helper for "the period to go back to" (altitude #4): it would wrap one `Option` per app in a type, no shorter than the two three-line copies.

## Commit message (draft, step 6)
```
stats: read the Stats page in one pass, say when it can't be read

The Stats page read the day totals up to six times per reload, in
both apps, parsed dates back from text, and turned a failed read
into an empty history. Core now reads the whole page from one
snapshot: one day-totals read feeds the goal, both streaks, the
sums, the week card, the heatmap and the chart. A failed read keeps
the page and says "Stats can't be read" while Stats is on screen.
Chart labels span to the next label, so the phone shows them in
full; the goal line, the tiles and the label rows wrap.

REFACTORING #297, #220, #332, #294, the Stats half of #398, most of
#496; OPEN-ISSUES #308 (the Stats page) and #462 (its Stats part).

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```
