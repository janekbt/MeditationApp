# log-feed (P9: #457, the Log half of #398)

## Why
The phone's Log is a `for section` / `for item` in a plain Flickable:
every loaded card is a live item tree, and every render (Load more, a
delete, Undo, a save, a tab switch, the midnight tick) hands Slint new
`VecModel`s, so it drops and rebuilds every card. Each render also reads
three lookups from the database (label names, colour places, guided
names), which only change with a label or guided file. The two empty
states differ only in two strings.

## What changes
- Android: one flat row model `log-rows: [LogRow]` (a day header, a card,
  or the Load more row) in a `ListView`, which the Slint compiler
  virtualizes (only rows on screen are built; a `ListView` takes a single
  `for`, so Load more is the last row). `LogDaySection` goes. The
  `ListView` is a small `component ListView inherits Flickable` in
  main.slint: Material 1.0's lacks the `content-*` lengths Slint 1.18's
  compiler asks for (review R1.1).
- `put_rows` moves to `app.rs` and changes rows in place also when the
  count changes: it updates the common rows, appends or removes at the
  end; a new model only when the property holds none. Load more then only
  adds rows; a delete shifts the data of the rows after it. All its
  callers get this.
- The three lookups live in a `thread_local`, read by `reload_log_feed`
  (GTK's `refresh` does the same) and used by `render_log_feed` and Load
  more. Every label or guided change that can show in the Log already
  reloads it (rename, delete, merge, a sync's `Refresh.log`, the tab
  switch); a guided-file change re-reads them too (review R1.3).
  `group_log_sessions` takes the lookups as one struct (`LogNames`), whose
  `update` keeps the last names when a read fails.
- One empty state, its two texts chosen by `filter-has-active`.
- Visible: nothing (no scroll bar, as before).

## Decisions
- Janek, 2026-11-29: the package as said back (go).
- My call: the row spacing (14 px before a header and Load more, 8 px
  before a card) and the insets on the first and last row, so it looks
  as today.
- My call: a failed lookup read keeps the last lookups (as GTK's
  `reload_labels` for labels and places; GTK's `reload_guided_names`
  drops the names, so its cards show each session's stored name), so a
  passing failure does not leave every later render without names; it is
  logged.

## Where it reaches
- Android: `src/ui.rs`, `src/app.rs` (`put_rows`, lookups struct, tests),
  `ui/main.slint`.
- Core, GTK: none. Translations: none (same strings). No schema, sync,
  migration or build-environment change.
- Docs: log spec (delta), REFACTORING.md (#457 and #398 out, P9 row, a
  hardware line).
