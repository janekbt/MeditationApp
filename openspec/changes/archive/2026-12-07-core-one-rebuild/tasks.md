# Tasks: core-one-rebuild (P15 part 2c)

Base: 095db10172e9ee2e55585fde350141d85751b99b. Suites on it: core 1733 + 18 integration green (rerun 2026-12-07); android 371, GTK 243 green at this commit (final runs of part 2b, not rerun: this change is core-only).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded by the gate; no Android UI touched)
- [x] 1 Understand (said back; Janek: labels join the shared rebuild, "go"; `from_payload` by hand)
- [x] 2 Propose (approved: Janek "go" 2026-12-07; pre-build agent: six questions, see Notes)
- [x] 3 Build (core 1737 + 18 green)
- [x] 4 Review (two reviewers, data/sync and completeness, plus `/code-review`), then `/simplify` after the last review. Round 1 done (minor only, fixed); `/simplify` next
- [x] 5 Specs, docs, list (check-specs green; EVENTS.md, ENTITIES.md, ARCHITECTURE.md, meditate-core README and lib.rs, OPEN-ISSUES.md #172 pointer, REFACTORING.md #223/#227/#238 out and the P15 row)
- [x] 6 Verify and hand over (core 1737 + 18 integration, android lib 371, GTK 243; clippy core+GTK all-targets clean, CI clippy -D warnings clean; Android aarch64 clippy not run: no Android code changed; non-test lines -178 against the base. Refactor package: no hardware check, nothing for the hardware list)
- [x] 7 Ship (deltas merged and archived 2026-12-07, Janek "go")

## Review Focus
- **Old payload shapes** (bells before seconds, before volumes, sounds before categories, guided files and patterns without `updated_iso`, presets without `updated_iso`): each default moves into `from_payload` unchanged → existing tests (`interval_bells.rs` legacy-minutes tests, the volume and category defaults) stay green; any default that has no test gets one in 2.x before its code moves.
- **Payload unchanged on the wire:** what each kind sends is still its `payload()` → existing `every_local_write_is_stored_as_a_peer_stores_it` and the label payload tests.
- **A 26.11.x conflict suffix in a payload:** `plain_name` moves into `from_payload` of labels, presets, guided files, patterns → existing `an_old_peers_suffixed_name_is_stored_plain`, `a_release_event_with_a_conflict_name_rebuilds_plain`.
- **The old Kansho name:** `bundled_name` moves into the bell sound's `from_payload` → existing Kansho test.
- **An unknown value from a peer** → 1.1.
- **Peer lengths and times out of range** → the four existing clamp tests in the sync spec.
- **Points out of range** → 1.2.
- **A deleted row, a replayed event, a delete tie:** the newest-event lookup is unchanged → existing `replay_events_*` and tombstone tests.
- **Wipe Local, then rebuilding everything:** existing `after_wipe_local_every_row_is_the_rebuild_of_its_events`.
- **An older build's cache upgrade walk** (`rebuild_events_from_older_builds`) runs the same single pass → existing upgrade tests.
- **Label local writes** (duplicate name, case-only rename of itself, unchanged rename sends nothing, insert by an existing uuid returns its id, import unchecked insert) → existing labels tests stay green through 3.1.
- **Box Breath phase and setting with no event:** the row stays as seeded → existing `wipe_local_event_log_keeps_box_breath_phases_seeded_at_defaults` and settings tests.
- **A rename re-links nothing (#227):** not visible (the id stays); no test, the existing link tests prove nothing broke.
- **Another language, another device's UI:** no text changes.

## 1. Pin behaviour before the rebuild moves
- [x] 1.1 Write `events.rs::a_peers_unknown_value_stops_the_pull_and_stores_nothing` (a `bell_sound_insert` with category "chime" and a `label_insert` in one `replay_events`: Err, no bell, no label). Expected: PASS on the base (the CHECK constraint); probe: drop the CHECK's effect by mapping "chime" to "general" in the recompute, must FAIL. Then it must stay green through 2.x, where `from_payload` refuses the value with `DbError::Decode`.
- [x] 1.2 Write `vibration_patterns.rs::a_peers_points_out_of_range_are_clamped` (peer insert with `intensities_json` "[-0.5,0.4,1e300]": stored row reads [0.0, 0.4, 1.0]; `update_vibration_pattern` with a new name sends `intensities_json` "[0.0,0.4,1.0]"). Expected: FAIL on the base (reads [-0.5, 0.4, inf], sends a null), PASS with the clamp in the pattern's `from_payload` (2.1).
- [x] 1.3 Write `events.rs::a_session_and_its_label_link_in_either_order` (record a label insert and a session insert on it, call `recompute_for(Session)` then `recompute_for(Label)`: the session's label id is the label's). Expected: PASS on the base (the label recompute re-links on every run); probe: delete the re-link UPDATE, must FAIL.
- [x] 1.4 Write `labels.rs::a_label_a_peers_rename_brings_back_gets_its_sessions_back` (label "Walk" with two sessions, synced; here a `label_delete` at lamport 10; the peer's `label_rename` "Stroll" at lamport 11 arrives: "Stroll" exists and both sessions show it). Expected: PASS on the base; probe as 1.3.

## 2. One rebuild (#238, #223)
- [x] 2.1 In `synced_row.rs`: `fn from_payload(uuid, &Value) -> Result<Self>` on `SyncedRow`; `fn columns(&self) -> Value` defaulting to `payload()`; `Database::rebuild<R>(uuid) -> Result<()>` (newest event with `R::INSERT`, `R::UPDATE`, `R::DELETE`; none: `delete_row`; else `from_payload` and one upsert `INSERT INTO {TABLE} (cols) VALUES (?..) ON CONFLICT(uuid) DO UPDATE SET c = excluded.c` over `COLUMNS` without `id`, values from `columns()` (bool as 0/1), through `prepare_cached`). Move each kind's parsing from its `recompute_*` into `from_payload` unchanged, plus `plain_name`/`bundled_name`; an unknown string in a column with a CHECK (bell `kind`, `signal_mode`, sound `category`, preset `mode`, pattern `chart_kind`) is `DbError::Decode`, while a missing, `null` or non-string value takes its default as today and an unknown time unit falls back to minutes as today; the pattern's points go through one helper shared with `from_row` (`[]` when the text is not a list of numbers, as today; each point clamped to 0..1); `IntervalBell::columns` maps `volume` to `volume_pct`. `recompute_for` calls `rebuild::<R>` for the five kinds; their `recompute_*` go. Proof: core suite green, 1.1 and 1.2 green.
- [x] 2.2 `winning_mutate(target, [insert, update], delete: Option<EventKind>)` (a `None` binds NULL, which no event's kind equals). `recompute_box_breath_phase` and `recompute_setting` call it instead of their own queries; the Box Breath upsert goes through `prepare_cached`. Proof: existing `the_winner_of_a_target_is_found_without_sorting` (query plan) and the Box Breath and settings tests green.

## 3. Labels on the shared path (#227, #223)
- [x] 3.1 `impl SyncedRow for Label` (`labels`, `id, uuid, name`, `LabelInsert`/`LabelRename`/`LabelDelete`, `DuplicateLabel`). `insert_label_row` → `insert_row`; `update_label` → `uuid_by_id` + `edit_row`; `delete_label` → `delete::<Label>`; `refuse_taken_label` goes if nothing else uses it. `recompute_label` = row existed? + `rebuild::<Label>` + the re-link UPDATE only when the row did not exist before and does now. Proof: all labels tests, 1.3, 1.4 green.
- [x] 3.2 `recompute_touched` becomes one loop; its doc says why order no longer matters. Proof: 1.3 green (`replay_events_session_resolves_label_id_from_same_batch` went in the second /simplify: it hit either order by chance, 1.3 pins it).

## 4. Docs and list
- [x] 4.1 EVENTS.md "Version skew": an unknown value is refused before the write (same result). Grep ARCHITECTURE.md, ENTITIES.md, meditate-core/README.md for `recompute_` and fix what they say. REFACTORING.md: #223, #227, #238 leave; the P15 row names part 2c.

## Notes
Build:
- 1.1, 1.3, 1.4 passed on the base (the behaviour existed, as planned). Probes: mapping "chime" to "general" in the bell sound recompute failed 1.1; skipping the re-link UPDATE failed 1.3 and 1.4. Restored.
- 1.2 failed on the base as expected (read back [-0.5, 0.4, inf]).
- 3.1: `refuse_taken_label` and `insert_label_row` went; `Label`'s `COLUMNS` is "id, name, uuid" to reuse `label_row`.
- 4.1: also OPEN-ISSUES #172's pointer to the old recompute name.

Review round 1 (two reviewers, data/sync and completeness, plus `/code-review` high): spec PASS from both, minor findings only.
- Fixed: the unknown-value test loops over all five CHECK fields (probe: preset mode back to a default fails it); 1.4 deletes with `delete_label` (the local path); new scenario and test `a_label_restored_here_gets_its_sessions_back` (the restore re-link Janek approved; probe: no re-link fails it); `uuid` left out of the upsert's SET; a `debug_assert` that every column has a payload key; stale two-pass comments (`EventKind::entity`, a test comment); ARCHITECTURE.md tree, ENTITIES.md (fields list, checklist), meditate-core README and lib.rs; two double blank lines.
- Rejected (shown to Janek): the re-link scan on a label created on this device (/code-review nit). A peer's first `label_insert` needs the scan and looks the same as a local one; telling them apart needs state no one else uses. It is one scan per created label, which every peer label paid before, and creating a label is a rare hand action.
- Rejected (shown to Janek): building the upsert SQL once per type (/code-review nit). A hand-kept SQL const per type is what this change removed; the per-call `format!` is small next to the statement it runs.
- No second round: the fixes change no behaviour, data or sync (tests, docs, a SET entry that wrote a value onto itself, a debug check).

/simplify (four angles):
- Done: `labels` in the `synced_row.rs` module doc; a stale two-pass line in a test comment; `known` imported instead of its full path; the unknown-value test uses `existing_rowid_by_uuid`; `SESSION_X` in the new label tests; the old cross-pull re-link test on `synth_*` (14 lines shorter).
- Done, schema (Janek chose it, 2026-12-07): the re-link moved to the `labels_link_sessions` trigger (design.md); `recompute_label` went, labels rebuild through `rebuild::<Label>`. Also settles efficiency item 1 (the second existence lookup). New scenario and test `a_release_database_links_a_session_to_its_late_label` (26.11.1 database); probe: the trigger matching nothing failed it and four other link tests.
- Kept: `a_session_and_its_label_link_in_either_order` beside the older cross-pull test (simplification 3): one is the order within one pull, the other two pulls, both named by the spec.
Review round 2 (fix review, data/sync, plus `/code-review` high): PASS, nits only, fixed: three stale `recompute_label` comments in `tests/sync_roundtrip.rs`; ARCHITECTURE.md and EVENTS.md wording on how rows are rebuilt, and the trigger under "Additive schema objects"; a column with no payload key is now a `DbError::Decode` in release too (was a `debug_assert`, then a silent NULL). No third round: wording, and an error path no row reaches today (every kind's payload covers its columns, `every_local_write_is_stored_as_a_peer_stores_it`).
- Skipped, plainly wrong: renaming `volume_pct` (altitude 2; design.md: a 26.11.x build could no longer read its bells). Skipped: binding borrowed values in `sql_value` (efficiency 2): a few short copies per rebuilt row, and the borrow would need the payload kept alive beside the statement for no measurable gain.

Pre-build agent (six questions), answered as my calls:
- No cache rebuild (`CACHE_SCHEMA_VERSION` stays 2). A damaged pattern already stored is clamped where it is read (`from_row` shares the points helper), so a later edit sends valid points without a rebuild. Sessions orphaned beside an existing label cannot arise: a session only loses its label when the label row goes, and a label row that comes back is a create, which re-links.
- "Unknown value" means only an unknown string in a CHECK column (what fails today). Wrong type or `null` keeps today's default; unknown time units keep today's fallback. Otherwise a future build would stop every pull here.
- `intensities_json` that isn't a list of numbers is stored as `[]` (today: stored as text, read as `[]`; the same pattern either way).
- An interval bell's legacy `minutes`/`jitter_pct` columns come from `payload()` like a local save (a pre-seconds peer's `jitter_pct` 80 is stored as 50); the times this build uses are the same (`resolve_bell_times` falls back to the columns only when they disagree with the stored seconds). Only a downgraded build reads those columns.
- A label created on this device or by an import also re-links (the shared rebuild cannot tell who created it): a restored backup that brings back a label deleted here gives it its old sessions back, as a peer's sync would. Shown to Janek with the proposal.

Second /simplify (after round 2; reuse, efficiency, altitude: nothing):
- Done: `replay_events_session_resolves_label_id_from_same_batch` deleted (covered on purpose by 1.3); `session_arriving_before_label_gets_relinked_when_label_arrives` deleted, its scenario now proved on a 26.11.1 database by `a_release_database_links_a_session_to_its_late_label` (the separate 26.11.1 scenario merged into it); `label_relink_only_targets_…` on `synth_*`; `delete_row` returns `()` (no caller read the bool); `plain_name_of` replaces four copies in `from_payload`; a re-flowed comment in `tests/sync_roundtrip.rs`.

## Commit message (proposed)
core: one rebuild for the synced rows, labels included

Labels, presets, guided files, vibration patterns, bell sounds and
interval bells each rebuilt their row from a peer's event with their
own parser and upsert. Each now only reads its payload (from_payload);
one rebuild writes the row from its column list. A label row that is
made links its sessions through a schema trigger, so a rename no
longer scans every session event and replay needs one pass. Box Breath
phases and settings use the same newest-event lookup. A peer's pattern
points are clamped to 0..1. REFACTORING #223, #227, #238.
