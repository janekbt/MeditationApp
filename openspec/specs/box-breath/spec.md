# Box Breath

## Purpose
Box Breath guides breathing in four phases (in, hold, out, hold) with
an optional sound or vibration cue per phase, for a set number of
cycles or open-ended.

## Requirements

### Requirement: A Box Breath session with a set length saves that length
When a Box Breath session reaches its set length, the saved session SHALL have exactly that length, however late the ending tick arrives.

#### Scenario: The screen blanks near the end
- **WHEN** a 5-minute Box Breath session's last tick arrives 40 minutes after the start
- **THEN** the session is saved as 5 minutes
- **TEST** `meditate-core/src/session/mod.rs::a_box_breath_session_ending_late_saves_its_set_length`

### Requirement: Cues follow the breath from the first inhale to the end
With cues on, Box Breath SHALL cue the first inhale when the session starts, cue each later phase change, and give no cue for a cycle that would start at the end.

#### Scenario: The first inhale
- **WHEN** a Box Breath session with cues on starts
- **THEN** the "breathe in" cue plays at once
- **TEST** `meditate-core/src/session/mod.rs::box_breath_cues_the_first_inhale_at_the_start`

#### Scenario: The end on a cycle boundary
- **WHEN** a 4-4-4-4 session of 320 s is ticked every second through its end
- **THEN** the last tick gives the end and the end bell, and no "breathe in" cue
- **TEST** `meditate-core/src/session/mod.rs::box_breath_ends_without_cueing_another_cycle`

### Requirement: Box Breath on Linux runs while its window isn't drawn
On Linux, cues and the end of a Box Breath session SHALL happen on time while the window is minimised, on another workspace or behind a blank screen.

#### Scenario: Window minimised
- **WHEN** the window is minimised during a Box Breath session
- **THEN** the phase cues keep playing and the session ends on time
- **TEST** `meditate-gtk/src/timer/mod.rs::box_breath_ticks_on_a_timer_not_on_redraws`

### Requirement: The Duration row shows the length of the mode on screen
On Linux, the Setup page's Duration row SHALL show the session length of the mode that is selected, whenever the page is shown or reloaded.

#### Scenario: Back from Stats in Box Breath with a different Timer length
- **WHEN** Box Breath is set to 5 minutes and Timer to 10 minutes, Box Breath is selected, and the user opens Stats and comes back
- **THEN** the Duration row reads 0:05
- **TEST** `meditate-gtk/src/timer/mod.rs::the_duration_row_always_shows_the_selected_modes_length`

#### Scenario: Timer selected when the settings load
- **WHEN** Timer is selected with 10 minutes and Box Breath is set to 5 minutes, and the Setup page reloads its settings
- **THEN** the Duration row reads 0:10
- **TEST** `meditate-gtk/src/timer/mod.rs::the_duration_row_always_shows_the_selected_modes_length`

### Requirement: The counter shows the running session's length
On the phone, the Box Breath counter SHALL show the length of the running session, also after Pause, Resume or a sync that changes Setup.

#### Scenario: Setup changes during a 10-minute session
- **WHEN** a 10-minute session runs, Setup changes to 20 minutes through a sync, and the user pauses and resumes
- **THEN** the counter reads ".. / 10:00" and the session ends at 10:00
- **TEST** `meditate-android/src/app.rs::the_box_breath_counter_reads_the_running_session`

### Requirement: Android's breath dot follows the rounded square without jumps
On Android the Box Breath dot SHALL travel along the rounded square's outline, each phase ending where the next one starts.

#### Scenario: Phase boundaries and corners
- **WHEN** the dot reaches the end of In, Hold, Out and Hold
- **THEN** it stands where the next phase starts, on the outline, and halfway through a corner it lies on the corner's arc
- **TEST** `meditate-android/src/app.rs::breath_dot_path_has_no_jumps`

### Requirement: A Box Breath pattern is saved whole or not at all
Saving a Box Breath pattern SHALL store its four phase lengths and the session length together or none of them.

