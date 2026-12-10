## MODIFIED Requirements
### Requirement: The session screen uses the dark colours in both themes
While "Black Session Screen" is on, the black session screen SHALL draw its buttons, the Box Breath square and the note field in the dark scheme's colours, whatever the light or dark mode; while it is off, the session screen SHALL use the current theme's colours.

#### Scenario: Discard during a session in light mode
- **WHEN** the phone is in light mode, the switch is on and a Timer session runs
- **THEN** Pause is a light accent fill with dark text, and Discard has light red text and a red outline on the black screen
- **MANUAL** on the FP5: colours on the phone screen need a person to judge.

#### Scenario: The rule cannot quietly come back
- **WHEN** someone gives the session screen, its buttons or its note field a dark-scheme colour that does not depend on the switch, or a theme colour that ignores it
- **THEN** the build's tests fail
- **TEST** `meditate-android/src/app.rs::the_session_screen_takes_the_dark_roles`

#### Scenario: Box Breath in light mode
- **WHEN** the phone is in light mode, the switch is on and a Box Breath session runs
- **THEN** the square, its progress and the dot ring are in the light accent of the dark scheme, as in dark mode
- **MANUAL** on the FP5: colours on the phone screen need a person to judge.

#### Scenario: The note field after a pause in light mode
- **WHEN** the phone is in light mode, the switch is on and a paused or finished session shows the note field
- **THEN** the field is a dark box with light text, as in dark mode, while the note field on the Edit Session page stays light
- **MANUAL** on the FP5: colours on the phone screen need a person to judge.

#### Scenario: The switch off in light mode on the phone
- **WHEN** the phone is in light mode, the switch is off, and a Timer session and then a Box Breath session run
- **THEN** the page is light with dark text, Pause and the square in the light theme's accent, the note field light, and the system bar symbols dark
- **MANUAL** on the FP5: colours and system bars need a person to judge.

#### Scenario: The switch off on Linux
- **WHEN** the switch is off and a session starts on Linux; then it is on and the next session starts
- **THEN** the first session page is not black; the second one is
- **TEST** `meditate-gtk/src/window/mod.rs::the_session_page_is_black_only_while_set`

### Requirement: System bar symbols stay readable in both themes
The navigation bar and status bar symbols SHALL be dark over a light page and light over a dark or black page, also after the theme changes while the app is open.

#### Scenario: Three-button navigation in the light theme
- **WHEN** the phone is in light mode with three-button navigation and Meditate is opened
- **THEN** the back, home and recent buttons and the status bar clock and battery are dark on the light page
- **MANUAL** on the FP5: Android draws the system bars, so only a phone shows them.

#### Scenario: Three-button navigation in the dark theme
- **WHEN** the phone is in dark mode with three-button navigation and Meditate is opened
- **THEN** the buttons and the status bar symbols are light, as before
- **MANUAL** on the FP5: Android draws the system bars, so only a phone shows them.

#### Scenario: The theme changes while Meditate is open
- **WHEN** Meditate is open and the user switches the phone from dark to light mode in the quick settings, and back
- **THEN** each time the bar symbols switch with the page, without restarting the app
- **MANUAL** on the FP5: Android draws the system bars, so only a phone shows them.

#### Scenario: A session runs in the light theme
- **WHEN** the phone is in light mode with "Black Session Screen" on, and a session is started, then stopped and the session saved; then the same with the switch off
- **THEN** on the black session screen the bar symbols are light, and back on the timer page they are dark again; with the switch off they stay dark throughout
- **MANUAL** on the FP5: Android draws the system bars, so only a phone shows them.
