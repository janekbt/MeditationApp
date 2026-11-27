## ADDED Requirements

### Requirement: A change to the pattern starts from the stored one
A phase step, a new Box Breath length and "Save current setup" in Box Breath SHALL start from the pattern and length as stored at that moment, and SHALL write nothing and say "Save failed" when they can't be read.

#### Scenario: A phase step after another device changed the pattern
- **WHEN** the stored pattern became 5-7-8-0 through a sync while the page still shows 4-4-4-4, and the user taps + on Inhale
- **THEN** 6-7-8-0 is stored, and the synced hold and exhale stay
- **TEST** `meditate-core/src/settings_keys.rs::a_breath_edit_starts_from_the_stored_pattern`

#### Scenario: A phase step while the pattern can't be read
- **WHEN** the stored pattern can't be read and the user taps + on a phase or sets a new length
- **THEN** nothing is stored or sent to other devices
- **TEST** `meditate-core/src/settings_keys.rs::a_breath_edit_that_cannot_read_writes_nothing`

#### Scenario: Linux steps and length changes go through the stored pattern
- **WHEN** the user steps a phase or sets a length on Linux
- **THEN** the change is made on the stored pattern, and a failed read says "Save failed"
- **TEST** `meditate-gtk/src/timer/mod.rs::a_breath_change_starts_from_the_stored_pattern`

#### Scenario: A preset saved from Box Breath carries the stored pattern
- **WHEN** the user saves the current setup in Box Breath
- **THEN** the preset carries the stored pattern and length; when they can't be read, no preset is saved
- **TEST** `meditate-core/src/preset_config.rs::a_box_breath_preset_takes_the_stored_pattern`

### Requirement: Each phase stays within its limits
A phase step SHALL keep inhale and exhale between 1 and 20 seconds and both holds between 0 and 20, and a step past a limit SHALL change nothing.

#### Scenario: Stepping at a limit
- **WHEN** the user taps − on an Inhale of 1 s, − on a hold of 0 s, or + on any phase at 20 s
- **THEN** the pattern stays as it was and nothing is written
- **TEST** `meditate-core/src/breath.rs::a_step_past_a_limit_changes_nothing`

#### Scenario: The phone's buttons follow the same limits
- **WHEN** a phase on the phone is at its limit
- **THEN** its − or + button is disabled, the limits coming from the same rule
- **TEST** `meditate-android/src/app.rs::the_phase_limits_come_from_core`
