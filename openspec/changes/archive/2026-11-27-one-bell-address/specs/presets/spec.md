## ADDED Requirements

### Requirement: A preset that can't be read is not applied
Tapping a preset that holds an entry this version can't read SHALL change nothing and show "This preset can't be read".

#### Scenario: A preset from a newer version names an unknown bell kind
- **WHEN** a Timer preset holds an interval bell of a kind this version doesn't know, and it is read to be applied
- **THEN** reading it fails with "can't be read", not with a database error, so nothing is written
- **TEST** `meditate-core/src/preset_config.rs::a_preset_with_an_unknown_entry_is_not_applied`

#### Scenario: The tap on the laptop says so
- **WHEN** such a preset is tapped on the laptop
- **THEN** "This preset can't be read" shows and the setup stays as it was
- **TEST** `meditate-gtk/src/timer/imp.rs::an_unreadable_preset_says_so`

#### Scenario: The tap on the phone says so
- **WHEN** such a preset is tapped on the phone
- **THEN** "This preset can't be read" shows, not "Save failed", and the setup stays as it was
- **TEST** `meditate-android/src/app.rs::an_unreadable_preset_says_so`

### Requirement: Stored presets keep their form
A preset saved or synced by an earlier version SHALL read with every signal mode, bell kind and phase it had, and a preset saved now SHALL store them in the same words.

#### Scenario: A preset from the last release
- **WHEN** a preset whose JSON holds the phases "in", "holdin", "out", "holdout", the kinds "interval", "fixed_from_start", "fixed_from_end" and the signal modes "sound", "vibration", "both" is read and saved again
- **THEN** it applies the same settings and the saved JSON holds the same words
- **TEST** `meditate-core/src/preset_config.rs::stored_presets_read_and_write_the_same_words`

### Requirement: A preset that can't be read keeps its bells
While a preset of the mode can't be read, editing an interval bell SHALL put the edit into a new bell, as for a bell a readable preset rings.

#### Scenario: A bell is edited while a synced preset can't be read
- **WHEN** a Timer preset can't be read and the user changes an interval bell's time
- **THEN** the list holds the old bell, switched off and unchanged, and the edited one as a new bell
- **TEST** `meditate-core/src/preset_config.rs::an_unreadable_preset_keeps_every_bell`
