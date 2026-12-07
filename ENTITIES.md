# Adding a new sync-able entity

This walkthrough lists every code surface a new entity touches in
`meditate-core` and the order that lets you ship it without a
half-wired state. The shape mirrors the seven entity types already
in the workspace: `Session`, `Label`, `BellSound`, `IntervalBell`,
`Preset`, `GuidedFile`, `VibrationPattern`. `BoxBreathPhase` and
`Setting` are update-only kinds (see the notes at the bottom).

Use the quick checklist at the end. Several surfaces have no
compile-time check; missing one breaks sync silently.

## 1. Pick a name + typed UUID

Add a newtype to `meditate-core/src/db/uuids.rs` via the
`entity_uuid!` macro:

```rust
entity_uuid!(FooUuid, "Cross-device identity for a `Foo` row. …");
```

Re-export from `meditate-core/src/db/mod.rs`:

```rust
pub use uuids::{..., FooUuid};
```

Why: `FooUuid` and `BarUuid` can't accidentally be swapped at any
struct field or fn signature. Wire format is bare string via
`#[serde(transparent)]`.

## 2. Schema row

Add the `CREATE TABLE` to the format-string in
`meditate-core/src/db/schema.rs::schema()`. Defaults that reference
seed UUIDs should interpolate via `{SEED_CONST}` rather than
hardcoding the literal string.

UNIQUE constraints on the row's `uuid` column are mandatory; the
sync convergence story depends on UPSERTs keyed on uuid.

**Do NOT bump `SCHEMA_VERSION`** for a new table. Adding tables is
forward-compatible (older builds skip them). After a bump, every
older build refuses a database the new build has opened, so a
downgrade stops working. Only bump for non-additive changes that
older builds really can't read.

Bump `CACHE_SCHEMA_VERSION` in `schema.rs` so
`rebuild_events_from_older_builds` rebuilds the targets of foo events
that older builds recorded but skipped. A new column on an existing table goes
into `ADDED_COLUMNS`, not `SCHEMA_VERSION`.

## 3. Module + row struct

Add `meditate-core/src/db/foos.rs` with:

- `pub struct Foo { id: i64, uuid: FooUuid, name: String, ... }`
- `pub fn insert_foo`, `update_foo(&Foo)`, `delete_foo(uuid: &str)`
  as methods on `Database`.
- Readers `list_foos_from_db`, `find_foo_by_uuid_from_db` (free
  functions, re-exported from `db/mod.rs`).
- `SyncedRow::from_payload`: the row a peer's event describes, a
  pure function of the payload, reached through `rebuild::<Foo>` from
  `replay_events` and the start-up rebuild (section 6). Clamp peers'
  numbers with `peer_u32`.
- A name is never UNIQUE in the table: two devices may sync two of
  one name. Refuse a taken name when it is typed here (`refuse_taken`
  through `SyncedRow`). See "Name collisions" in `EVENTS.md`.

Wire it up in `meditate-core/src/db/mod.rs`:

```rust
mod foos;
pub use foos::Foo;
```

CRUD methods on `Database`: a uuid-keyed row implements
`SyncedRow` (`db/synced_row.rs`: `TABLE`, `COLUMNS`, the three event
kinds, `DUPLICATE` for a UNIQUE name, `from_row`, `payload`, and
`unchanged`/`touch` where the plain compare or `updated_iso` need
them), then each method is one line over the shared ones:
- `self.insert_row(&foo, check_name)`: idempotent on uuid, name
  checked under the lock, the event built from `payload` and the row
  rebuilt the way a peer builds it.
- `self.edit_row(uuid, |f: &mut Foo| ...)`: writes nothing (no lock,
  no event) when the edit changes nothing, since a fresh event would
  undo a peer's edit; a new name another row holds is refused.
- `self.delete::<Foo>(uuid)`: an unknown uuid writes nothing and
  sends no tombstone.
- `find`, and `is_name_taken(db, Foo::TABLE, ..)` for the dialogs'
  live check.
A method that writes some other way goes through `write_if` (look
without the lock, write under it) and opens no `tx()` of its own
before it knows something changes. Writes nest (savepoints), so a
caller that needs several writes as one wraps them in its own `tx()`.
- Surface `DbError::DuplicateFoo(name)` if the row has a UNIQUE
  collision on a user-visible name column. Also map the new variant
  in `meditate-gtk/src/db/mod.rs` and `meditate-core/src/data_io.rs`
  (both are exhaustive matches).
- If the delete has an Undo toast, add `restore_foo(&Foo)` that
  re-inserts under the same uuid and `created_iso`, like
  `restore_preset`.

## 4. EventKind variants

Three new variants in `meditate-core/src/db/events.rs::EventKind`:

```rust
FooInsert,
FooUpdate,
FooDelete,
```

Wire their `as_db_str` / `from_db_str` strings (use `foo_insert`,
`foo_update`, `foo_delete`; snake_case matches the rest of the
log). Add an `EntityKind::Foo` variant and map the three to it in
`entity()`.

Add the three variants to the list in the
`event_kind_round_trips_through_db_strings` test. The compiler
forces `as_db_str` and `entity()`, but not `from_db_str`, which
falls through `_ => None`. A forgotten arm there means the kind is
silently recorded and never applied.

## 5. The payload

`SyncedRow::payload` is the event's JSON. Its schema is your choice,
but every mutable field must be in it, so `FooInsert` and `FooUpdate`
are self-sufficient (replay can materialise a row from a single event
without needing the insert event to have arrived first).

## 6. recompute_for dispatch arm

