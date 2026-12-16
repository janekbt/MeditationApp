## MODIFIED Requirements

### Requirement: Both apps start the same session shape
Both apps SHALL take the session's shape from core: Timer and Box Breath count down from the set length or count up with Stopwatch Mode, a Box Breath countdown ends on a full cycle, Guided counts down its Duration or up without an end with Stopwatch Mode, and a Timer or Box Breath countdown of 0 seconds or a Guided file of 0 seconds starts nothing.

#### Scenario: Each mode
- **WHEN** core builds the shape for Timer 10 min, Timer with Stopwatch Mode, Box Breath 60 s with a 16 s cycle, Box Breath with Stopwatch Mode, a 900 s Guided file counting down at its length, at 1500 s, and with Stopwatch Mode, and Timer of 0 s counting down and Guided of 0 s counting down and up
- **THEN** it gives a 600 s countdown, a stopwatch, a 64 s Box Breath countdown, a Box Breath stopwatch, a 900 s and a 1500 s guided countdown with a 900 s track, a guided stopwatch, and nothing for the three 0 s cases
- **TEST** `meditate-core/src/session/settings.rs::each_mode_builds_its_shape`

### Requirement: A ring shows how far the session is
The running page of a Timer countdown or a Guided countdown SHALL show a ring around the time that fills clockwise from the top in proportion to the elapsed part of the planned length, and stands still while paused.

#### Scenario: A quarter of a 20 minute timer has passed
- **WHEN** a 20 minute Timer countdown has run for 5 minutes
- **THEN** a quarter of the ring is filled
- **TEST** `meditate-core/src/session/mod.rs::the_ring_fills_with_the_session`

#### Scenario: Paused, the ring stands still
- **WHEN** the session is paused at 5 minutes and 3 minutes pass
- **THEN** the ring still shows 5 minutes
- **TEST** `meditate-core/src/session/mod.rs::the_ring_fills_with_the_session`

#### Scenario: Stopwatch and Box Breath have no ring
- **WHEN** a Timer stopwatch, a Guided stopwatch or a Box Breath session runs
- **THEN** there is no ring
- **TEST** `meditate-core/src/session/mod.rs::only_a_known_length_gets_a_ring`

#### Scenario: Guided gets a ring without bells
- **WHEN** a 10 minute guided track plays
- **THEN** the ring fills over the 10 minutes and holds only the start point
- **TEST** `meditate-core/src/session/mod.rs::only_a_known_length_gets_a_ring`

#### Scenario: The ring on the phone and the laptop
- **WHEN** a 30 minute Timer with bells runs on the phone and on the laptop, in portrait and in a short window
- **THEN** the ring sits around the time, the time is never cut, and the buttons stay where they were
- **MANUAL** layout on a real screen; a person checks the FP5 and the GTK window at 400 and 700 px height

### Requirement: The session's media control shows the time and progress
During a session, the media control on the phone and on Linux SHALL show the time left, or the time so far when the session has no end, the state (preparation, paused, overtime), a progress bar for a session with an end and for its preparation, and for Guided the file's name as its title, but no breath phases.

#### Scenario: A timed session runs
- **WHEN** a 20 minute Timer has run 5 minutes 12 seconds
- **THEN** the line says "14:48 left" and the bar stands at 5:12 of 20:00 and moves on by itself
- **TEST** `meditate-core/src/session/mod.rs::the_media_control_counts_down_a_timed_session`

#### Scenario: A session that counts up but has an end
- **WHEN** a 20 minute Box Breath with 4 second phases has run 5 minutes 12 seconds
- **THEN** the line says "14:48 left", the bar stands at 5:12 of 20:00, and no breath phase shows
- **TEST** `meditate-core/src/session/mod.rs::the_media_control_shows_the_time_left_when_the_app_counts_up`

#### Scenario: A stopwatch without an end
- **WHEN** a Timer stopwatch, a Box Breath without an end, and a Guided stopwatch have run 12 minutes 34 seconds
- **THEN** the line says "12:34" and there is no bar
- **TEST** `meditate-core/src/session/mod.rs::the_media_control_counts_up_without_an_end`

#### Scenario: Preparation before the session
- **WHEN** a session with 10 seconds of preparation is 5 seconds in, running and then paused
- **THEN** on Linux the line says "Preparation, 00:05 left", on the phone "Preparation", and the bar stands at 5 of 10 seconds, moving, then standing
- **TEST** `meditate-core/src/session/mod.rs::the_media_control_shows_the_preparation`

#### Scenario: A paused session
- **WHEN** a 20 minute Timer is paused at 5:12, and a stopwatch is paused at 12:34
- **THEN** the lines say "Paused, 14:48 left" with the bar standing at 5:12 of 20:00, and "Paused, 12:34" with no bar
- **TEST** `meditate-core/src/session/mod.rs::the_media_control_stands_still_while_paused`

#### Scenario: Overtime
- **WHEN** a 20 minute Timer is 2 minutes 13 seconds past its end
- **THEN** the line says "Overtime +02:13" and the bar stands full
- **TEST** `meditate-core/src/session/mod.rs::the_media_control_shows_overtime_with_a_full_bar`

#### Scenario: The phone's line counts whole minutes
- **WHEN** the phone shows 14:48 left, 12:34 so far, and 2:13 of overtime
- **THEN** the lines say "15 min left", "12 min" and "Overtime +2 min", so the line changes once a minute, and preparation says only "Preparation"
- **TEST** `meditate-android/src/app.rs::the_phone_line_counts_whole_minutes`

