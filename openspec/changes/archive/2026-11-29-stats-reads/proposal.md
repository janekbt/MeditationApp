# stats-reads

## Why
Each Stats reload reads the day totals up to six times in both apps (goal, heatmap over the whole history, insights, chart, streaks twice), parses dates back from text, and turns every failed read into "no data": a damaged file or a storage error shows 0 minutes and no streak, as if the history were gone (OPEN-ISSUES #308). On the phone, long values on the Stats page end in "…" (#462). REFACTORING #297, #220, #332, #398 (Stats half), #496, #294, part of #338 (the chart's month list).

## What Changes
- Core reads the whole Stats page in one pass: one day-totals read feeds the goal, both streaks, the total, the 30/60-day and 7-day sums, the week card, the heatmap and the chart; the other figures (count, median, longest, hours, labels, goal setting) in the same borrow. The chart period toggle re-reads only the chart.
- A failed read is an error: both apps show "Stats can't be read" and keep what the page showed.
- Dates travel as dates (chart bars, heatmap cells, week card); the apps no longer parse text.
- The chart's x-axis labels come from core with the bars they cover: each label reaches to the next one, so "Apr 17" in the 4-week view shows in full on the phone; both apps lay them out that way.
- Phone Stats: the goal line, the three tile values and the label rows wrap instead of "…"; on Linux the tile values wrap too.
- Median by `LIMIT/OFFSET`; the day-totals-since read by a plain range that can use the start index; the stats readers through `query_rows`.
- Left out: the Timer's streak chip (GTK `timer/imp.rs`, its own read, not Stats); the Log (change log-sections); Android chart rebuild on size and toggle (#456, change android-stats-log-ui); `guided_file_names_from_db` under #496 (rewritten by #236 in log-sections).

## Decisions
- A failed read: message "Stats can't be read", the page keeps its last values; on the first open the placeholders stay (Janek, 2026-11-29).
- Mini-stat values too long for a tile: wrap inside the tile, tiles equally tall (Janek).
- 4-week chart labels: each label starts at its bar and reaches to the next labelled bar, every period (Janek).
- The goal line and the BY LABEL rows wrap (my call; same rule, no layout choice).
- Linux mini-stat values wrap instead of ellipsize, the same rule on the Librem 5 (my call).
- The heatmap now shares the whole-history read the streaks need anyway, instead of a 91-day read of its own (my call: one scan instead of five).
- The message shows each time a reload fails; GTK's toast replaces itself, Android uses the "can't be read" notice path the bell names use (my call).

## Capabilities
### Modified Capabilities
- `stats`: a failed read says so; long values and chart labels show in full.

## Impact
- Core: `insights.rs` (the page read replaces `input_from_db`), `goal.rs` (`today_from_db` out), `contrib.rs`, `date_math.rs`, `db/sessions.rs`, `db/mod.rs` exports.
- GTK: `stats/imp.rs`, `data/ui/stats_view.blp`, `application.rs` (its source test names the new read).
- Android: `src/ui.rs` (refresh_stats, refresh_chart), `ui/main.slint` (Stats page), `src/app.rs` (its source test).
- Translations: new "Stats can't be read", nine languages in each app.
- Data: none.
- Android build environment: untouched.
- Docs: `openspec/specs/stats/spec.md` (deltas), REFACTORING.md (items out, P9 note), OPEN-ISSUES.md (#308 Stats part, #462 Stats part), ARCHITECTURE.md if it names the readers.