#### Scenario: The fourth value fails to save
- **WHEN** a new pattern is saved and storing the hold-out length fails
- **THEN** the old pattern and length are all still stored and no change goes to other devices
- **TEST** `meditate-core/src/settings_keys.rs::a_breath_pattern_that_fails_halfway_stores_nothing`

### Requirement: Changing one thing on a phase keeps the rest of it
Changing a Box Breath phase's switch, Type, sound or pattern SHALL change only that, keeping the phase's other values as stored at that moment.

#### Scenario: The volume was dragged just before the sound is picked
- **WHEN** Inhale's volume is changed and then Inhale's sound is picked from a chooser opened before
- **THEN** Inhale has the new sound and the new volume
- **TEST** `meditate-core/src/db/box_breath_phases.rs::editing_one_field_keeps_a_newer_volume`

#### Scenario: Picking a sound on the laptop right after a volume drag
- **WHEN** on the laptop the user drags Inhale's volume and opens Inhale's sound within half a second and picks one
- **THEN** reopening the phase shows the dragged volume and the picked sound
- **MANUAL** the 0.4 s save delay and the chooser need the running app

### Requirement: A change to the pattern starts from the stored one
A phase step, a new Box Breath length and "Save current setup" in Box Breath SHALL start from the pattern and length as stored at that moment, and SHALL write nothing and say "Couldn't save. Try again in a moment; if it keeps failing, free up storage." when they can't be read.

#### Scenario: A phase step after another device changed the pattern
- **WHEN** the stored pattern became 5-7-8-0 through a sync while the page still shows 4-4-4-4, and the user taps + on Inhale
- **THEN** 6-7-8-0 is stored, and the synced hold and exhale stay
- **TEST** `meditate-core/src/settings_keys.rs::a_breath_edit_starts_from_the_stored_pattern`

#### Scenario: A phase step while the pattern can't be read
- **WHEN** the stored pattern can't be read and the user taps + on a phase or sets a new length
- **THEN** nothing is stored or sent to other devices
- **TEST** `meditate-core/src/settings_keys.rs::a_breath_edit_that_cannot_read_writes_nothing`

#### Scenario: Linux steps and length changes go through the stored pattern
- **WHEN** the user steps a phase or sets a length on Linux
- **THEN** the change is made on the stored pattern, and a failed read says "Couldn't save. Try again in a moment; if it keeps failing, free up storage."
- **TEST** `meditate-gtk/src/timer/mod.rs::a_breath_change_starts_from_the_stored_pattern`

#### Scenario: A preset saved from Box Breath carries the stored pattern
- **WHEN** the user saves the current setup in Box Breath
- **THEN** the preset carries the stored pattern and length; when they can't be read, no preset is saved
- **TEST** `meditate-core/src/preset_config.rs::a_box_breath_preset_takes_the_stored_pattern`

### Requirement: Each phase stays within its limits
A phase step SHALL keep inhale and exhale between 1 and 20 seconds and both holds between 0 and 20, and a step past a limit SHALL change nothing.

#### Scenario: Stepping at a limit
- **WHEN** the user taps − on an Inhale of 1 s, − on a hold of 0 s, or + on any phase at 20 s
- **THEN** the pattern stays as it was and nothing is written
- **TEST** `meditate-core/src/breath.rs::a_step_past_a_limit_changes_nothing`

#### Scenario: The phone's buttons follow the same limits
- **WHEN** a phase on the phone is at its limit
- **THEN** its − or + button is disabled, the limits coming from the same rule
- **TEST** `meditate-android/src/app.rs::the_phase_limits_come_from_core`

### Requirement: A paused Box Breath on Linux draws nothing
On Linux, a paused Box Breath session SHALL stop redrawing its square and labels, and SHALL go on drawing from where it is when resumed.

#### Scenario: Pause, wait, resume
- **WHEN** a Box Breath session is paused, and later resumed
- **THEN** while paused no frame is drawn; after Resume the square and the phase labels move again from the paused point
- **MANUAL** on the Librem 5: pause a Box Breath session for a minute; `top` shows Meditate near 0 % CPU, and Resume moves the dot on from where it stopped (host tests show no window, so no frame clock runs there)
