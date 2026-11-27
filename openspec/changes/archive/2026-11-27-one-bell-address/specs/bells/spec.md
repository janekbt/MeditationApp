## ADDED Requirements

### Requirement: An unreadable sound library is not shown as missing sounds
When the sounds or patterns can't be read, bell rows SHALL show no sound or pattern name instead of "Missing", and the page SHALL show "Sounds and patterns can't be read" once per refresh.

#### Scenario: A name read fails in core
- **WHEN** a bell's sound or pattern name is looked up and the read fails
- **THEN** the lookup returns the error, not "Missing"
- **TEST** `meditate-core/src/bells.rs::a_name_read_that_fails_is_an_error`

#### Scenario: The library is locked while the laptop's bell rows refresh
- **WHEN** the Interval Bells list or Setup's bell rows refresh and the sound library can't be read
- **THEN** no row says "Missing", the names are empty, and one "Sounds and patterns can't be read" shows
- **TEST** `meditate-gtk/src/bells.rs::an_unreadable_sound_library_says_so_once`

#### Scenario: The library is locked while the phone's bell rows refresh
- **WHEN** the Interval Bells list or Setup's bell rows refresh on the phone and the sound library can't be read
- **THEN** no row says "Missing", the names are empty, and one "Sounds and patterns can't be read" shows
- **TEST** `meditate-android/src/app.rs::an_unreadable_sound_library_says_so_once`

### Requirement: A new interval bell is saved in one write
A new interval bell SHALL be stored with all its settings, its volume included, in one write that sends one change to other devices.

#### Scenario: A new bell with a changed volume
- **WHEN** a new interval bell is saved with a volume of 80
- **THEN** one bell exists with volume 80 and one change is queued for sync
- **TEST** `meditate-core/src/db/interval_bells.rs::a_new_bell_with_its_volume_is_one_change`

#### Scenario: Save on the phone's new-bell editor
- **WHEN** the user creates a bell on the phone, moves its volume and taps Save
- **THEN** exactly one new bell is in the list, with that volume
- **TEST** `meditate-android/src/app.rs::a_new_bell_with_a_changed_volume_is_saved_once`

#### Scenario: A preset brings back a bell the list no longer has
- **WHEN** a preset whose bell was deleted is applied
- **THEN** the bell is added with the preset's volume in one change
- **TEST** `meditate-core/src/preset_config.rs::a_readded_preset_bell_is_one_change`
