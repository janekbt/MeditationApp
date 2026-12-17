# Design: Do Not Disturb during a session

## Context
A preset's setup travels as `config_json` in the synced presets table.
The maintainer wants the new switch in presets, like Keep Screen Awake.

## Goals / Non-Goals
- Goal: a preset saves and applies the mode's Do Not Disturb switch.
- Non-goal: a schema change, a new event kind.

## Decisions
- One additive `do_not_disturb` field with `#[serde(default)]`, as
  `auto_finish` was added in 26.11: older JSON reads it as off, older
  releases ignore the unknown field. It is written only when on, so
  every other preset keeps its stored words
  (`stored_presets_read_and_write_the_same_words` stays as it is). Rejected: a separate column (a schema
  change for one bool).

## Risks / Trade-offs
- A preset edited and saved by an older release drops the field (it
  re-serializes without it), so it applies off afterwards. Same as
  `auto_finish`; accepted.
- On Linux the field is only carried; a preset saved there takes the
  synced setting's value.

## Migration Plan
None: the field is additive. Proof: a 26.11.1 preset JSON (no field)
loads and applies the switch off
(`a_preset_from_before_do_not_disturb_applies_it_off`).

## Open Questions
None.
