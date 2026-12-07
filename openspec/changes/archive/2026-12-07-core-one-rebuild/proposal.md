# One rebuild for the synced rows (P15 part 2c)

## Why
When a sync brings events, each kind of item rebuilds its row with its own hand-written code: six near-copies that each read the payload field by field and list every column in their own SQL. A new column touches all of them, and every label rename scans all session events to re-link sessions that never moved (REFACTORING #227, #238, #223). Since part 2b every row is exactly the rebuild of its events, so one shared rebuild is now safe.

## What Changes
- One rebuild for labels, presets, guided files, vibration patterns, bell sounds and interval bells: each kind only says how it reads its payload (`from_payload`, the parsing it already does, moved); the upsert is built once from its column list (#238).
- Labels join the shared write path (insert, rename, delete) of the other five; their own insert/rename/recompute code goes.
- A label re-links sessions only when its row is made (also back after a delete), not on every rename (#227): an `AFTER INSERT` trigger on `labels` does it (from /simplify, Janek chose it 2026-12-07), so labels rebuild like the other five; replay then needs one pass instead of two (#223).
- `winning_mutate` gets its kinds from the one rebuild that passes them; Box Breath phases and settings use the same newest-event lookup instead of their own queries; every rebuild statement is cached (#223, #238).
- A peer's vibration pattern point outside 0 to 1 is stored at the nearest of the two (a payload rebuilt from such a row would otherwise turn the point into `null` and empty the pattern).
- Left out: sessions on the shared rebuild (their rebuild looks up the label's id and an older event's file name, so it is not "payload in, row out"); serde derive (Janek: by hand); a "write nothing when the row is unchanged" clause (nothing needs it since `claim_name` went in 2b).

## Decisions
- Labels join the shared rebuild (Janek, 2026-12-07: the round-5 cause, suffixes, is gone since 2b).
- `from_payload` written by hand, not serde (Janek, 2026-12-07).
- A value this version doesn't know (a bell category "chime") still stops the sync with "local database" and stores nothing, as the CHECK constraint did; now refused before the write (my call: same user-visible result, pinned by a test).
- Out-of-range pattern points clamped to 0..1 on the way in (my call: playback already clamps them, so the user hears and feels the same; the stored row becomes valid).
- A label that comes back on this device (a backup restore of a label deleted here) gets its old sessions back, as it already does when a peer's sync brings it back (my call: the shared rebuild can't tell who created the row; shown to Janek).
- Box Breath and settings have no delete kind: the newest-event lookup takes the delete kind as optional (my call).

## Capabilities
### Modified Capabilities
- `sync`: a session finds its label whichever arrives first, also after the label came back; a peer's unknown value stops the sync; a peer's pattern points are clamped.

## Impact
- Core: `db/synced_row.rs`, `db/events.rs`, `db/labels.rs`, `db/presets.rs`, `db/guided_files.rs`, `db/vibration_patterns.rs`, `db/bell_sounds.rs`, `db/interval_bells.rs`, `db/box_breath_phases.rs`, `db/settings.rs`.
- GTK: none. Android: none (the label API keeps its signatures).
- Translations: none.
- Data: one trigger added to the cache schema (`labels_link_sessions`, created at every open), no table or data change, no version bump (design.md). No payload change; payloads stay byte-for-byte what each kind sends today.
- Android build environment: untouched.
- Docs: EVENTS.md (Version skew: refused before the write), ARCHITECTURE.md / ENTITIES.md where they describe per-kind recomputes, REFACTORING.md (#223, #227, #238 leave; P15 row), meditate-core/README.md if it names the recomputes.
