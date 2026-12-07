# Design: core-one-rebuild

## Context
Labels join the shared rebuild. The one thing a label does beyond its row is linking the sessions that name it when the label row is made (a session can arrive before its label, and a label can come back after a delete). /simplify proposed moving that link into the schema; Janek chose it (2026-12-07).

## Goals / Non-Goals
- Goal: labels rebuild exactly like the other five kinds (`rebuild::<Label>`), with no label-only wrapper and no "did the row exist" lookups.
- Non-goal: a cheaper link query. It is the same UPDATE as before, now run once per label row made instead of on every label event.

## Decisions
- `labels_link_sessions`: `AFTER INSERT ON labels`, `CREATE TRIGGER IF NOT EXISTS` in the cache schema batch. SQLite fires it on a plain insert and on the insert side of an upsert, never on `ON CONFLICT DO UPDATE`, so a rename doesn't fire it and a row made again after a delete does. Every way a label row is made (a peer's event, a local create, a restore, an import) goes through it.
- Rejected: keeping `recompute_label` with a before/after existence check (two extra lookups per label event, and the rule hidden next to the shared rebuild).
- Rejected (/simplify altitude 2): renaming `interval_bells.volume_pct` to `volume` to drop `IntervalBell::columns`. A table change for one key, and a 26.11.x build opening the database afterwards could no longer read its bells.

## Risks / Trade-offs
- The rule lives in `schema.rs`, not `labels.rs`; EVENTS.md and ENTITIES.md point at it.
- An older build (26.11.x) opening the database after this one finds the trigger and runs it on its own label inserts. It re-linked those sessions itself already, so the second run sets the same ids.
- `drop_unique_names` (part 2b) rebuilds the `labels` table, which drops triggers on it. It runs before the schema batch, so the trigger is created after it on that same open.

## Migration Plan
No data migration and no `CACHE_SCHEMA_VERSION` bump: the trigger is created by `IF NOT EXISTS` at every open, and existing rows are already linked (the old code re-linked on every label event). Proof: `mod.rs::a_release_database_links_a_session_to_its_late_label` opens a 26.11.1 database and links a label that arrives a pull after its session; with the trigger disabled it fails (probed).

## Open Questions
None.
