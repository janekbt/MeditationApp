## ADDED Requirements

### Requirement: A phone settings switch reports only the user's tap
On the phone, a settings switch SHALL report a change only when the user taps it; a value the app sets (a reload, a sprung-back failed save, a row dimmed by Stopwatch) SHALL NOT be written back as a choice.

#### Scenario: The app sets a switch
- **WHEN** the app shows a stored value on a switch row, or puts a switch back after a failed save
- **THEN** no write follows, and no writer needs a guard for it
- **TEST** `meditate-android/src/app.rs::a_switch_reports_only_the_users_tap`

#### Scenario: A failed save without the database
- **WHEN** a Stopwatch, Cues or Box Breath cue change fails because the database can't be reached
- **THEN** the switch shows the default again (off, Both, off), not the unsaved value
- **TEST** `meditate-android/src/app.rs::a_failed_setup_read_shows_the_defaults`

#### Scenario: A read that fails on the phone
- **WHEN** a label, an interval bell, a pattern or the interval bell list can't be read
- **THEN** "Database unavailable" shows, the list keeps its rows and the open edit keeps its label
- **TEST** `meditate-android/src/app.rs::a_failed_read_says_so_and_changes_nothing`

#### Scenario: Stopwatch dims the end bell
- **WHEN** the user turns Stopwatch on and off on the Bells page
- **THEN** the End Bell switch keeps the state the user gave it
- **MANUAL** emulator through the MCP server (the Slint UI has no host test runner)
