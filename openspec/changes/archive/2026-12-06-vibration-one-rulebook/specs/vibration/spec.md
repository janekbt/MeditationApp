## ADDED Requirements
### Requirement: A pattern's length is kept to the tenth in both apps
Both apps SHALL store a pattern's length on the 0.1 s step the editor shows, so opening and saving it on either app keeps it.

#### Scenario: A copy of bundled Pulse, shorter than the field's shortest
- **WHEN** the user opens a copy of Pulse (0.4 s) and saves it without touching Duration
- **THEN** Duration shows 0.4 s and the copy keeps 0.4 s, on either app
- **TEST** `meditate-core/src/vibration.rs::a_stored_pattern_opens_within_the_editor`

#### Scenario: A typed length between tenths on Linux
- **WHEN** the user types 1.45 s into Duration and presses Enter
- **THEN** the field shows a tenth, and that is the length the axis, Points, Preview and Save use
- **TEST** `meditate-gtk/src/vibration_editor.rs::the_duration_field_shows_the_stored_length`

#### Scenario: An imported 15 s pattern, then a change of Duration
- **WHEN** a pattern stored as 15 s is opened (Duration shows 15.0 s) and the user steps Duration down once
- **THEN** Duration comes back within the editor's limits, 10.0 s, and Save stores 10 s, on either app
- **TEST** `meditate-gtk/src/vibration_editor.rs::opening_a_pattern_keeps_its_points`

#### Scenario: An older 1.55 s pattern edited on the phone
- **WHEN** a pattern stored as 1550 ms before this change is opened in the phone's editor
- **THEN** Duration shows 1.6 s, and Save stores 1.6 s (a change) instead of cutting it to 1.5 s
- **TEST** `meditate-android/src/app.rs::the_duration_limits_come_from_core`

## MODIFIED Requirements
### Requirement: The editor keeps Points within the pattern's length
The vibration editor SHALL open a pattern with its stored points, and SHALL keep Points between the fewest it offers and the cap for the length once the user changes the length or Points, resampling the curve once per change.

#### Scenario: A synced pattern with too many points opens
- **WHEN** a pattern stored as 1.0 s with 24 points (a sync, an import) is opened and saved untouched, on either app
- **THEN** Points shows 24, the curve keeps its 24 points unrounded, and Save stores 24
- **TEST** `meditate-gtk/src/vibration_editor.rs::opening_a_pattern_keeps_its_points`

#### Scenario: The same pattern after a change
- **WHEN** the user then steps Points or Duration
- **THEN** Points comes back within the cap for the length (10 for 1.0 s) and the curve is resampled to it, on either app
- **TEST** `meditate-android/src/app.rs::an_opened_pattern_keeps_its_points`

#### Scenario: A pattern with fewer points than the editor offers
- **WHEN** a pattern stored with two points is opened
- **THEN** Points shows 2 until the user changes the length or Points
- **TEST** `meditate-core/src/vibration.rs::a_stored_pattern_opens_within_the_editor`

#### Scenario: A typed number, then a tap on +
- **WHEN** the user types 12 into Points and taps + without leaving the field
- **THEN** Points shows 13 and the curve is resampled once, from the old count to 13
- **TEST** `meditate-android/src/app.rs::a_stepper_tap_is_one_change`
