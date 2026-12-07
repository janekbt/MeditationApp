## ADDED Requirements

### Requirement: An unreadable setup keeps what the page shows
When the Timer page or its preset list can't read the stored settings, both apps SHALL say "Settings can't be read" once and keep every value, switch and active mark the page showed.

#### Scenario: Laptop, the page loads while the settings can't be read
- **WHEN** the Timer page shows 25 minutes with Stopwatch Mode off and the setup is loaded again while the settings can't be read
- **THEN** "Settings can't be read" shows and the page still shows 25 minutes with Stopwatch Mode off
- **TEST** `meditate-gtk/src/timer/imp.rs::an_unreadable_setup_keeps_the_page_and_says_so`

#### Scenario: Phone, the page loads while the settings can't be read
- **WHEN** the phone's Timer page is loaded again (mode switch, sync, preset apply, spring-back) while the settings can't be read
- **THEN** "Settings can't be read" shows once and no value, switch or bell row is set from a default
- **TEST** `meditate-android/src/app.rs::an_unreadable_setup_keeps_the_page_and_says_so`

#### Scenario: The remembered mode and file can't be read at startup
- **WHEN** the app starts and the mode and Guided file used last can't be read
- **THEN** it opens in Timer with nothing chosen, says "Settings can't be read", and the stored choice is not overwritten
- **TEST** `meditate-gtk/src/timer/imp.rs::an_unreadable_setup_keeps_the_page_and_says_so`

#### Scenario: The active check can't read the setup
- **WHEN** a preset shows as active and the setup can't be read when the marks are refreshed
- **THEN** the check reports the failure instead of "no preset is active", and both apps keep the mark and say "Settings can't be read"
- **TEST** `meditate-core/src/preset_config.rs::an_unreadable_setup_is_an_error_for_the_active_check`

#### Scenario: Laptop, the marks stay when the setup can't be read
- **WHEN** on the laptop a preset shows as active and the preset list is rebuilt while the settings can't be read
- **THEN** that preset still shows as active
- **TEST** `meditate-gtk/src/timer/imp.rs::an_unreadable_setup_keeps_the_active_mark`

### Requirement: The current setup is what is stored
"Save current setup", a preset tap's Undo and Start SHALL take the length, Stopwatch Mode and breath pattern from what is stored, never from a copy on the page.

#### Scenario: The stored Timer length is saved
- **WHEN** the stored Timer length is 25 minutes and the current setup is taken for a preset
- **THEN** the preset holds 25 minutes; when the settings can't be read it is an error, not 10 minutes
- **TEST** `meditate-core/src/preset_config.rs::the_current_setup_is_read_from_the_database`

#### Scenario: Start runs the stored length
- **WHEN** 25 minutes are stored for the Timer and Start is pressed, whatever the page showed after a failed load
- **THEN** the session counts down 25 minutes; when the settings can't be read it is an error, not the page's 10 minutes
- **TEST** `meditate-core/src/session/settings.rs::a_start_takes_its_shape_from_what_is_stored`

## MODIFIED Requirements

### Requirement: A phone settings switch reports only the user's tap
On the phone, a settings switch SHALL report a change only when the user taps it; a value the app sets (a reload, a sprung-back failed save, a row dimmed by Stopwatch) SHALL NOT be written back as a choice.

#### Scenario: The app sets a switch
- **WHEN** the app shows a stored value on a switch row, or puts a switch back after a failed save
- **THEN** no write follows, and no writer needs a guard for it
- **TEST** `meditate-android/src/app.rs::a_switch_reports_only_the_users_tap`

#### Scenario: A failed save without the database
- **WHEN** a Stopwatch, Cues or Box Breath cue change fails because the database can't be reached
- **THEN** "Save failed" and "Settings can't be read" show, and no row is set from a default
- **TEST** `meditate-android/src/app.rs::an_unreadable_setup_keeps_the_page_and_says_so`

#### Scenario: A read that fails on the phone
- **WHEN** a label, an interval bell, a pattern or the interval bell list can't be read
- **THEN** "Database unavailable" shows, the list keeps its rows and the open edit keeps its label
- **TEST** `meditate-android/src/app.rs::a_failed_read_says_so_and_changes_nothing`

#### Scenario: Stopwatch dims the end bell
- **WHEN** the user turns Stopwatch on and off on the Bells page
- **THEN** the End Bell switch keeps the state the user gave it
- **MANUAL** emulator through the MCP server (the Slint UI has no host test runner)
