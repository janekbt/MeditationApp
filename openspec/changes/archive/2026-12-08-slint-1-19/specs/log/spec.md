## ADDED Requirements

### Requirement: Edit Session's time dial follows the finger
On the phone, the time picker's dial SHALL let the hand be dragged to any hour or minute, and SHALL snap a tapped minute to the nearest five.

#### Scenario: Dragging the minute hand
- **WHEN** the user opens Edit Session's time picker, switches to minutes and drags the hand from 10 to 37
- **THEN** the hand follows the finger, the minutes read 37 on lift, and OK saves that minute
- **MANUAL** on the API 35 emulator: drags on the dial run only in the Slint UI; host tests can't send them.

#### Scenario: Dragging the hour hand to an inner-ring hour (24-hour clock)
- **WHEN** with the 24-hour clock the user drags the hour hand from 7 on the outer ring to 19 on the inner ring and lifts
- **THEN** the hour reads 19 and the picker moves on to the minutes
- **MANUAL** on the API 35 emulator.

#### Scenario: Tapping a minute
- **WHEN** the user taps the dial near 37 minutes
- **THEN** the minutes read 35
- **MANUAL** on the API 35 emulator.
