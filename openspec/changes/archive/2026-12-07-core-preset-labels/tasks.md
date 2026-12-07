# Tasks: core-preset-labels (P15 part 3b)

Base: d5c7df7d653e1c0fbaa8856d0bdf712f398a14f7. Suites on it: core 1739 + 18 integration, GTK 248, android lib 372, all green (run 2026-12-07).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Android `Tr` strings in `main.slint`)
- [x] 1 Understand (said back, Janek "go"; decisions in the proposal)
- [x] 2 Propose (approved: Janek "go" 2026-12-07, after "no brackets"; pre-build agent: nine questions, answered in Notes)
- [x] 3 Build (core 1743 + 18, GTK 249, android lib 372; clippy core+GTK all-targets, CI -D warnings, Android aarch64 clean)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review (rounds 1 to 5 done, `/simplify` after round 3 and again after round 5)
- [x] 5 Specs, docs, list (REFACTORING #504 out, P15 row, two #303 parts out; OPEN-ISSUES #498, #499 and the then empty "Bugs that wait for a refactor" section out; ARCHITECTURE preset apply through `write_if`; check-specs green after the archive merge)
- [x] 6 Verify and hand over (core 1744 + 18, GTK 249, android lib 372; clippy core+GTK all-targets, CI -D warnings, Android aarch64 clean; non-test lines +33 against the base, mostly `ApplyPlan`; the dialog body is a WrapText and the preset subtitle wraps already, so no layout check is new. Refactor package: no hardware-only check)
- [ ] 7 Ship (deltas merged, folder archived, check-specs green; commit waits for Janek's go on the message)

## Review Focus
- **An older app version on another device** saves presets with the label on and none picked, and reads ours: ours read theirs as the mode's default (2.2); theirs read our stored default label as a pinned label, the same result while it exists → no format change, nothing to migrate.
- **A preset from a newer version that doesn't read:** the merge's retarget still pins it by its stored label; one with none stored and an unknown entry is left alone (as an unreadable preset is everywhere) → 2.4.
- **Old database where the label setting is empty:** reads as the default everywhere (1.1); the "switch on adopts the default" write becomes unneeded → 1.2.
- **A deleted label, an empty preset list, a label with no presets:** 2.3, 4.1, 4.2.
- **Unclamped or old presets in the look:** any difference writes, so the look can only skip writes that change nothing → 3.1, 3.2.
- **Undo after a preset tap:** applies the setup from before the tap through the same look → existing `a_failed_preset_apply_is_not_written_twice` and Undo tests.
- **Another language:** four new strings in both apps, nine languages each → GTK `i18n::` tests, `msgfmt --check`, Android translation tests; Russian and Polish plurals for both counts through two separate plural pieces.

## 1. One label reader (#504)
- [x] 1.1 `labels::label_uuid_from_db(db, mode) -> Result<String>`: the stored uuid, or the mode's default when empty. `resolve_label_for_mode`, `merge_labels` and `snapshot` call it. Existing `labels.rs` reader tests rewritten to the new return (empty reads as the default). Expected: compile stub, FAIL, PASS.
- [x] 1.2 `set_active_for_mode` drops its "adopt the default" write; its tests assert through `resolve_label_for_mode` (switching on with none picked resolves to the default). Probe: the reader returns "" when empty, the tests must FAIL.

## 2. Presets carry a real label (#504, #498)
- [x] 2.1 `preset_config.rs::a_preset_saved_on_the_default_label_holds_that_label`: label on, setting empty, `current_setup` → `Some(default uuid)`. Expected: FAIL then PASS (through 1.1).
- [x] 2.2 `PresetConfig::label_uuid()`: the stored label, or for a switched-on preset with none the default of its timing's mode (Timer → Timer's, Box Breath → Box Breath's); switched off with none stays none. `from_json`/`to_json` stay word for word (the stored-format tests keep their fixtures). `apply`, `preset_subtitle`, `active_presets` (its `shown` puts `label_uuid()` in) and 4.1 read the label through it. Test `format.rs::preset_subtitle_names_the_default_label` (old Timer preset JSON, label on, no uuid; label names hold "Meditation"). Expected: FAIL then PASS.
- [x] 2.3 `apply`: the `(true, None)` arm and its existence check go; a stored label is written, none leaves the setting. Test `preset_config.rs::a_preset_on_a_deleted_default_label_applies_like_a_pinned_one` (default deleted, "Walking" picked, apply: `resolve_label_for_mode` None, label on, preset in `active_presets`). Then `a_preset_from_before_a_merge_applies_like_one_on_a_deleted_label` replaces `a_preset_from_before_a_merge_keeps_the_kept_label`. Expected: FAIL then PASS each.
- [x] 2.4 `retarget_label` loses its own default branch: it and `label_uuid()` share one helper `(enabled, stored, mode) -> label`, the only place the "none means default" rule is written; retarget passes the preset row's mode (it reads raw JSON, so a newer version's preset is still retargeted), `label_uuid()` its timing's. Existing merge tests (`a_preset_without_a_label_keeps_the_label_its_merged_default_went_into`, `merging_a_default_away_leaves_other_presets_alone`) stay green.

## 3. No lock for an applied preset (#499)
- [x] 3.1 `preset_config.rs::applying_the_applied_preset_takes_no_lock`: apply a preset, a second connection takes the write lock, apply it again: Ok at once, no new event. Expected: FAIL (busy) then PASS. `apply` runs its writes through `Database::write_if` (made `pub(crate)`) with a look: the preset, with only what `apply` leaves alone taken from the stored setup (a Timer preset's phase cues; a Box Breath preset's starting and interval bells, and its phases when it has none; an empty bell sound; a switched-off preset's missing label), equals `current_setup`. Interval bells: `apply`'s bell step becomes a plan (bells to switch, bells to add) that `apply` carries out; the look asks for an empty plan instead of comparing lists, so extra library bells, order and rows don't count. The test follows `db/sync_state.rs::an_unchanged_sync_state_is_not_written` (file database, second connection `BEGIN IMMEDIATE`, busy timeout zero); "no new event" is the `events` row count. Both apps call `apply` outside any transaction (GTK `timer/imp.rs:2311`, Android `ui.rs:1609`).
- [x] 3.2 `preset_config.rs::a_preset_that_differs_behind_a_switch_is_still_applied`: label off in both, the label behind the switch differs: apply writes the preset's. Probe: use the active check as the look, must FAIL.

## 4. The delete dialog names presets
- [x] 4.1 Core: `labels::delete_impact(db, label_id) -> Result<DeleteImpactKey>`, `InUse { sessions, presets }` or `Unused`; presets counted: all presets (starred or not) that read, label switch on and `label_uuid()` is this label's. Test `labels.rs::a_label_delete_counts_the_presets_that_lose_it` (pinned on: counts; default-on on the default label: counts; pinned off: not). `delete_impact_key` and its test go. Expected: compile stub, FAIL, PASS.
- [x] 4.2 GTK `labels.rs`: a body function from the key; English "{n} session will lose the label." / "{n} sessions will lose the label.", with presets "{n} session and {presets} will lose the label." / plural, `{presets}` = "{n} preset" / "{n} presets"; presets only "{n} preset will lose the label." / "{n} presets will lose the label."; `Unused` as today. Test `the_delete_body_names_presets_only_when_there_are_some`. A failed read: no dialog, a toast with the existing "Database unavailable" (as Android's `db_read`, no new string). Test `an_unreadable_delete_count_opens_no_dialog` (database taken away). Expected: FAIL then PASS each.
- [x] 4.3 Android: same English; `Tr` functions `n-sessions-lose-label(n)`, `n-sessions-and-presets-lose-label(n, presets)` (plural plus `{0}`, as `main.slint:165`), `n-presets(n)`, `n-presets-lose-label(n)`, replacing `n-sessions-unlabelled`; the failed read keeps `db_read`'s message; `delete_label_impact_text` builds the sentence from `delete_impact`. Test `app.rs::the_delete_body_names_presets_only_when_there_are_some` (source test: the presets part only when presets > 0). Expected: FAIL then PASS.
- [x] 4.4 Translations: the four strings in nine languages, GTK through `update-translations.sh`, Android `lang/`; the old session sentence removed (GTK: the script marks it obsolete; Android: removed by hand from the nine `.po` files). `msgfmt --check` each, `cargo test -p meditate i18n::`.

## 5. Docs
- [x] 5.1 REFACTORING #504 out, P15 row; from #303 "Could be private or merged" the `persist_active_for_mode` and `resolve_label_for_mode` empty-check parts out (done here); OPEN-ISSUES #498, #499 out (and the "With #504/#501" headings).

## Review round 1 (our reviewer and `/code-review` high, 2026-12-07)
Fixed:
- R1.1 (reviewer, IMPORTANT) GTK `an_unreadable_delete_count_opens_no_dialog` asserted only "no dialog": it now asserts the "Database unavailable" toast on the chooser page (test helper `db::shows_toast`, `#[cfg(test)]`). Probe: without the `show_toast` line the test fails.
- R1.2 (both) `delete_impact` read its three parts separately: now one `db.snapshot`.
- R1.3 (both) stale comments about the removed adopt write (GTK `timer/imp.rs`, Android `ui.rs`), the deleted `delete_impact_key`/`persist_active_for_mode` and line numbers (`main.slint`, `ui.rs`); `PresetLabel::uuid` doc.
- R1.4 (both) `turning_the_label_on_stores_the_modes_default_label` and `each_mode_adopts_its_own_default` named a write that is gone and repeated the reader test: removed, the Guided case folded into `an_unpicked_label_reads_as_the_modes_default`.
- R1.5 (reviewer) the labels scenario "A label used by sessions and presets" named the count test for a sentence: it now names the GTK body test; a new scenario "Which presets count" names the core count test.
- R1.6 (reviewer) `merging_a_default_away_leaves_other_presets_alone` built a Box Breath row with Timer timing: given Box Breath timing.
Rejected:
- R1.7 (both) "timing's mode vs row mode for a preset with none picked": a row's timing matches its mode (`PresetTiming` doc, `seeded_preset_config_json_round_trips_through_preset_config_schema`, GTK refuses a row of another mode, Android applies with `preset.mode`), so both give the same default; a row breaking that is already wrong in every other part (timing written to the wrong keys).
- R1.8 (reviewer) the Android body test reads source: the Android glue can't run on the host (as every `ui.rs` test).
Suites after the fixes: core 1741 + 18, GTK 249, android lib 372.

## Review round 2 (fix review and `/code-review` high, 2026-12-07)
Fixed:
- R2.1 (reviewer) a stale comment in GTK `log/imp.rs` naming a function that doesn't exist and a Setup rule that is gone: removed.
- R2.2 (/code-review) `retarget_label` took a label uuid of an unknown shape (a newer version's object) as "none picked" and could overwrite it on a merge: one raw-JSON reader `preset_config::stored_label` (string or null, else none) serves the merge and the count. Test `preset_config.rs::a_label_of_an_unknown_shape_is_left_alone` (FAIL, then PASS).
- R2.3 (/code-review) the delete count skipped a newer version's preset that the merge carries along: it counts through the same raw reader now. `a_label_delete_counts_the_presets_that_lose_it` gained that case (FAIL, then PASS).
- R2.4 (/code-review) the MODIFIED presets requirement said a merge moves "the preset", which the ADDED deleted-label scenario contradicts for a preset arriving later: now "the presets stored on the device at the merge".
- R2.5 (/code-review) 5.1 also removes the two #303 parts this change did.
Suites after the fixes: core 1742 + 18.

## Review round 3 (fix review and `/code-review` high, 2026-12-07)
Both: no bug. Fixed (tests, spec wording, a comment; no behaviour change, so no further round):
- R3.1 (reviewer) the merge moving a preset pinned behind a switched-off switch had no test: `db/labels.rs::a_merge_moves_presets_to_the_kept_label` gained an off preset. Probe: `stored_label` gated on the switch fails it.
- R3.2 (/code-review) the presets requirement said a switched-off preset "only switches it off", but one saved here stores its label behind the switch (my call in the proposal): requirement reworded; the old scenario names older presets; new scenario with `preset_config.rs::a_preset_saved_with_the_label_off_puts_its_label_back` (passed at once, the behaviour exists; probe: `snapshot` storing no label while off fails it).
- R3.3 (/code-review, from before) Android `ui.rs` comment said deleting the picked label falls back to the default: it shows none picked.

## /simplify (four angles, 2026-12-07)
Done:
- S1 (altitude) `stored_already` was a hand-kept copy of `apply`'s rules: `apply` now builds an `ApplyPlan` (changed settings through the new `Database::changed_settings`, shared with `set_settings`; changed phase rows; the bell plan) and `write_if` writes it only when not empty. `bells::slot_settings`/`edit_phase` come out of `edit_slot_bell` so the plan and the slot writer share them. `stored_already`, `apply_writes` and `apply_slot` are gone.
- S2 (efficiency) the bell library was read again in the write: the plan carries it.
- S3 (altitude) "the label a preset shows" was spelled in three callers: `PresetConfig::label_shown` and `preset_config::shown_label` (raw JSON) beside the readers.
- S4 (reuse) `delete_impact` uses `find_label_by_id_from_db`; `uuid_by_id` back to `pub(super)`. Tests take the default label's id through `existing_rowid_by_uuid`.
- S5 (simplification) `delete_impact` checks for the label once, not per preset.
Probe after S1: a plan that is never empty fails `applying_the_applied_preset_takes_no_lock`.
Suites after: core 1743 + 18, GTK 249, android lib 372; clippy core+GTK all-targets, CI -D warnings, Android aarch64 clean.

## Review round 4 (fix review of /simplify and `/code-review` high, 2026-12-07)
Both: the new `apply` writes what the base wrote, apart from the intended label change. Fixed:
- R4.1 (both) the "no lock" test covered Timer only: it now re-applies a Box Breath preset with its phase cues under the held lock too (passed at once; probe: a phase look that always reports a change fails it).
- R4.2 (reviewer) the five breathing values were turned into settings in two places: `settings_keys::breathing_settings`, used by the plan and by `set_breathing` (now one `set_settings`, all or none as before).
- R4.3 (/code-review) a phase named twice in a preset kept the first entry where the base, writing in order, kept the last: only the last entry per phase is planned. Test `preset_config.rs::a_phase_named_twice_takes_its_last_entry` (FAIL, then PASS).
- R4.4 (/code-review) `apply`'s doc said the timing may not match `mode`: corrected (both apps apply a preset of the mode shown).
Suites after: core 1744 + 18, GTK 249, android lib 372; clippy core+GTK all-targets, CI -D warnings, Android aarch64 clean.

## Review round 5 (fix review of round 4 and `/code-review` high, 2026-12-07)
Both: no bug. Fixed (tests and a comment, no behaviour change):
- R5.1 (reviewer) `a_phase_named_twice_takes_its_last_entry` passed for "drop a doubled phase" too: the last entry now differs from the stored row. Probes: "drop doubled" and "first wins" both fail it.
- R5.2 (/code-review) `apply`'s doc missed the Android widget tap (the row's mode while another shows): reworded.
- R5.3 (/code-review) the "no lock" test had no ringing interval bell: it now re-applies one found by its settings (saved without its row) and one by its row.

## /simplify again (after rounds 4 and 5, 2026-12-07)
Done:
- S6 (reuse, altitude) four copies of the pair-to-`&str` adapter: `Database::set_settings` and `changed_settings` take any `AsRef<str>` value; `set_breathing` is `db.set_settings(&breathing_settings(..))`.
- S7 (efficiency, altitude) the plan read each phase row on its own and scanned ahead for doubled phases: one `list_box_breath_phases` read, a loop over `Phase::all()` that takes each phase's last entry. A missing row still counts as a change.
- S8 (altitude) `set_breathing` is `pub(crate)`: no app can write from its screen's copy; the GTK and Android source asserts for that went.
- S9 (simplification) `a_phase_named_twice_takes_its_last_entry` builds its preset from `current_setup`.
Skipped: S10 (efficiency) "the plan's write reads the changed keys again in `set_settings`": only on a tap that writes; one settings writer keeps every write on one path. Refactors with the same behaviour and their tests: no sixth review round (the limit is five; none asked for).
Suites after: core 1744 + 18, GTK 249, android lib 372; clippy core+GTK all-targets, CI -D warnings, Android aarch64 clean.

## Notes
- 1.2 as built: `persist_active_for_mode` folded into `set_active_for_mode` (one writer; also a part of REFACTORING #303 "Could be private or merged", with the dead empty check in `resolve_label_for_mode`: both done). The GTK and Android source tests `label_toggle_uses_cores_rule` went with the adopt rule they guarded; `labels.rs::a_preset_saved_after_turning_the_label_on_pins_the_label` went as a copy of 2.1. Probe for 1.2: none separate; 1.1's stub (empty reader) failed `an_unpicked_label_reads_as_the_modes_default`, and 2.1 failed once the adopt write was gone and before `snapshot` used the reader.
- 2.2: the subtitle test failed (no label), then passed. 2.3: both tests failed, then passed; `a_preset_without_a_label_picks_the_mode_default` now expects the default stored (it was "empty reads as the default").
- 2.4 probe: retarget with `enabled` forced false fails `a_preset_without_a_label_keeps_the_label_its_merged_default_went_into`.
- 3.1 failed (busy), then passed; 3.2 passed at once (the behaviour existed); probe: a look that copies the stored label fails it.
- 4.2: first ngettext through a closure, which xgettext doesn't see; written out with literals. The translation script's run also refreshed every line reference in the nine GTK `.po` files (as each run does).
- Pre-build agent (2026-12-07), nine questions, all answered from the code or as my call: the default is filled by a reader, not by `from_json` (keeps the stored format word for word); a switched-off setup stores its label too (the default when none was picked; older versions then write it behind the switch, which means the same); retarget uses the row's mode, the reader the timing's; interval bells checked by apply's own plan; no caller runs `apply` inside a transaction; the lock test follows `an_unchanged_sync_state_is_not_written`; all readable presets count; GTK says "Database unavailable"; Android names and `.po` pruning as in 4.3/4.4. Nothing outside core reads the label setting raw (grep), so dropping the adopt write is safe.

## Commit message (proposed)
```
core: presets carry a real label, an applied preset takes no lock

A preset saved on the mode's default label stores that label, and one
from an older version reads as its mode's default (#504): one rule,
and the preset list names the label. A preset whose label was deleted
applies like any preset on a deleted label (#498). Applying a preset
first works out what it would change and writes only that, so a tap
on the applied preset takes no lock and can't wait out a sync (#499).
"Delete Label?" says how many sessions and presets lose the label, in
both apps and nine languages; a count that can't be read says so.
```
