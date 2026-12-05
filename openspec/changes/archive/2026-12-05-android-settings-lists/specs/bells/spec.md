## ADDED Requirements

### Requirement: A tapped interval bell switch stays
On the phone, switching an interval bell on or off SHALL update its row in place, so the tapped switch stays and finishes its movement.

#### Scenario: Turning an interval bell off
- **WHEN** the user taps an interval bell's switch
- **THEN** the list is updated in place, not built anew, and the bell's stored state is the switch's
- **TEST** `meditate-android/src/app.rs::interval_bells_have_an_on_off_switch`

### Requirement: A failed sound or pattern name read is logged once
On the phone, when the sound or pattern names can't be read, the failure SHALL be written to the diagnostics log once per "Sounds and patterns can't be read" notice, when that notice starts, not once per row.

#### Scenario: A damaged database
- **WHEN** the Bells page shows ten rows and every name read fails
- **THEN** the log has one "bells.names" line, not one per row
- **TEST** `meditate-android/src/app.rs::an_unreadable_sound_library_says_so_once`
