## MODIFIED Requirements
### Requirement: A name is trimmed and must be free
Every created, renamed or imported name SHALL lose its leading and trailing spaces and SHALL be refused when it is empty or used by another item of the same kind, ignoring case.

#### Scenario: Spaces around a name
- **WHEN** a preset, label, guided file, bell sound or pattern is created or renamed as "  Walk  "
- **THEN** it is stored as "Walk"
- **TEST** `meditate-core/src/naming.rs::every_kind_stores_a_name_without_outer_spaces`

#### Scenario: An import's picked file name on Linux
- **WHEN** the user imports "Pulse.ogg" while a sound "Pulse" exists
- **THEN** the import dialog opens with Import off and "This name is already in use", before any conversion
- **TEST** `meditate-gtk/src/name_dialog.rs::an_import_checks_the_picked_files_name`

#### Scenario: An empty name
- **WHEN** any of the five kinds is created or renamed as "   "
- **THEN** the write is refused and nothing changes
- **TEST** `meditate-core/src/naming.rs::every_kind_refuses_an_empty_name`

#### Scenario: A bell sound takes a used name in other case
- **WHEN** a bell sound "Kansho" exists and another sound is imported or renamed as "kansho"
- **THEN** the write is refused as a taken name
- **TEST** `meditate-core/src/db/bell_sounds.rs::a_bell_sound_cannot_take_a_used_name`

#### Scenario: A label takes a used name in other case
- **WHEN** a label "Walking" exists and another label is created or renamed as "walking"
- **THEN** the write is refused as a taken name and nothing is sent; renaming "Walking" itself to "walking" works
- **TEST** `meditate-core/src/db/labels.rs::a_label_cannot_take_a_used_name`

#### Scenario: A preset renamed to a name another preset holds
- **WHEN** a preset is renamed to a name another one holds
- **THEN** the rename is refused with the duplicate-name message and the name stays
- **TEST** `meditate-core/src/db/presets.rs::update_preset_name_duplicate_returns_error_and_rolls_back`

#### Scenario: A guided file renamed to a name another file holds
- **WHEN** a guided file is renamed to another file's name in other letter case
- **THEN** the rename is refused with the duplicate-name message and nothing is sent
- **TEST** `meditate-core/src/db/guided_files.rs::renaming_a_guided_file_to_a_taken_name_sends_nothing`

#### Scenario: A pattern renamed to a name another pattern holds
- **WHEN** a vibration pattern is renamed to another pattern's name in other letter case
- **THEN** the rename is refused with the duplicate-name message and nothing is sent
- **TEST** `meditate-core/src/db/vibration_patterns.rs::renaming_a_pattern_to_a_taken_name_sends_nothing`

#### Scenario: Bell sounds that already share a name
- **WHEN** two bell sounds already have the same name (from an older version or a sync)
- **THEN** both still load and play, and either can be renamed to a free name; a rename that only changes the case of the shared name is refused, since the other sound holds it
- **TEST** `meditate-core/src/db/bell_sounds.rs::bell_sounds_that_already_share_a_name_keep_working`

#### Scenario: A new label is known at once
- **WHEN** a label is created
- **THEN** the app gets the new label from the write itself, so a save that worked never reports "Save failed"
- **TEST** `meditate-core/src/db/labels.rs::creating_a_label_returns_it`

#### Scenario: A new preset is starred
- **WHEN** a preset is created from either app
- **THEN** it is starred, so it shows on Setup's chips at once
- **TEST** `meditate-core/src/db/presets.rs::a_new_preset_is_starred`