`apply_event_record_only` records the event and validates
`target_id` via `target_id_is_well_formed_for`. Then `recompute_for`
dispatches it. For a `SyncedRow`, write `from_payload` (the inverse of
`payload`: defaults for fields an older build didn't send, clamps for
damaged lengths, `known` for a column with a CHECK) and add the arm
`EntityKind::Foo => self.rebuild::<Foo>(target_id)` to `recompute_for`
(an exhaustive match, so the compiler asks for it). `rebuild` builds
the upsert from `COLUMNS`, reading each column from `columns()`
(`payload` by default; override it where a column's name differs from
its payload key).

Targets are rebuilt in any order. If Foo stores another entity's local
id, a row of the other entity that is made has to link Foo's rows, like
the `labels_link_sessions` trigger (`schema.rs`) does for sessions.

`target_id_is_well_formed_for` is the path-traversal validator.
It rejects `../etc` etc. before the recompute runs. Unless your
entity has a constrained target_id shape (like `BoxBreathPhase`'s
`in`/`holdin`/`out`/`holdout`), the default path-component
validator covers it.

## 7. wipe_local_event_log

`wipe_local_event_log` (the "wipe local to match remote" recovery)
clears the event log and every cache table except `settings`. Add
`DELETE FROM foos`. If Foo has bundled rows, use
`WHERE is_bundled = 0`, because the seed gate won't re-seed them.
If Foo's rows must always exist, re-seed them inline like the
box-breath phases. If Foo has audio files, also clear its
`known_remote_*` table.

This is the surface most often missed when adding an entity.
There's no compile-time check for it; the failure mode is "the
table looks fine until a user invokes recovery."

## 8. Seeds (if bundled rows exist)

If the entity ships bundled rows (like the bundled bell sounds or
vibration patterns), add:

- The UUID constants and `FOOS_SEEDED_KEY` to
  `meditate-core/src/seeds.rs`.
- A `seed_default_foos` method to `meditate-core/src/db/seeds.rs`,
  gated on `FOOS_SEEDED_KEY` (so a deleted seed row stays deleted
  across reopens; without the gate, the seed resurrects the row and
  the resurrect event's higher Lamport ts overrides the user's
  delete on every synced peer). The gate is a synced setting.
- Add it to the `seeds` steps in `startup::open_for_app`
  (`meditate-core/src/startup.rs`), which both apps run at start,
  and to `seed_all_non_audio()` if its payload is platform-agnostic
  (the core integration tests seed through it).

## 9. Preset / preset_config payload (if reachable from a preset)

If a `Foo` is referenced from a saved preset's `config_json`:

- Add the field with `#[serde(default)]` to the relevant struct in
  `meditate-core/src/preset_config.rs`, so older configs still
  parse.
- Read it in `snapshot(db, mode, timing)`.
- Write it back in `apply(db, cfg, mode)`, which writes references
  unchecked (Setup shows a missing one as Missing).

## 10. File sync (if Foo has audio files)

Add pull and push of the files in `meditate-core/src/sync/orchestrator.rs`
(one more kind in `Sync::audio_files`, which both `pull_files` and
`push_files` walk), a
`known_remote_*` table, and a case in
`remove_files_of_pulled_deletes`.

## 11. EVENTS.md

Add the kinds, payload fields and defaults to the catalogue in
`EVENTS.md`.

## BoxBreathPhase and Setting: the update-only kinds

`BoxBreathPhase` is a singleton-per-phase row (always exactly 4
rows, keyed on `phase IN ('in', 'holdin', 'out', 'holdout')`). It
has no insert / delete events, only `BoxBreathPhaseUpdate`. Skip
step 4's insert/delete variants if your entity has the same
shape. `target_id` is constrained to the four phase strings; a
constrained `target_id` needs its own arm in
`target_id_is_well_formed_for` (`meditate-core/src/db/error.rs`).
Seeding emits no events. `recompute_box_breath_phase` leaves the
seeded defaults alone until an update arrives.

Why a table rather than settings keys: each phase has five
properties (enabled, signal_mode, sound, pattern, volume), so
settings would need 20 keys. A table gets CHECK constraints on
`phase` and `signal_mode`, has the same shape as `interval_bells`,
and a new per-phase property is one column. The master switch
`boxbreath_cues_active` stays a setting.

`Setting` is the other update-only kind: `setting_changed`, the key
as `target_id`, no tombstone.

## Quick checklist

- [ ] uuid newtype + re-export
- [ ] CREATE TABLE, plus a `CACHE_SCHEMA_VERSION` bump
- [ ] Row struct, CRUD and `*_from_db` readers
- [ ] `EventKind` variants with `as_db_str`, `from_db_str` and
      `entity()`, a new `EntityKind`, and the round-trip test list
- [ ] `impl SyncedRow for Foo` (`payload` carries every field)
- [ ] `from_payload` and the `rebuild::<Foo>` arm in `recompute_for`
- [ ] `restore_foo` if the delete has an Undo
- [ ] **wipe_local_event_log DELETE FROM foos** ← easy to miss
- [ ] Seeds (if bundled)
- [ ] preset_config (if a preset can point at it)
- [ ] File sync (if Foo has audio files): pull, push and
      `remove_files_of_pulled_deletes`
- [ ] Catalogue entry in `EVENTS.md`

## Why this guide exists

The compiler forces `as_db_str`, `entity()` and `recompute_for`.
Nothing forces `from_db_str`, the round-trip test, the wipe,
the cache-version bump or the `EVENTS.md` entry. This checklist catches those.
