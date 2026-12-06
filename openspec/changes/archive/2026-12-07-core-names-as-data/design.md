# Design: core-names-as-data

## Context
`labels`, `presets`, `guided_files` and `vibration_patterns` declare
`name TEXT NOT NULL COLLATE NOCASE UNIQUE`. A peer's row whose name is
already taken hits that constraint during recompute, and `claim_name`
then renames one row of the pair without an event. Later
`reclaim_suffixed_names` recomputes every suffixed row after each pull.
Wipe Local runs `DELETE FROM events` but keeps the bundled rows of
`bell_sounds` and `vibration_patterns`. Both break "a row is the rebuild
of its events", which part 2c's generic rebuild needs.

## Goals / Non-Goals
- Goal: after any pull, upgrade or Wipe Local, every synced row equals
  the rebuild of its events.
- Goal: no change to the wire format, so 26.11.x peers keep working.
- Non-goal: the generic rebuild, #227, #238 (part 2c).
- Non-goal: bell sounds (no UNIQUE today, nothing to change).

## Decisions
1. **Drop UNIQUE on the four name columns, keep COLLATE NOCASE.**
   Recompute upserts write the event's name as it is. Delete:
   `claim_name`, `reclaim_suffixed_names` and its two calls,
   `conflict_suffixed_name`, `strip_conflict_suffix`, and the suffix
   stripping in `emit_event` (`events.rs:561`).
   `is_unique_constraint_error` and `map_unique_err` stay only where a
   uuid UNIQUE still needs them; if nothing needs them, they go too.
   - Rejected: adding the suffix when reading. It still needs a holder
     rule, a dialog for the pairs and a lookup that handles two hits;
     only where it lives would change.
   - Rejected: keeping UNIQUE and dropping only the reclaim. Rows would
     then stay renamed for good, and differ per device.
2. **Labels check names before writing.** `insert_label_with_uuid` and
   `update_label` call `is_label_name_taken_from_db` (case-insensitive
   through the column collation, own id excluded) and return
   `DuplicateLabel`, as the other kinds do with `refuse_taken`. The
   seed's swallow of `DuplicateLabel` keeps working unchanged.
3. **One label of a shared name for imports.** `label_for_import`
   matches a name with `ORDER BY uuid LIMIT 1`, so every device picks
   the same label. It skips local labels whose uuid belongs to one of
   the file's own labels of that name, which come back under their own
   uuid (review round 1). Only the smallest-uuid of the file's labels of
   a name may join a label here by name; the others come back under
   their own uuid, and a file label without a uuid joins by name (review
   round 2). The file's names lose their own suffix first.
8. **A row's own suffix is dropped on every rebuild** (review round 1).
   Releases up to 26.11.1 sent the suffixed name in later edits of the
   row (starring, config, rename). The four recomputes and the import
   therefore store `plain_name(name, uuid)`; the SQL strip in the
   upgrade only matters for rows with no events.
4. **Conflict listing by name.** `list_label_conflicts` takes the
   labels in uuid order and groups them by lowercased name. In each
   group, every label after the first is a duplicate of the first,
   unless its uuid is in the dismissed list. `LabelConflict` keeps
   `base_id`, `base_name`, the duplicate's id and uuid, and its session
   count. The `suffixed_*` fields are renamed to `duplicate_*`, and
   `suffixed_name` goes.
   - Grouping uses `to_ascii_lowercase()`, as SQLite's NOCASE folds, so
     "Äpfel"/"äpfel" (allowed on one device) raise no question.
5. **Wipe Local keeps the events of kept rows.**
   `DELETE FROM events WHERE target_id NOT IN (SELECT uuid FROM
   bell_sounds WHERE is_bundled = 1 UNION ALL SELECT uuid FROM
   vibration_patterns WHERE is_bundled = 1)`. The clock becomes
   `SELECT COALESCE(MAX(lamport_ts), 0) FROM events`. The Box Breath
   phases stay as they are (deleted, reset to defaults with no events),
   because their recompute leaves a row alone when it has no event.
6. **The upgrade rebuilds the four tables once and strips the stored
   suffixes in SQL** (migration plan). No replay is needed.
7. **A backup file keeps two labels of one name apart.** In
   `data_io.rs`, `Labels::index` keys a label by its uuid when the file
   has one, and by its lowercased name otherwise (Insight Timer,
   hand-made files). Today a backup's two "Walking" labels differ by the
   suffix. Without this change they would merge into one on restore,
   and the second label's sessions would move to the first.