#### Scenario: The title names the guided file
- **WHEN** a Guided session plays "Morning breath", and later a Timer runs
- **THEN** the title is "Morning breath", then "Meditate"
- **TEST** `meditate-android/src/app.rs::the_media_control_title_names_the_guided_file`

#### Scenario: The phone shows it on the lock screen and in the shade
- **WHEN** the maintainer runs each state on the Fairphone in German, and in Russian at phone width
- **THEN** the line and the bar show as in the scenarios above, the line slides in anew at most once a minute, title and line are readable over a smaller, paler lotus in the middle, the bar moves without the app in front and stands while paused and in overtime, can't be dragged, and the buttons, accent and pinned place stay as before, also after 11 minutes paused and 11 minutes in overtime
- **MANUAL** on the FP5: the system draws the media control.

### Requirement: Auto-Finish saves a countdown when the time is up
When Auto-Finish is on for a mode, a countdown in that mode SHALL, at its end, ring the end bell, save the session with its planned length and the Setup label, return to Setup and show "Session saved" with Undo.

#### Scenario: A Timer countdown ends by itself
- **WHEN** Auto-Finish is on and a 10-minute Timer countdown reaches 0
- **THEN** the end bell rings and a 10-minute session is saved with any note typed during a pause, with no overtime
- **TEST** `meditate-core/src/session/mod.rs::a_countdown_with_auto_finish_ends_at_its_length`

#### Scenario: A guided file ends by itself
- **WHEN** Auto-Finish is on for Guided at the file's length and the file plays to its end, or its length is reached first
- **THEN** a session of the file's stored length is saved, with no overtime (with a longer Duration, at that Duration)
- **TEST** `meditate-core/src/session/mod.rs::a_guided_file_with_auto_finish_ends_at_its_length`

#### Scenario: A Box Breath countdown ends by itself
- **WHEN** Auto-Finish is on for Box Breath and its countdown ends
- **THEN** the session is saved at once, without the Save and Discard buttons
- **TEST** `meditate-core/src/session/mod.rs::a_box_breath_countdown_with_auto_finish_saves_by_itself`

#### Scenario: Off, nothing changes
- **WHEN** Auto-Finish is off and a countdown reaches 0
- **THEN** it goes into overtime as before
- **TEST** `meditate-core/src/session/mod.rs::tick_running_countdown_at_target_enters_overtime`

#### Scenario: Remembered per mode, only for countdowns
- **WHEN** Auto-Finish is turned on for Timer
- **THEN** Guided and Box Breath keep their own value, the switch survives a restart, and it is greyed out (not hidden) while the mode is set to stopwatch
- **TEST** `meditate-core/src/settings_keys.rs::auto_finish_is_remembered_per_mode`

#### Scenario: Undo on the laptop
- **WHEN** a session was auto-saved on the laptop and the user taps Undo on "Session saved", with the Log already open
- **THEN** the session is gone from the open Log at once, and from Stats, like the recovery Undo
- **TEST** `meditate-gtk/src/timer/imp.rs::an_auto_finished_session_is_saved_with_undo`

#### Scenario: Undo on the phone
- **WHEN** a session was auto-saved on the phone and the user taps Undo on "Session saved"
- **THEN** the session is deleted from the Log, Stats and the streak line
- **TEST** `meditate-android/src/app.rs::an_auto_finished_session_is_saved_with_undo`

#### Scenario: The automatic save lets the end bell ring on the laptop
- **WHEN** Auto-Finish saves a session on the laptop
- **THEN** the end bell and its vibration play to their end; only a Save the user taps silences what rings
- **TEST** `meditate-gtk/src/timer/imp.rs::an_auto_save_lets_the_end_bell_ring`

#### Scenario: The automatic save lets the end bell ring on the phone
- **WHEN** Auto-Finish saves a session on the phone
- **THEN** the end bell and its vibration play to their end
- **TEST** `meditate-android/src/app.rs::an_auto_save_lets_the_end_bell_ring`

#### Scenario: The time runs out while Discard asks, on the laptop
- **WHEN** "Discard Session?" is open and Auto-Finish ends the session
- **THEN** the question closes and "Session saved" with Undo shows, so Undo removes it
- **TEST** `meditate-gtk/src/timer/imp.rs::a_discard_question_closes_when_the_session_saves_itself`

#### Scenario: The time runs out while Discard asks, on the phone
- **WHEN** the discard question is open and Auto-Finish ends the session
- **THEN** the question closes and "Session saved" with Undo shows
- **TEST** `meditate-android/src/app.rs::a_discard_question_closes_when_the_session_saves_itself`

#### Scenario: Saved while the laptop window is not focused
- **WHEN** Auto-Finish saves while the window is not focused
- **THEN** no "Session saved" notice is left waiting; the session is in the Log, where it can be deleted
- **TEST** `meditate-gtk/src/timer/imp.rs::an_auto_finished_session_is_saved_with_undo`

#### Scenario: Saved while the phone app is in the background
- **WHEN** Auto-Finish saves while the app is in the background
- **THEN** no "Session saved" notice is left waiting; the session is in the Log, where it can be deleted
- **TEST** `meditate-android/src/app.rs::an_auto_finished_session_is_saved_with_undo`

#### Scenario: An auto-save that fails
- **WHEN** the automatic save fails
- **THEN** the failure is shown and the running page stays with [Save][Discard] and the note, so nothing is lost
- **TEST** `meditate-android/src/app.rs::an_auto_finished_session_is_saved_with_undo`

#### Scenario: Auto-Finish with the phone in the pocket
- **WHEN** Auto-Finish is on, the phone screen is off and a countdown ends
- **THEN** the end bell rings, and on unlocking, Setup shows and the session is in the Log
- **MANUAL** the background service and screen-off timing need the phone
