# Design: core-sync-statements (part 2a)

## Context
Two schema objects change and an old data shape (two device rows) is folded; no table, column, event kind or payload changes.

## Goals / Non-Goals
- Goal: one index seek for "the newest event of a target"; a device table that holds exactly one row.
- Non-goal: rebuilding the `device` table for a CHECK (Janek chose the trigger).

## Decisions
- `CREATE INDEX IF NOT EXISTS events_target_ts_idx ON events(target_id, lamport_ts, device_id)` and `DROP INDEX IF EXISTS events_target_idx`; the new index serves every `target_id` lookup the old one did. Rejected: keeping both, a second index on every event append for nothing.
- `CREATE TRIGGER IF NOT EXISTS device_single_row BEFORE INSERT ON device WHEN EXISTS (SELECT 1 FROM device) BEGIN SELECT RAISE(ABORT, 'one device row'); END`. Rejected: a CHECK, which SQLite only adds by rebuilding the table.
- Seed at open (`seed_device(conn)`, before the `Database` exists): read `SELECT device_id FROM device LIMIT 1`; none: `INSERT ... SELECT ?1 WHERE NOT EXISTS (SELECT 1 FROM device)` and read again (two opens of a fresh file race to one row, the trigger never trips). An open of an existing database only reads, so it takes no write lock.
- Fold: when `COUNT(*) > 1`, in one transaction: `UPDATE device SET lamport_clock = (SELECT MAX(lamport_clock) FROM device) WHERE device_id = ?id` and `DELETE FROM device WHERE device_id != ?id`, `?id` from the same `LIMIT 1` query the older builds ran. A fold that fails (lock held past the wait) is logged and waits for the next open, as `adopt_old_list` does; two rows harm nothing more than on the base.
- Clock: `UPDATE device SET lamport_clock = MAX((SELECT MAX(lamport_clock) FROM device), ?1) + 1 RETURNING lamport_clock`, and the read takes `MAX`: while two rows an older build left are not yet folded, every row steps to the same value, so no stamp comes from the smaller clock. A local bump passes 0 (the clock is never negative).

## Risks / Trade-offs
- The last release opening an upgraded database: it creates its own `events_target_idx` again (one extra index there until this build opens it again) and ignores the trigger; it never inserts a second device row, since the row exists.
- #219 with a peer on 26.11.x: that release reads a cleared name as missing and keeps showing the old one, and its next edit of the session sends that name back. No editor clears a name today, so this waits for a clearing editor.
- #219 and released data: 26.11.0 and 26.11.1 wrote `null` for "not known here" (a row that lost its name on a round trip through 26.10.1). Such an edit now clears the name on every device on this release at its next rebuild. Only devices that went back to 26.10.1 can hold such rows; Janek accepted it (proposal.md, Decisions).

## Migration Plan
None needed: both objects are `IF NOT EXISTS` and run on every open; the fold runs only on a table with two rows. Proof: `mod.rs::a_database_from_the_last_release_gets_the_new_index_and_the_trigger` (26.11.1 fixture), `device.rs::two_device_rows_from_an_older_build_become_one`, and the existing `the_release_can_still_open_an_upgraded_database`.

## Open Questions
None.
