## REMOVED Requirements
### Requirement: A name conflict is settled once
**Reason**: nothing is suffixed any more, so there is nothing to settle.
**Migration**: "Same names from a sync stay for every kind" below; the three rename-refused scenarios move to the names spec.

## ADDED Requirements
### Requirement: Same names from a sync stay for every kind
A preset, guided file or vibration pattern from another device whose name is already used here SHALL be stored and shown under its own name, beside the other.

#### Scenario: Two devices create a preset "Calm" before they sync
- **WHEN** two devices each create a preset "Calm", a guided file "Body Scan" and a pattern "Wave" with different settings, and both sync
- **THEN** both devices show two of each under that name, each with its own settings, and no item is renamed
- **TEST** `meditate-core/src/db/events.rs::same_names_from_two_devices_all_stay`

#### Scenario: A device on 26.11 sends a conflict name
- **WHEN** a device still on 26.11 sends a label, preset, guided file or pattern under its stored "Calm (conflict-...)" name
- **THEN** it is stored and shown as "Calm"
- **TEST** `meditate-core/src/db/events.rs::an_old_peers_suffixed_name_is_stored_plain`

#### Scenario: The update finds a conflict name in this device's history
- **WHEN** the app updates over a 26.11.1 database whose suffixed preset was starred there, so its newest event carries "Calm (conflict-...)"
- **THEN** the preset shows as "Calm" after the update
- **TEST** `meditate-core/src/db/mod.rs::a_release_event_with_a_conflict_name_rebuilds_plain`

#### Scenario: A peer renames its item to a name used here
- **WHEN** a peer renames its preset "Evening" to "Calm" while this device has a preset "Calm"
- **THEN** both presets show as "Calm" here after the sync
- **TEST** `meditate-core/src/db/events.rs::a_peers_rename_to_a_used_name_is_stored_as_it_is`

### Requirement: Wipe Local keeps the bundled items whole
Wipe Local SHALL keep the bundled bell sounds and vibration patterns together with their history, so each kept item is what its history says.

#### Scenario: Rebuilding after Wipe Local
- **WHEN** a device with an edited bundled pattern and user items wipes local, and then everything is rebuilt from the history
- **THEN** no item changes
- **TEST** `meditate-core/src/db/events.rs::after_wipe_local_every_row_is_the_rebuild_of_its_events`

#### Scenario: An edit right after Wipe Local
- **WHEN** a bundled pattern was renamed before Wipe Local, and is renamed again right after it
- **THEN** the new name stays on this device and wins on a peer
- **TEST** `meditate-core/src/db/events.rs::an_edit_after_wipe_local_beats_the_kept_history`

#### Scenario: A peer's pattern with a bundled pattern's name after Wipe Local
- **WHEN** a device wipes local and then pulls a peer's own pattern named "Pulse"
- **THEN** both patterns "Pulse" show, and the bundled one is unchanged
- **TEST** `meditate-core/src/db/events.rs::after_wipe_local_a_peers_same_named_pattern_stays_beside_the_bundled_one`
