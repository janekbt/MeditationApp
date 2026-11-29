# log-sections (P9: #329, #236, #496, the grouping half of #433)

## Why
A Log day's caption ("3 sessions · 1h 4m") is counted by hand three times in
GTK (append, delete, and a `loaded_count` that is always `sessions.len()`);
#35 and the "counted twice" fix came from these copies. Android computes the
same in its own tested `group_log_sessions`, which converts each start to
local time three times. GTK leaves a deleted session in the caption during
the Undo time and keeps a day's header when its only card is hidden; Android
drops both at once. Every Log rebuild parses every guided-file event in the
database (#236) by a hand-written query (#496).

## What changes
- Core `format::log_days(rows)`: one grouping of neighbouring shown rows by
  local day, as Android did. Each row is `(start_unix, duration_secs, hidden)`
  (hidden: waiting for Undo, counted nowhere); each day has its first start,
  the positions of its rows and the total its cards show
  (`log_card_total_secs` becomes private to it).
- GTK: cards are built once per loaded session; one `layout()` after a page,
  a delete, an Undo and a committed delete puts the shown cards under
  `log_days(sessions)`'s days with their captions (/simplify: the sections
  are core's days, no own grouping). The `DateSection` counters and
  `loaded_count` go; the page offset is `sessions.len()`.
- Decision (Janek, 2026-11-29): during the Undo time the laptop caption drops
  the deleted session and a day with no card left loses its header, as on the
  phone; Undo brings both back.
- Android: `group_log_sessions` builds its cards from `log_days`.
- `guided_file_names_from_db`: the event names only for files no longer in the
  library that a session played (by `events_target_idx`), via `query_rows`.
  The Log cards show the same names.

## Where it reaches
- Core: `format.rs`, `db/guided_files.rs`.
- GTK: `log/imp.rs`, its source tests in `log/mod.rs` and `application.rs`.
- Android: `app.rs` (`group_log_sessions` and its tests).
- Translations: none (no new or changed text).
- Docs: the log spec (two TEST lines, one new scenario), REFACTORING.md (#329,
  #236, #496, the #433 grouping bullet, the P9 row, hardware lines).
- No schema, sync, migration or build-environment change.

Dropped: caching Android's three lookup maps (#398's Log half); it goes with
the Android feed rewrite (#457), which changes those render paths.