## Risks / Trade-offs
- **Going back to 26.11.x after the upgrade.** It opens the database
  (`SCHEMA_VERSION` unchanged, `CREATE TABLE IF NOT EXISTS` leaves our
  tables alone). Its `claim_name` only acts on a UNIQUE error, which can
  no longer happen, so it stores same-named rows as they are.
  - Its own name checks run in Rust (`refuse_taken`), except for
    labels, where a local duplicate would now be accepted there. That is
    a downgrade-only gap, and acceptable.
  - Coming back to this build finds no UNIQUE and does nothing.
- **A 26.11.x peer** keeps suffixing in its own database, with no event.
  Its rename of a suffixed row emits the stripped name. Nothing it sends
  changes.
- **Same name, different case from a peer** ("walking" vs "Walking"):
  stored as two labels, grouped as one conflict, and the dialog shows
  the first label's spelling.
- **A pair suffixed the old way** (on the smaller uuid, before
  `claim_name`) and dismissed by that uuid gets asked about once more
  after the upgrade. Accepted: one question, answered with Keep Both
  again.
- **Table rebuild with foreign keys.** `sessions.label_id` and
  `session_in_progress.label_id` reference `labels(id)` with `ON DELETE
  SET NULL`. Dropping `labels` while foreign keys are on would null
  every session's label. See the migration plan.

## Migration Plan
In `Database::init`, before line 379 of `mod.rs` (the batch that turns
foreign keys on and runs `schema()`), call `drop_unique_names(&conn) ->
rusqlite::Result<bool>`. `Database` does not exist yet at that point, so
the step works on the raw connection.

1. **Detect.** Look for `COLLATE NOCASE UNIQUE` in `sqlite_master.sql`
   of the four tables. If none has it, return `false`. Fresh databases
   and already upgraded ones stop here.
2. **Turn foreign keys off.** Run `PRAGMA foreign_keys=OFF` before the
   transaction; rusqlite's bundled SQLite starts with them on.
   Otherwise `DROP TABLE labels` would clear every session's label
   (`ON DELETE SET NULL`).
3. **Rebuild in one IMMEDIATE transaction**
   (`conn.transaction_with_behavior(Immediate)`). For each table:
   - `CREATE TABLE <t>_new (<columns>)`, with the same per-table
     `const` column list that `schema()` uses.
   - `INSERT INTO <t>_new SELECT * FROM <t>`. Ids are kept, and the
     column order is the same as the old table's.
   - `DROP TABLE <t>`, then `ALTER TABLE <t>_new RENAME TO <t>`.
   - `presets_mode_idx` comes back through `schema()`, which runs next.
   - Keep AUTOINCREMENT's counter: read `sqlite_sequence` before the
     drop and write it back after the rename, so a deleted row's id is
     not handed out again (review round 2).
   - Strip each row's own suffix, exactly as `plain_name` does (case
     matters, uuid of 8 or more):
     `UPDATE <t> SET name = substr(name, 1, length(name) - 20) WHERE length(uuid) >= 8 AND substr(name, -20) COLLATE BINARY = ' (conflict-' || substr(uuid, 1, 8) || ')'`.
     The suffix is always 20 characters: " (conflict-" (11), the first 8 of the uuid, and ")".
     `claim_name` only ever gives a row the suffix of its own uuid, on
     the name its events carry. Undoing it therefore restores the
     event's name, also on rows with no events, without a replay.
     `CACHE_SCHEMA_VERSION` stays 2.
   - Commit.
4. **Turn foreign keys back on.** This happens with the existing batch
   at line 379.

No `foreign_key_check`: ids are copied as they are, so no reference can
break, and an orphan an older bug left would otherwise block the open
for good.

Nothing is left half done. On an error the transaction rolls back and
the open fails with that error; the next open tries again. If a sync
holds the write lock, the step waits like any write at open.

Proofs, built on the 26.11.1 fixture (`release_v26_11_1_connection`)
with extra SQL. The sessions are written while foreign keys are on:
- `mod.rs::a_release_database_loses_its_conflict_names_and_keeps_its_sessions`:
  two "Walking" labels, stored as "Walking" and
  "Walking (conflict-<uuid8>)", a session on each, and the suffixed uuid
  dismissed. After open:
  - both rows are "Walking", with the same ids;
  - each session has the same label id;
  - inserting a third "Walking" row raw works;
  - no dialog question.
- `mod.rs::the_name_upgrade_runs_once`: `drop_unique_names` returns
  `true` on the fixture and `false` on the second call. Probe: a
  detection that always says yes makes it FAIL.

## Open Questions
None.
