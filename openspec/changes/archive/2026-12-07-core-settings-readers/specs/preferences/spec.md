## ADDED Requirements

### Requirement: A preference that can't be read can't be changed
When the daily goal or the Bluetooth lead-in can't be read, both apps SHALL say "Settings can't be read" and SHALL keep its rows from being changed, so no step stores a value that was never read.

#### Scenario: Laptop, Preferences open while the goal and lead-in can't be read
- **WHEN** Preferences opens on the laptop while the settings can't be read
- **THEN** the daily goal row and the lead-in switch can't be used, and "Settings can't be read" shows
- **TEST** `meditate-gtk/src/preferences.rs::an_unreadable_value_cannot_be_changed`

#### Scenario: Phone, Preferences open while the goal and lead-in can't be read
- **WHEN** Preferences opens on the phone while the goal or the lead-in can't be read
- **THEN** that row can't be used (the lead-in's length hides), and the failure is said
- **TEST** `meditate-android/src/app.rs::a_failed_read_says_so_and_changes_nothing`
