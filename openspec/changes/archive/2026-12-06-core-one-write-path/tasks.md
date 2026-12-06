# Tasks: core-one-write-path

Base: cd671105cba2c763de68551dccb8d0f9ef6b3261; suites on it: meditate-core 1711, meditate-android 370, meditate (GTK) 243, green (2026-12-06).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded; no Android UI touched, only `.0` reads in ui.rs)
- [x] 1 Understand (said back with the four-part split; Janek "go" 2026-12-06)
- [x] 2 Propose (approved: Janek "go" 2026-12-06; pre-build agent: eight questions, answered as my calls below)
- [x] 3 Build (core 1713, android 370, gtk 243; clippy GTK+core, the CI line and the Android target clean; check-specs green)
- [x] 4 Review (round 1: two reviewers and /code-review; round 2: fix reviewer and /code-review; round 3: fix reviewer and /code-review; round 4: fix reviewer and /code-review; round 5: fix reviewer and /code-review, minor only; /simplify done; its rebuild item goes to part 2 with #238, Janek's call)
- [x] 5 Specs, docs, list (check-specs green; ARCHITECTURE, ENTITIES; REFACTORING #495 #501 #229 #239 out, #232 down to the device row, P15 row; OPEN-ISSUES #499 narrowed to preset apply)
- [x] 6 Verify and hand over (core 1718, android 370, gtk 243; clippy GTK+core, the CI line and the Android target clean; check-specs green; non-test lines -50 against the base)
- [x] 7 Ship (deltas merged, archived 2026-12-06)

## Review Focus
- A sync writes between the first read and the lock: the change is computed again under the lock from the row as stored then, so the sync's value is never overwritten with the caller's stale read -> 1.1 (reviewers read `write_if`; existing peer-edit tests in sync/spec.md stay green).
- A save nested inside a larger write (a preset move, a bell copy): already under the lock, one read is enough; no second transaction -> 1.1.
- A row deleted by a sync between the read and the lock: the edit writes nothing, as an unknown uuid -> 1.1.
- A duplicate name: still `Duplicate*`, still nothing sent; checked under the lock -> 1.2 (existing duplicate tests).
- An old database from 26.11.1 (columns missing): `add_missing_columns` adds them; a fresh database gets the same columns -> 1.4 (`an_upgraded_database_has_the_same_columns_as_a_fresh_one`, `the_release_can_still_open_an_upgraded_database`).
- A database stamped by a future build: still refused -> existing `init_refuses_db_written_by_a_future_build`.
- Presets whose config comes back in another key order: still "unchanged" -> existing `an_unchanged_override_keeps_a_peers_rename`.
- Vibration patterns a hair off after resampling: still "unchanged" -> existing `saving_an_unchanged_pattern_reports_no_change`.
- Strings: none.

## 1. Write path
- [x] 1.1 `Database::write_if(change, write)` (mod.rs): `change` reads and returns what to write or None; called once without the lock (None: return, no lock), then again under `tx()`; outside a write only. Used by `set_setting`, `update_label`, `update_session`, `edit_box_breath_phase`, the seeds and crash recovery (their hand-written double checks go), and 1.2's edit. Proof: `mod.rs::an_unchanged_save_does_not_wait_for_a_sync` (a file database, a second connection holding `BEGIN IMMEDIATE`, busy timeout 0; each of the nine unchanged saves and the two deletes of gone items returns Ok and the event count stays). Expected: FAIL (busy) on the base for settings, presets, bells, guided files, labels, sessions; then PASS.
- [x] 1.2 `db/synced_row.rs`: a `SyncedRow` trait (`TABLE`, `COLUMNS`, `INSERT`/`UPDATE`/`DELETE` kinds, `from_row`, `uuid`, `payload`, `name` and its `DUPLICATE` error, `unchanged` for presets' config order and patterns' tolerance, `touch` for `updated_iso`) for guided files, presets, interval bells, vibration patterns and bell sounds; one generic `find`, `insert` (name check, `insert_new_in`), `edit` (through `write_if`, returns whether it wrote), `delete`, `is_name_taken`. Each table keeps its public functions as one-line calls; its own copies go. Proof: the whole core suite (every table's existing insert, edit, duplicate, peer-edit and replay tests) green; non-test lines down.
- [x] 1.3 `init` stamps `user_version` only when it differs. Proof: `mod.rs::opening_during_a_sync_write_does_not_wait` (file database opened once, a second connection holds `BEGIN IMMEDIATE`, `Database::open` with the app's timeout returns Ok within 200 ms). Expected: FAIL on the base (busy after 1 s), then PASS. If another start-up step still writes, it gets the same read-first check.
- [x] 1.4 #232 schema: post-release columns only in `ADDED_COLUMNS`, out of `CREATE TABLE`. Proof: existing upgrade and column tests green.

## 2. Moves and reads (#229)
- [x] 2.1 One private `move_preset_in(uuid, place)` for `move_preset` and `move_starred_preset`, one row read and one list read per move (four before for a starred move); `move_guided_file` reads the starred list only in its no-room branch; `update_preset_name` reads once (already so). The existence read before a delete stays, on purpose: it is #501's read-first rule, so a delete of a gone item never waits for a sync (`delete_synced_row` through `write_if`). Proof: existing move, starred-move and delete tests green.

## 3. Smaller ones (#232, #239), no visible change
- [x] 3.1 #232: the extra `{ }` blocks in the six recompute functions; `read_kv`/`write_kv` with static SQL per table (`kv_sql`) and `prepare_cached`; `existing_rowid_by_uuid` keeps its `format!` (any synced table) and goes through the statement cache; the uuid `.0` field private (Android `ui.rs` five reads, core tests via `as_str()`); stale docs (`mod.rs` Event doc on Database, `schema.rs` "kept literal", `sound`, "three fields", `presets.rs` blank run). Proof: suites green.
- [x] 3.2 #239: the `(time, jitter, step)` match once in `interval_bells.rs`; `finalize_session_in_progress` writes its one snapshot DELETE once (`clear_session_in_progress` filters by start, so it doesn't fit), the "first minute" comment fixed, `insert_session_clearing_snapshot` `#[cfg(test)]` or gone, the 60 s snapshot upsert `prepare_cached`; `walk_folder` checks `is_guided_audio` before stat; stale docs in `vibration_patterns.rs`, `guided_files.rs`, `bell_sounds.rs`; blank runs. Proof: suites green.

## Answered before building (my calls)
- `write_if` inside an open write (`move_preset`'s edits, `copy_interval_bell`, the seeds' `set_setting`): one pass, written through the nested savepoint; the unlocked pass only at depth 0.
- A locked pass that finds nothing to change commits (writes nothing normally, keeps a Box Breath seed made under the lock). An unseeded Box Breath phase counts as a change; the write seeds, reads again and applies the edit.
- The uuid `.0` goes private in GTK too (about 33 reads, mechanical) and Android (five plus the `app.rs` source-test needle); an `into_string()` is added.
- `SyncedRow` covers the five uuid-keyed tables with a name or none (guided files, presets, interval bells, vibration patterns, bell sounds). Labels, sessions, Box Breath and settings only move onto `write_if`; the label name check keeps its query.
- Insert name checks keep today's rules: opt-in, for a new uuid only, inside `insert_new_in`; `insert_bell_sound_with_uuid` (seeds, fake server, fixtures) stays unchecked; bell sounds' user import checks.
- The unlocked pass only decides "differs or not"; the duplicate-name check runs under the lock.
- Presets keep swapping an equivalent config for the stored text before the compare, so events stay byte for byte the same.
- `edit` returns the locked pass's answer (a sync that wrote the same values: false).
- #229: `update_preset_name` already reads once; the double read left is `move_starred_preset` reading row and list before `move_preset` reads both again, which `move_preset_in` ends.

## Review round 1
- Fixed: the scenario "A real change still waits its turn" named a label test; now `a_changed_setting_waits_for_a_sync` (passed at once: the wait existed, as planned).
- Fixed: no test proved the second look under the lock; `a_change_gone_by_the_lock_writes_nothing` (passed at once; probed by keeping the first look: it fails, restored).
- Fixed (/code-review): after a failed undo the first look read a change that never landed and said "unchanged"; `write_if` looks without the lock only in autocommit. Test `a_save_after_a_failed_undo_is_not_taken_as_unchanged` failed first.
- Fixed (/code-review): a delete of a gone label took the lock; `delete_synced_row` reads first through `write_if`, for every synced table; `delete_label` back to its read and that delete. The nine-save test also deletes a gone label and a gone preset (failed first for the label).
- Fixed (/code-review): seed logs only after the write committed.
- Fixed: the generic delete promised in 1.2 (`SyncedRow::DELETE`, `Database::delete::<R>`), five wrappers use it.
- Fixed: `read_kv`/`write_kv` static SQL; task texts 1.2, 2.1, 3.1, 3.2 now say what the code does.
- Fixed: the test indentation my block edit had broken in `interval_bells.rs` (and `bell_sounds.rs`) restored from the base.
- Rejected (/code-review): "the schema's `DEFAULT 50` no longer follows `bell_volume::DEFAULT`": `every_phase_starts_at_the_middle_volume` fails as soon as they differ.

## Review round 2
- Fixed: the Box Breath seed inside an open write (an edit of an unseeded phase) logged before that write committed; it logs only on its own now.
- Fixed: task 1.1's count.
- Fixed (/code-review): a starred preset dropped on its own place (and `move_preset`, `move_guided_file` onto their place) took the lock first; the moves look without the lock through `write_if`. The unchanged-save test also moves a preset, a starred preset and a guided file onto their places (failed first: busy).
- Fixed (/code-review): the open test's bound 200 ms -> 800 ms (a loaded runner may take longer to open; a lock wait takes 1 s).
- Fixed (/code-review): a stale Notes line about `delete_label`.
- Rejected (/code-review): "`write_if` inside `snapshot()` would end the snapshot": no write runs inside a snapshot (only reads do, insights), so no case today; `tx()` inside a snapshot did the same on the base.

## Review round 3
- Fixed (/code-review): the look without the lock read the preset and then its list in two commits; a sync deleting it in between made `move_preset_in`'s `expect` panic. `write_if` now takes its first look in one `snapshot`, for every caller (also `update_session`'s two reads). Test `the_first_look_reads_one_commit` failed first.
- Fixed (/code-review): two docs still named `insert_session_clearing_snapshot` (now test-only) as the save path; the save doc sits on `insert_session_counting_local_play`.
- Rejected (/code-review): "the Box Breath seed inside an edit no longer logs": a log line before the outer write commits could claim rows that are undone (round 2); the nested seed only happens for an edit of a phase never seeded, which the start-up seed makes rare.

## Review round 4
- Fixed: a third stale doc naming `insert_session_clearing_snapshot` (`clear_session_in_progress`); the first-look test's comment says callers read inside `change`.
- Fixed (/code-review, #499's class, older than this change): a Starred Files row dropped on its place (`move_starred_guided`) and a Starting or End bell saved with its stored values (`bells::edit_slot_bell`) took the lock first. The move goes through `write_if`; the bell writes through a new `Database::set_settings(pairs)` (one write, read first). Written before their test lines (my slip); the two lines in the unchanged-save test were then probed against the lock-first form: both fail, restored.
- Fixed (/code-review): `read_kv`/`write_kv` take a `KvTable` enum instead of a table name, so a new key-value table can't compile into a runtime panic.
- Left in OPEN-ISSUES #499: `preset_config::apply` (a tap on a preset whose values are all stored) still opens its write first: its many reads and writes have no cheap "would anything change" look; narrowed there with that reason.

## Review round 5 (minor only, fixed; no further round)
- Fixed: a test for several settings where only the last changes (`several_settings_land_when_only_the_last_one_changes`; probed by comparing only the first pair: fails, restored).
- Fixed (/code-review): `KvTable` has `read_sql`/`upsert_sql` instead of an array by position; `write_if`'s two comments sit with their conditions; the statement cache 64 -> 128 with its comment recounted; `seed_once` logs only on its own, as the Box Breath seed.
- Kept (/code-review): `set_settings` reads its keys under the lock and each nested `set_setting` reads its own again: ten extra reads of one-row lookups per changed bell save; folding them would copy `set_setting`'s write into `set_settings`.

## /simplify
- Done: one settings writer (`set_setting` is `set_settings` of one pair; only the keys that differ are written, one read per key per look); `KvTable` back to the table name with `format!` (cached; no runtime panic either way, 22 lines less); `rename_unrebuilt_kansho` through `write_if`; the three `insert_*_at` forwarders and `edit_preset` inlined; the test-only `insert_session_clearing_snapshot` gone (tests call `insert_session_counting_local_play(.., None)`); `edit_box_breath_phase` seeds first (read-first), so its look has no unseeded branch; `outermost()` for the four depth checks; one `order_key::move_and_key` for the preset and guided-file moves.
- Skipped: a snapshot only for multi-read looks (two in-process statements per save; a per-caller flag would let a later multi-read look forget it, the round-3 crash); a `const FIND` per row type (one small allocation per call); merging `is_name_taken` with `claim_name` (that one returns the holder); `as_str().to_owned()` for `to_string()` in GTK (nanoseconds); the moves' double list read (a real drop is one read more, a same-place drop no lock).
- Moved to P15 part 2 (Janek, 2026-12-06), written into REFACTORING #238: the rebuild of a row from a peer's event (`recompute_*`: field-by-field parse and an upsert listing every column) is still hand-written per table, so a new column still touches it; the general fix is a `from_payload` plus one generic upsert on `SyncedRow`.

## Notes
- Built: 1.1 failed first on the base for the right reason (the setting save: `DatabaseBusy`), 1.3 too (busy after 1 s), then both passed.
- Built: 1.3 found a second write at every open: `rename_unrebuilt_kansho` ran an UPDATE (it takes the lock even matching nothing); it reads first now.
- Built: `write_if` also carries `finalize_session_in_progress` (one DELETE, the "first minute" comment fixed), `seed_once` and `seed_box_breath_phases`.
- Built: `insert_session_clearing_snapshot` is `#[cfg(test)]` (twelve test calls, no app caller).
- Built: the bell-sound import checks its name inside `insert_new_in` now, so a repeated import of the same uuid returns the row without a name check (uuids are minted per import).
- Built: `walk_folder` skips non-audio files before `stat`; the audio filter in `apply_local_scan` stays for the phone's scans.
- Built: uuid `.0` is private; `into_string()` added; GTK, Android `ui.rs` (checked with the Android target clippy), core tests switched.

## Commit message (proposed)
```
core: one write path for synced rows, unchanged saves skip the lock

A save that changes nothing waited for a sync's write lock and could
say "Save failed" (#499). Database::write_if looks first in one read
snapshot and opens the write only for a real change, looking again
under the lock; settings, every synced row's edit and delete, the
moves, the seeds, crash recovery and the slot bells use it, and an
open no longer stamps the version or renames Kansho when nothing
changed. The five uuid-keyed tables share one find, insert, edit and
delete through SyncedRow (#495, #501).

Also #229 (one preset move), #239 and most of #232: post-release
columns only in ADDED_COLUMNS, uuid fields private, statements cached,
stale docs. A preset apply still locks first (#499 narrowed).
```
