## ADDED Requirements

### Requirement: A cancelled touch ends a point drag
When the system cancels a touch on the vibration editor's plot (a back swipe, the notification shade), the editor SHALL end the drag as if the finger lifted.

#### Scenario: The notification shade during a drag
- **WHEN** the user drags a point and the notification shade is pulled down
- **THEN** the drag ends and its preview stops
- **TEST** `meditate-android/src/app.rs::a_cancelled_touch_ends_the_drag`

### Requirement: The editor keeps Points within the pattern's length
The vibration editor SHALL keep Points at or below the cap for the pattern's length, when the length changes and when a pattern opens, and SHALL resample the curve once per change.

#### Scenario: A synced pattern with too many points opens
- **WHEN** a pattern stored with more points than its length allows is opened in the editor
- **THEN** Points shows the cap and the curve is resampled to it, keeping graded values on a phone without amplitude control (only the user's own change rounds there)
- **TEST** `meditate-android/src/app.rs::an_opened_pattern_keeps_the_points_cap`

#### Scenario: A typed number, then a tap on +
- **WHEN** the user types 12 into Points and taps + without leaving the field
- **THEN** Points shows 13 and the curve is resampled once, from the old count to 13
- **TEST** `meditate-android/src/app.rs::a_stepper_tap_is_one_change`
