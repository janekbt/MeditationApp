# One breath rule

## Why
P6 part 2 (REFACTORING #285, #286, #400, #455, #500, and the Box Breath
part of OPEN-ISSUES #308). The rule "step a phase by one second, inhale
and exhale at least 1 s, at most 20 s" is written in core, in GTK and in
Android, and Slint repeats the limits as literals. Core has two enums
for the same four phases. On Linux a phase step, a new length and "Save
current setup" start from the page's cached pattern: when the database
could not be read at page load, the cache holds 4-4-4-4 and the next
step stores and syncs it silently over the real pattern. Android already
reads the stored pattern and says "Save failed". Android's Setup carries
each phase as five separate properties, set in four copied branches.

## What Changes
- Linux: a phase step and a new Box Breath length start from the
  pattern as stored, read and written in one write; a failed read says
  "Save failed" and writes nothing (as Android does today).
- Linux: "Save current setup" in Box Breath takes the pattern and length
  as stored; a failed read says "Save failed" (as Android does).
- Everything else is invisible: one step rule and one phase enum in
  core, the four phase rows read in one query, Android's phase tiles and
  cue blocks built from one four-row model with the limits from core,
  GTK's four copied phase wirings as one loop.
- Left out: the empty Box Breath sound chooser (waits for bundled voice
  cues, its own item); a failed read at page load still shows 4-4-4-4 on
  the tiles until the next refresh (readers that return `Result` are
  #502, P15); GTK's signal-mode toggle builders (part 3).

## Decisions
- Scope as said back, Janek 2026-11-27: "ja".
- One enum: `Phase` stays (the domain name), `BoxBreathPhaseId` goes;
  the stored words ("in", "holdin", "out", "holdout") stay. (my call)
- The step rule: `BreathPattern::adjusted(phase, delta) -> Option<Self>`,
  `None` when the value is already at its limit; `phase_min_secs(u8)`
  and `CYCLE_MIN_SECS` go, `clamp_from_raw` holds the one minimum table
  via `Phase::min_secs()`. (my call)
- `settings_keys::edit_breathing(db, |pattern, secs|)`: reads with the
  error passed on and writes all five values inside one transaction;
  nothing written when the edit leaves them as they were. (my call)
- A preset's Box Breath timing comes from one core reader that both
  apps call (`PresetTiming::box_breath_from_db(db, stopwatch)`). (my call)
- Android: the phase tiles and cue rows become one `[BbPhaseRow]` model filled through
  `put_rows`; callbacks carry the phase index; the volume tags stay the
  stored phase words. Limits seeded as `bb-phase-max` and a per-row
  `min-seconds`. (my call)

## Capabilities
### Modified Capabilities
- `box-breath`: a change to the pattern starts from the stored one on
  both apps; a failed read writes nothing.

## Impact
- Core: `breath.rs`, `settings_keys.rs`, `bells.rs`
  (`box_breath_cues_from_db`), `preset_config.rs`, `session/mod.rs`
  (`phase_to_id` goes), every `BoxBreathPhaseId` user (db, events,
  seeds, bell_volume, local_changes).
- GTK: `timer/imp.rs` (adjust_phase, length commit, snapshot, the four
  phase wirings, `box_breath()` in `constructed`), `timer/mod.rs` tests,
  `db/mod.rs` re-export.
- Android: `ui/main.slint` (PhaseTile, PhaseCue, the `bbc-*` and
  `bb-*` properties), `src/ui.rs` (refresh_boxbreath_cues, on_bb_adjust,
  the length commit, `bbc_phase_handlers!`, volume tags), `src/app.rs`
  tests.
- Translations: none.
- Data: none; stored words unchanged (preset and event tests guard them).
- Android build environment: untouched.
- Docs: REFACTORING.md (#285, #286, #400, #455, #500 out; P6 row),
  OPEN-ISSUES.md (#308's Box Breath part), ARCHITECTURE.md if it names
  `BoxBreathPhaseId`.
