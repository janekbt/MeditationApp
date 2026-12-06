# Core: one write path for synced rows (P15 part 1)

## Why
Each synced table writes its own copy of "look up, edit, compare, check the name, record, store", so a new column touches five places and the rules drift (vibration patterns compare outside the lock, presets inside). Unchanged saves still take the write lock first: while a sync writes, a Setup refresh that writes stored values back waits up to a second and can say "Save failed" for a write that changes nothing (OPEN-ISSUES #499). REFACTORING #495, #501, #229, #232 (without the device note, which goes with #221 in part 2), #239.

## What Changes
- A save that changes nothing reads only and never waits for the write lock: settings, presets, interval bells, Box Breath phases, vibration patterns, guided files, bell sounds, labels and Log entries (#499, #501).
- Opening the database no longer writes when nothing needs it (the version stamp only when it differs), so an app start during a sync write doesn't wait (#499's "also check").
- No other visible change: one row type per synced table with one find, insert, edit, delete and name check (#495, #239 name checks); the move and read cleanups of #229; the smaller items of #232 and #239.
- Left out: the device row and `observe_remote_lamport` (#232's device note) go to part 2 with #221, as #232 says.

## Decisions
- P15 in four parts; this is part 1 (Janek, "go" 2026-12-06).
- The uuid types' `.0` field becomes private (callers use `as_str()` or `into_string()`); their comparison with plain strings stays, with its doc saying what it is for, since dropping it rewrites hundreds of test asserts for no gain (my call).
- The three-plus-two `is_*_name_taken_from_db` functions the apps call for live name checks stay as public names over the one generic check, so neither app changes there (my call).
- The read-first helper re-checks under the lock: the first read decides only whether to lock; the change is computed again inside, so a sync that wrote in between is never undone (my call; the rule the seeds and the Box Breath edit already follow).

## Capabilities
### Modified Capabilities
- `sync`: a save that changes nothing doesn't wait for a sync's write.

## Impact
- Core: `db/mod.rs` (write helper, open), new `db/synced_row.rs`, `db/guided_files.rs`, `presets.rs`, `interval_bells.rs`, `vibration_patterns.rs`, `bell_sounds.rs`, `labels.rs`, `sessions.rs`, `settings.rs`, `box_breath_phases.rs`, `seeds.rs`, `session_in_progress.rs`, `starred_order.rs`, `local_guided_files.rs`, `schema.rs`, `uuids.rs`
- GTK: where it reads a uuid's `.0` (about 33 places: `presets.rs`, `guided.rs`, `sounds.rs`, `vibrations.rs`, `bells.rs`, `timer/imp.rs`, `vibration_editor.rs`), mechanical `as_str()`/`to_string()`
- Android: `ui.rs` where it reads a uuid's `.0` (five places) and the source-test needle in `app.rs` that names one of them
- Translations: none
- Data: none. No schema change: the post-release columns leave `CREATE TABLE` and `add_missing_columns` adds them on fresh databases too (same columns, checked by the existing upgrade test)
- Android build environment: untouched
- Docs: ARCHITECTURE.md (persistence: the row type and the write rule), ENTITIES.md (adding a synced kind), REFACTORING.md, OPEN-ISSUES.md
