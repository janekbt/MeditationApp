## ADDED Requirements
### Requirement: A bell's Type shows the rows that play
Each bell's Type choice SHALL show the Sound and Volume rows when it includes sound and the Pattern row when it includes vibration, for the starting bell, the end bell, each Box Breath phase and the interval-bell editor.

#### Scenario: Vibration hides the sound rows (laptop)
- **WHEN** the user picks Vibration in a bell's Type
- **THEN** only the Pattern row shows; Both shows Sound, Volume and Pattern; Sound shows Sound and Volume
- **TEST** `meditate-gtk/src/timer/bell_rows.rs::a_bells_type_shows_the_rows_it_plays`

#### Scenario: Every bell block on the phone
- **WHEN** the user switches Type between Sound, Vibration and Both on the Starting Bell, the End Bell, one Box Breath phase and the interval-bell editor
- **THEN** each block shows the same rows as on the laptop, in the order Type, Sound, Volume, Pattern
- **MANUAL** on the emulator (a Slint layout has no host test): screenshots of the four blocks in each Type

### Requirement: Showing a bell's stored Type writes nothing
Setting a bell's Type rows from the stored value SHALL NOT save it again; only the user's choice is saved, once, for that bell.

#### Scenario: Setup loads, then the user picks Both (laptop)
- **WHEN** the rows show the stored Type, and then the user picks Both
- **THEN** nothing is saved while loading, and Both is saved once
- **TEST** `meditate-gtk/src/timer/bell_rows.rs::showing_a_stored_type_saves_nothing`

### Requirement: A bell's Sound and Pattern rows open from the keyboard
On the laptop, Enter or Space on a focused Sound or Pattern row of any bell block SHALL open its chooser, as a click does.

#### Scenario: Keyboard user opens an interval bell's Sound (laptop)
- **WHEN** the user tabs to a bell's Sound or Pattern row and presses Enter
- **THEN** the sound or pattern chooser opens
- **TEST** `meditate-gtk/src/timer/bell_rows.rs::enter_on_a_bells_sound_or_pattern_row_opens_it`
