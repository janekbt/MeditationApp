## ADDED Requirements

### Requirement: Edit Session's time picker keeps AM and PM
On the phone, the time picker SHALL return the time it shows: with the 12-hour clock it SHALL open in the time's half of the day with the hour as 1 to 12, keep AM or PM when an hour is picked on the dial, and in keyboard mode, with either clock, SHALL return the typed time.

#### Scenario: Picking an hour on the dial in the afternoon (12-hour clock)
- **WHEN** with the 12-hour clock the user edits a session that started at 20:45, opens the time picker, taps 2 on the dial and then OK, then Save
- **THEN** the session starts at 14:45 (2:45 PM in the Log)
- **MANUAL** on the API 35 emulator; Slint's `tests/cases/input/material_time_picker_12_hour.slint` (#15417) runs against our file in a Slint checkout.

#### Scenario: An afternoon time opens as PM (12-hour clock)
- **WHEN** with the 12-hour clock the user opens the time picker of a session that started at 15:20
- **THEN** the hour reads 3, PM is selected and the dial marks 3
- **MANUAL** on the API 35 emulator; same Slint test.

#### Scenario: A typed time is saved
- **WHEN** the user switches the time picker to the keyboard, types 7 and 05, taps PM (12-hour clock) and OK, then Save; and with the 24-hour clock types 19 and 05
- **THEN** the session starts at 19:05 both times
- **MANUAL** on the API 35 emulator; same Slint test.
