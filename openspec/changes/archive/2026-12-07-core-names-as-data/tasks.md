# Tasks: core-names-as-data (P15 part 2b)

Base: 8a0ced51479b6ac9b30ba6a4f13d32ae9c3cdb45. Suites on it: core 1724, android 370, GTK 243 green. These are the final runs of part 2a on this same tree; not rerun.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded: `main.slint` dialog text)
- [x] 1 Understand (said back; Janek chose the direction "go" and the dialog text 2026-12-06)
- [x] 2 Propose (approved: Janek "go" 2026-12-06; pre-build agent: six questions, answered as my calls in design.md and Notes)
- [x] 3 Build (core 1724, android lib 370, GTK labels/i18n green; Android APK and emulator check: 3.4)
- [x] 4 Review (two reviewers, data/sync and completeness, plus `/code-review`), then `/simplify` after the last review. Two rounds (round 2 minor-only from /code-review), then `/simplify`, see below.
- [x] 5 Specs, docs, list (check-specs green for the change; the living specs' stale test names go with the archive merge. EVENTS.md, ENTITIES.md, ARCHITECTURE.md, REFACTORING.md, OPEN-ISSUES.md)
- [x] 6 Verify and hand over (core 1733 + 18 integration, android 371, GTK 243; clippy core/GTK all-targets clean, CI clippy -D warnings clean, Android-target clippy clean; non-test lines -73 against the base)
- [x] 7 Ship (deltas merged, archived 2026-12-07, Janek "Go")

## Review Focus
- **A database from 26.11.1** with a suffixed pair, sessions on both, and a dismissed pair: upgrade keeps ids, sessions and the dismissal → 2.1, and labels "Keep Both is not asked again".
- **Opening twice / the upgrade already done:** no second rebuild → 2.2.
- **The upgrade while a sync holds the write lock:** it waits like every write at open (busy timeout) and rolls back whole on failure. No new test; the reason is the single transaction (design.md).
- **Going back to 26.11.x after the upgrade:** it opens and stores same names without suffixing. No test (that release's code); reasoned in design.md, Risks.
- **A suffixed row with no events** (a bundled pattern after an old Wipe Local, a very old row): the SQL strip in the upgrade handles it without events → 2.1 checks rows by name, not by replay.
- **A pair suffixed the old way, on the smaller uuid, and dismissed:** asked once more. Accepted in design.md, Risks.
- **A backup with two same-named labels** → 4.3. A backup without uuids (Insight Timer) still merges by name → existing data_io tests.
- **A 26.11.x peer sending a suffixed or stripped name:** stored as it says. No new test: both are plain names now.
- **A replayed event:** stays idempotent → existing `replay_events_idempotent_under_repeat_application`.
- **One of two "Walking" deleted:** the other stays, and no dialog → 3.2 asserts the empty list after a delete.
- **Case only:** "walking" vs "Walking" from a peer → labels "Every device calls the same label the duplicate". A local case-only rename of its own name → 4.1.
- **Non-ASCII case** ("Äpfel"/"äpfel"): grouped as one conflict, while the name check treats them as two names. Accepted in design.md 4.
- **Importing a backup label named like an old conflict copy** ("Walk (conflict-ab12cd34)"): an ordinary name now, so no scenario.
- **Wipe Local:** with an edited bundled pattern → 5.1, 5.2; then a peer's same name → 5.3; Box Breath rows → existing `wipe_local_event_log_keeps_box_breath_phases_seeded_at_defaults`; the clock with nothing kept → existing `wipe_local_event_log_resets_lamport_clock_to_zero`.
- **An empty list** (no labels): the conflict listing is empty → existing fresh-database tests.
- **Another language:** the new string in all nine, in both apps → 3.3, 3.4 and `msgfmt --check`.
- **An unknown event kind on a kept bundled row:** kept by the wipe and skipped by recompute as before. No new test: dispatch is unchanged.

## 1. Same names stay (sync delta, labels "both stay")
- [x] 1.1 Write `events.rs::same_names_from_two_devices_all_stay`: two databases each create label "Walking" (with a session), preset "Calm", guided file "Body Scan" and pattern "Wave" with different values, then `exchange`. On both: two rows of each name, the values intact, and each session on its own label id. Expected: FAIL (suffix), then PASS.
  - To make it pass, rebuild the schema in `schema.rs` without UNIQUE on the four names, through the per-table column consts.
  - Recompute in labels/presets/guided_files/vibration_patterns upserts directly.
  - Delete `claim_name`, `reclaim_suffixed_names` and its two calls, the suffix helpers in `error.rs`, and the strip in `emit_event`.
  - Delete the tests that pinned suffixing: `label_name_collision_*`, `every_device_suffixes_*` (4), `a_pair_suffixed_the_old_way_heals_on_the_next_pull`, `a_name_freed_in_the_same_pull_goes_to_the_new_row`, `a_permanent_name_conflict_is_not_settled_again`, `a_suffixed_preset_starred_here_still_heals`, `user_typed_conflict_lookalike_is_not_a_conflict`, and the `events.rs` test using `conflict_suffixed_name`. Note each one in Notes.
- [x] 1.2 Write `events.rs::a_peers_rename_to_a_used_name_is_stored_as_it_is`. Expected: FAIL before 1.1's code, PASS after. If it passes at once because 1.1 already landed, that is noted, and the probe is restoring `claim_name`.

## 2. Upgrade (design.md, Migration Plan)
- [x] 2.1 Write `mod.rs::a_release_database_loses_its_conflict_names_and_keeps_its_sessions`, built on `release_v26_11_1_connection` with label insert events "Walking" ×2, the stored rows "Walking" and "Walking (conflict-<uuid8>)", a session on each, and `label_conflict_dismissed` = the suffixed uuid. After `Database::init`:
  - both rows are "Walking", with the same ids;
  - the session label ids are unchanged;
  - a raw third "Walking" insert works;
  - `list_label_conflicts` is empty (dismissed).

  The sessions are written while foreign keys are on, so the test fails if the step runs after them. Expected: FAIL, then PASS with `drop_unique_names` before `mod.rs:379` (design.md).
- [x] 2.2 Write `mod.rs::the_name_upgrade_runs_once`: `drop_unique_names` returns `true` on the fixture and `false` on a second call, and no `*_new` table is left. Expected: FAIL (stub returns `false`), then PASS. Probe: make the detection always say yes; the test must then FAIL.

## 3. Duplicate label dialog (labels delta)
- [x] 3.1 Write `labels.rs::the_duplicate_of_a_same_named_pair_is_the_same_on_every_device` (two devices, "Walking"/"walking", both list the larger uuid as the duplicate of the smaller one). Rewrite `conflict_listing_pairs_suffixed_with_base` and `merge_retags_sessions_and_deletes_suffixed_label` (with `make_conflict`) onto same names. Expected: FAIL, then PASS with the grouping in `list_label_conflicts` and the `LabelConflict` fields renamed (`duplicate_id`, `duplicate_uuid`, `duplicate_session_count`; `suffixed_name` removed).
- [x] 3.2 Write `labels.rs::three_same_named_labels_give_two_questions`: two conflicts, both with the smallest uuid as the base. After the duplicate is merged, one is left; after the other "Walking" is deleted, none. Expected: FAIL, then PASS.
- [x] 3.3 GTK `meditate-gtk/src/labels.rs`: change the body to `gettext("Two labels are named '{label}'. One was created independently on another device.")` and the fields as renamed. `a_sync_asks_about_a_duplicate_label_like_the_phone` is a source-text check: point it at the new msgid, so it FAILS on the old text, then PASSES. `a_failed_keep_both_says_so` follows the field rename (`duplicate_uuid`). Run `build-aux/update-translations.sh` and translate the nine `po/*.po` (drop the old msgid); `cargo test -p meditate i18n::`; `msgfmt --check`.
- [x] 3.4 Android: in `main.slint`, `conflict-body(name)` → `@tr("Two labels are named '{}'. One was created independently on another device.", name)`. Remove the `conflict-suffixed-name` property. In `ui.rs`, `check_label_conflicts` sets the one name and uses the renamed fields. Adapt the `app.rs` source tests to the new names. Translate the nine `lang/*/LC_MESSAGES/meditate-android.po` (replace the old msgid); `msgfmt --check`. Proof: `cargo test -p meditate-android --lib` green; the Android debug APK builds; the dialog checked on the emulator at 360 px, German and English, with no cut-off text.

## 4. Names (names delta, import)
- [x] 4.1 Write `labels.rs::a_label_cannot_take_a_used_name`: create "walking" while "Walking" exists → `DuplicateLabel`, no event; rename another label to "WALKING" → `DuplicateLabel`, no event; rename "Walking" itself to "walking" → Ok. Expected: PASS on the base (the UNIQUE constraint did it). After 1.1 it FAILS, until `insert_label_with_uuid`/`update_label` check `is_label_name_taken_from_db` before writing (insert passes `except_id` 0, as GTK does; update passes its id). Order: write it before 1.1, then let 1.1 turn it red, then fix it.
- [x] 4.2 Write `labels.rs::an_import_picks_the_same_of_two_same_named_labels`: two "Walking" (uuids "b…", "a…" inserted in that order), and `label_for_import` with an unknown uuid and the name "walking" gives the "a…" id. Expected: FAIL (it returns the first rowid), then PASS with `ORDER BY uuid LIMIT 1`.

- [x] 4.3 Write `data_io.rs::a_backup_with_two_same_named_labels_restores_both`: export a database with two "Walking" labels, each with a session, and import the file into a fresh database. Expected: two "Walking" labels, each session on the label with its own uuid. Expected: FAIL (`Labels::index` merges by name), then PASS with keying by uuid when the file has one, and by lowercased name otherwise.

## 5. Wipe Local keeps bundled rows whole (sync delta)
- [x] 5.1 Write `events.rs::after_wipe_local_every_row_is_the_rebuild_of_its_events`: seed the bundled patterns and sounds, rename one bundled pattern, add user items, wipe, snapshot the bell_sounds and vibration_patterns tables, run `recompute_for` on every remaining row's uuid, and snapshot again: equal. Expected: FAIL (with no events left, the recompute deletes the bundled rows), then PASS with the `DELETE ... WHERE target_id NOT IN (...)`.
- [x] 5.2 Write `events.rs::an_edit_after_wipe_local_beats_the_kept_history`: a bundled pattern renamed at clock N, wipe, rename again; the new event's clock > N; a fresh peer pulling both shows the new name. Expected: FAIL (the clock was reset to 0), then PASS with the clock set to MAX of the kept events.
- [x] 5.3 Write `events.rs::after_wipe_local_a_peers_same_named_pattern_stays_beside_the_bundled_one`. Expected: PASS after 1.1. Probe: restore the UNIQUE in the schema; it must then FAIL.

## 6. Docs
- [x] 6.1 Update EVENTS.md "Name collisions" (same names stay; the label dialog), ENTITIES.md (the reclaim steps go), ARCHITECTURE.md (the error.rs line, the upgrade step) and REFACTORING.md (#221's reclaim rest and #238's reclaim item are done by deletion; the P15 row). Run `build-aux/check-specs.sh`.

## Notes
- Part 2c, next: generic serde rebuild, #227, #238, #223 (`winning_mutate` kinds, two passes).
- Pre-build agent (2026-12-06), answered as my calls:
  1. Backup restore would merge two same-named labels → design 7, task 4.3.
  2. Probe 2.2 could not fail → it now tests the return value.
  3. `foreign_key_check` is dropped, since ids are copied and an old orphan would block the open.
  4. The step goes before `mod.rs:379` on the raw connection.
  5. Suffixed rows without events → the SQL strip, which also removes the replay.
  6. An old-way dismissed pair asked again → accepted.
  - The GTK tests are source-text checks, so they get adapted.
  - `except_id` is 0 on insert.
  - 5.1 checked: recompute with no events deletes the row (`vibration_patterns.rs:225`, `bell_sounds.rs:272`).
- Build notes (2026-12-06):
  - 1.1: Deleted the tests that pinned suffixing: `label_name_collision_during_apply_renames_loser_with_uuid_suffix`, `label_name_collision_is_idempotent_on_replay`, `every_device_suffixes_*` (labels, presets, guided files, patterns), `a_pair_suffixed_the_old_way_heals_on_the_next_pull`, `a_name_freed_in_the_same_pull_goes_to_the_new_row`, `a_permanent_name_conflict_is_not_settled_again`, `a_suffixed_preset_starred_here_still_heals`, `user_typed_conflict_lookalike_is_not_a_conflict`, `a_reclaim_that_changes_no_name_reports_nothing`.
  - 1.1: `recompute_*` and `recompute_for` return `()` (the name was only for reclaim). `map_unique_err` and `is_unique_constraint_error` went with their last user.
  - 3.1/3.2 could not run red: the old `list_label_conflicts` does not compile against the renamed fields. Probes instead:
    - reversed uuid order → 4 conflict tests FAIL;
    - case-sensitive grouping → 3.1 FAILS.
  - 4.1 passed on the base, as planned. Probe after 1.1: without `refuse_taken_label`, 8 label tests FAIL.
  - 4.3 found a second place: `label_for_import` matched the file's second "Walking" to the first by name. It now skips labels this import already used (`used`), and a file's second label of a name is inserted without the name check (`insert_label_row(.., false)`), as a peer's would be. `find_label_by_name_from_db` is unchanged; only tests use it.
  - 2.1 probe: with foreign keys left on during the rebuild, both sessions lose their label → FAIL. `presets_mode_idx` comes back through `schema()` right after (design said: the step recreates it).
  - 5.3 probe: UNIQUE restored on pattern names → FAIL.
  - `wipe_local_event_log_clears_user_content_but_keeps_bundled_rows` now asserts that only the kept rows' events stay (it asserted an empty log).
  - 3.4: The MCP debug APK (23:26) ran on emulator slint-api35, whose language is Russian, the longest text, at 411 dp. The DB got a second "Meditation" label with a session, plus the existing fake account, so a failing sync fires the check.
    - The dialog shows "Две метки называются 'Meditation'…" and the count sentence, fully wrapped, with both buttons.
    - Merge: the session moved to label 1, and `label_delete` plus `session_update` events were written.
    - German was not opened: switching the language recreates the activity and stops the MCP server. The string is shorter than the Russian one.

## Review round 1 (2026-12-06): data/sync reviewer, completeness reviewer, /code-review high

Fixed, each with a test seen failing first:
- **Data, IMPORTANT.** Releases up to 26.11.1 sent a suffixed row's stored "(conflict-…)" name in later payloads (starring, config, rename), so the upgrade's rebuild put the suffix back for good.
  - Recomputes (labels, presets, guided files, patterns) now store `plain_name(name, uuid)`.
  - Tests: `events.rs::an_old_peers_suffixed_name_is_stored_plain` and `mod.rs::a_release_event_with_a_conflict_name_rebuilds_plain`.
- **/code-review, important.** An import moved one file label's sessions onto a local same-named label, depending on row order.
  - Name matches now skip local labels whose uuid belongs to one of the file's own labels of that name (`twins`, which replaces `used`).
  - Test: `labels.rs::an_import_keeps_a_files_same_named_labels_apart_in_any_order`.
  - The data reviewer's case (a label renamed here) stays joined: `labels.rs::an_import_joins_a_label_renamed_to_its_name`. It passed before and after the change and guards the rule.
- **Both reviewers.** A 26.11 backup's "Walking (conflict-…)" came back suffixed.
  - The import strips the file names' own suffix once (in `insert_imported`), so twin matching sees the plain name too. Found while fixing: the first version merged a backup's pair.
  - Test: `labels.rs::a_backups_conflict_name_comes_back_plain`.
- **Both reviewers.** The dialog grouped names with Unicode case folding while the name check folds ASCII only, so "Übung"/"übung" made by one device raised a false dialog. It now uses `to_ascii_lowercase`.
  - Test: `labels.rs::names_that_differ_beyond_ascii_case_are_no_conflict`.
- **/code-review.** A Keep Both from before 26.10 could be stored under the smaller uuid. The fix counted either uuid of the pair; round 2 reverted it (see there).
- **Completeness.** Android had no test pinning the new text. Added `app.rs::the_duplicate_label_dialog_names_the_shared_name`.
- **Completeness.** `find_label_by_name_from_db` had no production caller left, so it is now `#[cfg(test)]`.
- **Data.** `bundled_snapshot` compared only some columns; it now compares every column.
- **Docs and specs:**
  - Stale comments fixed (`synced_row.rs`, `recompute_for`, the upgrade call moved out of the pragma comment).
  - The Keep Both scenario was split, one proof line each.
  - New scenarios for each fix above.
  - EVENTS.md, design.md (decisions 3, 4, 8) and OPEN-ISSUES.md (the "suffixed later" line removed) updated.

Set aside:
- **Upgrade detection by `COLLATE NOCASE UNIQUE` text** (/code-review): every release tag from v26.7.1, the first release, has exactly that text. Only pre-release dev databases differ.
- **The dialog names one spelling when the pair differs in case** (/code-review): the wording is Janek's decision, and the Log shows both. Told at hand-over.
- **Wipe Local re-uploads the kept bundled events** (completeness): `reset_remote_trackers` flags every event unsynced, by design of the recovery, and peers dedupe by event uuid. That is what makes 5.2's "wins on a peer" hold.
  - The GTK confirm text "permanently deletes every … event stored on this device" stays. The bundled items' history is not the user's content, and changing it is UI text beyond the proposal.
  - `prepare_wipe_local_recovery_clears_user_content` uses an unseeded database, so its 0 pending still holds.
- **Task 3.4 not done** (both reviewers): done after they read the tree. The emulator check is in Notes.

## Review round 2 (2026-12-06): fix reviewer, /code-review high

Fixed, each with a test seen failing first:
- **Fix reviewer, IMPORTANT.** "Dismissed either uuid" hid a later pair for good.
  - Case: A and B kept both, then A deleted, then a peer's C arrives. B is now the base and is dismissed, so (B, C) is never asked.
  - Reverted to the duplicate's uuid only; `a_pair_kept_by_its_smaller_uuid_stays_kept` and its scenario are gone.
  - A pre-26.10 pair kept under the smaller uuid is asked once more, as design.md Risks accepts.
- **Fix reviewer.** With a "Walking" of this device's own, a backup's two "Walking" labels both joined it.
  - Now only the smallest-uuid label of the file's same-named group may join a label here by name; the others come back under their own uuid.
  - Test: `labels.rs::an_import_keeps_a_files_pair_apart_beside_a_local_namesake`.
- **Fix reviewer.** A file label without a uuid next to a same-named one with a uuid made a second label.
  - It now has no twins and joins by name.
  - Test: `labels.rs::an_import_without_an_id_joins_the_files_namesake`.
- **/code-review round 2, minor only, so no further round.** Fixed, each with a test seen failing first:
  - A file label without a uuid placed before its same-named label with a uuid minted a new uuid, and the uuid label joined it.
    - A uuid-less file label now resolves to the file's smallest-uuid label of that name.
    - Test: `labels.rs::an_import_without_an_id_first_still_keeps_the_files_id`.
  - The upgrade's SQL strip ignored case (LIKE) and cut 20 characters from short uuids.
    - It now matches `plain_name` exactly: `length(uuid) >= 8` and a BINARY compare.
    - Asserted in 2.1 with an upper-case suffix and a 5-character uuid.
  - The table rebuild reset AUTOINCREMENT's counter, so a deleted label's id could come back.
    - `sqlite_sequence` is carried over.
    - Asserted in 2.1: label 5 was deleted, and the next label gets an id above 5. Probe: without the carry-over, FAIL.
  - Set aside: a session's stored guided-file name keeps a 26.11 suffix. It is the snapshot its own event carries, a historical record of what played, and stripping it would change history the event still says.

## /simplify (2026-12-06, four angles)

Done:
- **Altitude.** The import's label matching moved into one pass, `import_label_ids`. It resolves each used file label once, before the sessions are built, with the same rules the tests pin. It replaces `label_for_import`, the per-row remap of labels without an id, the JSON and `json_each` round trip, and the lazy cache.
- **Efficiency.**
  - `plain_name` no longer allocates.
  - The upgrade detection is one query.
  - The remap of a file label without an id no longer runs per row; it is gone with the pass above.
- **Simplification.**
  - `replay_events` folds its refresh after the commit.
  - `list_label_conflicts` takes one `entry` per label.
  - The test helper `session_labels` moved to `test_helpers.rs`, used in labels.rs, data_io.rs and events.rs.
  - `rows_on` and `on_days` serve the import tests.
- **Reuse.** `find_label_by_name_from_db` (tests only) uses `query_one`; the `OptionalExtension` import went with it.

Skipped:
- `refuse_taken_label` next to `synced_row::refuse_taken`: labels are not a `SyncedRow`. Merging them belongs to part 2c's generic rebuild, as the reviewers said too.

## Hand-over
- This is a refactor package (P15 part 2b), so it commits after the simulated tests and Janek's go on the message.
- No hardware-only check comes from it: the Android dialog was checked on the emulator (3.4).
- The GTK dialog's new text was not looked at on screen. It is an `AdwAlertDialog` body, which wraps.

Proposed commit message:

    core: same names from a sync stay; the label dialog finds them by name

    Two devices that picked one name before they synced kept one row
    renamed "(conflict-...)" in the cache with no event, and a reclaim
    pass to take it back; Wipe Local kept bundled rows without their
    events. Both broke "a row is the rebuild of its events", which
    every bug of P15 part 2's first attempt came from.

    Names from a sync are now stored as they are (UNIQUE dropped on
    labels, presets, guided files, patterns; a table rebuild on open,
    ids, sessions and the AUTOINCREMENT counter kept); a row's own
    suffix from 26.11.x is dropped on rebuild, import and upgrade.
    Typed names are still refused when taken (labels now check too).
    The Duplicate Label dialog groups labels by name ("Two labels are
    named '{label}'..."), all nine languages in both apps. Wipe Local
    keeps the bundled rows' events. A backup with two labels of one
    name restores both. P15 2b: the rest of #221, #238's reclaim item.
