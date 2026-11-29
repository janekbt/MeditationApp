# log-filter (P9: #330)

## Why
Both apps hold the Log filter's rules on their own: when a filter is
active, which dropdown row shows the filtered label, which label a picked
row means, and that a deleted label clears the filter. GTK clears a deleted
filter label in two places (`refresh`, `refresh_filter_labels`), reads the
labels in both (twice when a label change refreshes the Log), and guards the
dropdown twice (`log_filter_btn.is_active()` and `building_filter`). Android
maps a pick by re-reading the labels (`all_labels_ordered()`) instead of the
list it shows, so a label a sync added after the sheet opened shifts the
mapping and the Log filters by the wrong label: the bug GTK fixed with
`filter_label_ids`.

## What changes
- Core `db::LogFilter { notes_only, label_id }` (next to `SessionFilter`):
  `has_active()`, `row(&ids) -> u32` (the dropdown row of the filtered
  label, 0 for "All labels"), `reconcile(&ids)` (clears a label not in `ids`), `pick(index, &ids)
  -> bool` (true when the filter changed), `page(offset) -> SessionFilter`.
- GTK: `LogView` keeps one `filter: Cell<LogFilter>`; one `reload_labels(&app)`
  (labels, colour places, `reconcile`) used only by `refresh`; the popover's
  rebuild uses the labels `refresh` stored (every label change marks the Log,
  so it re-read them before it shows) and no longer reads the database;
  `set_filter_label_id` becomes `pick_filter_label(index) -> bool` (reloads
  when the filter changed); `filter_position` goes; the
  `is_active()` guards go (`building_filter` stays: `set_model` fires
  `selected`); `refresh_shown` no longer rebuilds the dropdown (it is rebuilt
  on every open; `refresh` clears a deleted label).
- Android: the shown label ids live in a `thread_local` set by
  `refresh_filter_label_items`; a pick maps through them with `pick`;
  `row` replaces the index loop; `reload_log_feed` reconciles against the
  shown ids before it reads (as GTK's `refresh`), replacing the clear in the
  dropdown builder; `filter-has-active`
  becomes a Slint binding (`filter-notes-only || filter-label-id > 0`), so
  `sync_filter_has_active` and its calls go.
- A failed label read never clears the filter, in both apps (Android
  cleared it today: an empty list looked like a deleted label).
- Android: picking the row already filtered closes the sheet without a
  reload (GTK does not reload either; its popover stays open, as before).
- Dropped from the old item: `dropdown(&labels)` (each app translates
  "All labels" and builds its own model); the tab-switch call is already gone.

## Decisions
- Janek, 2026-11-29: the package as said back (go).
- My call: `filter-has-active` as a Slint binding, not a core call from Rust:
  it is display state of two Slint properties; GTK uses `has_active()`.
- Review R1.1: an open GTK popover is rebuilt after a sync's label refresh
  (from the labels that refresh read), as Android rebuilds its open sheet.

## Where it reaches
- Core: `db/sessions.rs`, `db/mod.rs` export.
- GTK: `log/imp.rs`, `log/mod.rs` (API and source tests), `window/imp.rs`.
- Android: `ui.rs`, `ui/main.slint` (`filter-has-active`), source tests in `app.rs`.
- Translations: none. No schema, sync, migration or build-environment change.
- Docs: log spec (delta), REFACTORING.md (#330 out, P9 row).
