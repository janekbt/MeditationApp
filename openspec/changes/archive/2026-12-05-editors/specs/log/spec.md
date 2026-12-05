## ADDED Requirements

### Requirement: Edit Session on the phone saves what the user sees
The phone's Edit Session SHALL offer Save by the same length rule Linux uses, show the date as the rest of the app does, and save the note including the word still being typed.

#### Scenario: An edited session set to 0:00
- **WHEN** a session from the Log is edited and its length set to 0 h 0 min
- **THEN** Save is offered exactly when core's edit rule gives a length, as on Linux
- **TEST** `meditate-android/src/app.rs::edit_save_follows_core`

#### Scenario: The date row in German
- **WHEN** Edit Session opens on a session from 5 December 2026 with the phone in German
- **THEN** the Date row shows the phone's short date with year ("5. Dez. 2026"), not "2026-12-05"
- **TEST** `meditate-android/src/app.rs::edit_date_row_uses_the_apps_date`

#### Scenario: Save while typing the last word
- **WHEN** the user types "calm" into the note and taps Save with the keyboard still up
- **THEN** the saved note ends with "calm"
- **TEST** `meditate-android/src/app.rs::edit_save_lets_go_of_the_note_first`

### Requirement: The phone's date and time pickers open on the session
Each time the phone's date or time picker opens in Edit Session, it SHALL show the session's current date or time, and Back SHALL close it without changing the session.

#### Scenario: A cancelled pick, then the picker again
- **WHEN** the user picks another day, taps Cancel, and opens the date picker again
- **THEN** it shows the session's date, and OK keeps that date
- **MANUAL** on the emulator: pick 1 Dec on a 4 Dec session, Cancel, reopen: the picker shows 4 Dec (Slint builds a popup anew on each show; its state can't be read on the host)

#### Scenario: Back with a picker open
- **WHEN** the date or time picker is open and the user presses Back
- **THEN** the picker closes, Edit Session stays open with its edits, and the app stays in front (not yet while the picker's own text field has the focus: its keyboard mode, its typed date; that waits for Slint)
- **TEST** `meditate-android/src/app.rs::back_closes_an_open_picker`

### Requirement: An edited long session can get its hours back
Custom Time SHALL let an edited session's hours go up to its stored length when that is longer than 23 hours, in both apps, also after the edit lowered them.

#### Scenario: A 30 h session lowered to 25 h and raised again
- **WHEN** a 30 h session is edited, Custom Time set to 25 h, and Custom Time opened again
- **THEN** the hours go up to 30 again, on the phone as on Linux
- **TEST** `meditate-core/src/format.rs::custom_time_keeps_an_edited_sessions_hours`
