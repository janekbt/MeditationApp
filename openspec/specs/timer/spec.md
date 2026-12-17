# Timer

## Purpose
The timer runs a meditation session: an optional preparation time,
then a countdown or a stopwatch, then overtime or, with Auto-Finish,
an automatic save. The running page itself saves or discards the
session. It keeps true time across a blank screen, a late tick and
system suspend.

## Requirements

### Requirement: The countdown after preparation keeps its real start
When preparation time ends, the countdown SHALL start at the moment preparation ended, even if the tick that notices it comes late.

#### Scenario: Suspend during preparation
- **WHEN** a 10-minute countdown with 30 s preparation is suspended 5 s in and woken 20 minutes later
- **THEN** the next tick ends the countdown and enters overtime, as it would without preparation
- **TEST** `meditate-core/src/session/mod.rs::a_late_tick_at_the_end_of_prep_keeps_the_countdown_on_time`

#### Scenario: A tick slightly late at the end of preparation
- **WHEN** the tick that ends a 30 s preparation arrives at 30.8 s
- **THEN** the countdown has already run 0.8 s
- **TEST** `meditate-core/src/session/mod.rs::a_slightly_late_prep_tick_loses_no_countdown_time`

### Requirement: A countdown skipped by a suspend rings only the end bell
When the device wakes from a suspend during preparation after the countdown would have ended, the session SHALL ring only the end bell, not the starting bell as well.

#### Scenario: Lid closed during preparation, opened after the end
- **WHEN** a 10-minute countdown with 30 s preparation is suspended 5 s in and woken 20 minutes later
- **THEN** no starting bell rings, and the end bell rings once
- **TEST** `meditate-core/src/session/mod.rs::a_suspend_past_the_end_during_prep_rings_only_the_end_bell`

#### Scenario: An interval bell due by then
- **WHEN** a 1-minute countdown with 30 s preparation and a 1-minute interval bell is suspended 5 s in and woken 3 minutes later
- **THEN** the end bell rings once and no interval bell rings with it
- **TEST** `meditate-core/src/session/mod.rs::a_suspend_past_the_end_during_prep_rings_no_interval_bell`

### Requirement: A running session keeps the device awake, a paused one doesn't
While a session runs on Linux, the app SHALL block automatic suspend, whether or not "Keep screen awake" is on; the screen itself stays on only with that setting. While a session is paused, on Linux and Android, the app SHALL NOT keep the device or its screen awake, except the phone's processor while Void-Controls is on, and SHALL take that back on resume. If the system refuses the block, the app SHALL say so.

#### Scenario: Automatic suspend during a session
- **WHEN** a session runs and the computer's automatic-suspend time passes
- **THEN** the computer stays awake and the bells ring on time
- **TEST** `meditate-gtk/src/timer/mod.rs::a_running_session_blocks_suspend`

#### Scenario: A forgotten pause on Linux
- **WHEN** a session is paused and left
- **THEN** the computer can suspend and blank its screen as usual, and resuming blocks suspend again
- **TEST** `meditate-gtk/src/timer/mod.rs::a_paused_session_lets_the_computer_suspend`

#### Scenario: A forgotten pause on Android
- **WHEN** a session is paused and left with Void-Controls off
- **THEN** the phone releases its wake lock and the screen-on hold, and resuming takes them back
- **TEST** `meditate-android/src/app.rs::a_paused_session_lets_the_phone_sleep`

#### Scenario: A pause on Android with Void-Controls on
- **WHEN** a session is paused with Void-Controls on, and the switch is then turned off during the pause
- **THEN** the screen-on hold is released but the processor stays awake; once the switch is off it may sleep
- **TEST** `meditate-android/src/app.rs::a_void_controls_pause_keeps_the_processor_awake`

#### Scenario: The system refuses the block
- **WHEN** a session starts and GNOME or the portal refuses to block suspend
- **THEN** a message says "Couldn't keep the computer awake for the bells. Turn off automatic suspend while you meditate."
- **TEST** `meditate-gtk/src/timer/mod.rs::a_refused_suspend_block_tells_the_user`

### Requirement: Esc pauses only a session that can pause
On Linux, Esc on the running page SHALL pause the session only during preparation or the running countdown or stopwatch, and SHALL do nothing in overtime, while paused or after the session ended.

#### Scenario: Esc in overtime
- **WHEN** a countdown has passed its end and the user presses Esc
- **THEN** nothing changes: the overtime keeps counting, and Save, Add and Discard still work
- **TEST** `meditate-gtk/src/timer/mod.rs::escape_pauses_only_where_the_pause_button_would`

#### Scenario: Esc while paused
- **WHEN** a paused session's page is showing and the user presses Esc
- **THEN** the session stays paused and the button still reads "Resume"
- **TEST** `meditate-gtk/src/timer/mod.rs::escape_pauses_only_where_the_pause_button_would`

#### Scenario: Esc during a running countdown
- **WHEN** a countdown is running and the user presses Esc
- **THEN** the session pauses and the button reads "Resume", as before
- **MANUAL** press Esc during a running Timer session on the laptop; a keyboard event on a live window can't run in the test suite

### Requirement: The streak line follows saved sessions on the phone
After a session is saved, edited or brought back with Undo on the phone, the Timer page's streak line and Stats SHALL include it.

#### Scenario: First session of the day
- **WHEN** the streak line says "No streak" and the user saves today's first session
- **THEN** the streak line shows the new streak without opening Stats
- **TEST** `meditate-android/src/app.rs::saving_or_undoing_a_session_refreshes_the_streak`

#### Scenario: Recovery Undo
- **WHEN** a recovered session is undone
- **THEN** the streak line and Stats no longer count it
- **TEST** `meditate-android/src/app.rs::saving_or_undoing_a_session_refreshes_the_streak`

### Requirement: A setting that could not be saved springs back
When a Timer page setting fails to save, the app SHALL show "Couldn't save. Try again in a moment; if it keeps failing, free up storage." and show the saved value again on that page.

#### Scenario: Laptop, a switch flipped while the database is locked
- **WHEN** on the laptop a Timer page switch, pick, length or volume is changed and saving it fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows and the page shows the value that is saved
- **TEST** `meditate-gtk/src/timer/imp.rs::a_failed_setting_says_so_and_springs_back`

#### Scenario: Laptop, no Timer page write drops its result
- **WHEN** any Timer page setting is written on the laptop
- **THEN** its result reaches the failure message, none is thrown away or only logged
- **TEST** `meditate-gtk/src/db/mod.rs::no_write_result_is_dropped`

#### Scenario: Phone, a setting changed while the database is locked
- **WHEN** on the phone a Timer page switch, pick, length, volume, a preset star or the accent colour is changed and saving it fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows and the page shows the value that is saved
- **TEST** `meditate-android/src/app.rs::a_failed_setting_says_so_and_springs_back`

#### Scenario: Laptop, a preset that fails halfway saves nothing of it
- **WHEN** applying a preset, or its Undo, fails partway
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows, no Undo, nothing of the preset is saved, and nothing is written a second time
- **TEST** `meditate-gtk/src/timer/imp.rs::a_failed_preset_apply_is_not_written_twice`

#### Scenario: Phone, a preset that fails halfway saves nothing of it
- **WHEN** on the phone applying a preset, or its Undo, fails partway
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows, no Undo, nothing of the preset is saved, and nothing is written a second time
- **TEST** `meditate-android/src/app.rs::a_failed_preset_apply_is_not_written_twice`

#### Scenario: A real failure on each device
- **WHEN** a sync lock is held on the database (BEGIN EXCLUSIVE from sqlite3) and a bell switch is flipped
- **THEN** after about 8 s "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows and the switch flips back
- **MANUAL** needs a locked database on a real install; neither app's UI runs on the test host

### Requirement: Row texts never push a control off screen
On the phone, a row's title and subtitle SHALL wrap so the switch or button beside them stays on screen at 360 dp in every language.

#### Scenario: Keep Screen Awake in German at 360 dp
- **WHEN** Setup is shown in German, French or Russian on a 360 dp wide screen
- **THEN** the Keep Screen Awake and Cues during phases switches are fully visible and their texts show in full
- **MANUAL** layout on a phone

#### Scenario: A preset with a long subtitle
- **WHEN** a preset whose subtitle is longer than one line is listed in the preset chooser
- **THEN** its delete button is fully visible and the subtitle shows in full
- **MANUAL** layout on a phone

### Requirement: The running page ends every session
The running page SHALL offer the end of a session itself, with no second screen, with Discard always on its own line under the main buttons: Pause and Save while running; Pause during preparation; Resume and Save with the note when paused; Resume when paused during preparation; Save and Add with the note when the time ran out; Save with the note when a session ended unsaved.

#### Scenario: The buttons follow the session
- **WHEN** a session is preparing, running, paused, paused during preparation, in overtime, or has ended (Box Breath countdown, or a save that failed)
- **THEN** the row shows [Pause]; [Pause][Save]; [Resume][Save] + note; [Resume]; [Save][Add] + note; [Save] + note, in that order, and Discard sits under the row in every one of them
- **TEST** `meditate-core/src/session/mod.rs::the_end_buttons_follow_the_session`

#### Scenario: Nothing moves when the session pauses, on the laptop
- **WHEN** a running session is paused on the laptop and the note appears, in a tall or a short window
- **THEN** the time, the row and Discard stay where they were, the note comes in below them, and a short window scrolls to it
- **TEST** `meditate-gtk/src/window/imp.rs::the_session_buttons_keep_their_place`

#### Scenario: Nothing moves when the session pauses, on the phone
- **WHEN** a running session is paused on the phone and the note appears
- **THEN** the time, the row and Discard stay where they were, and the note comes in below them
- **TEST** `meditate-android/src/app.rs::the_session_buttons_keep_their_place`

#### Scenario: Save while paused keeps the time so far
- **WHEN** a 20-minute countdown is paused after 7 minutes and the user taps Save
- **THEN** a 7-minute session is saved with the note and the Setup label, and Setup shows again
- **TEST** `meditate-core/src/session/mod.rs::save_while_paused_keeps_the_time_so_far`

#### Scenario: Save joins Pause when preparation ends, on the laptop
- **WHEN** a Timer with 10 seconds of preparation runs past its preparation on the laptop
- **THEN** the row changes from [Pause] to [Pause][Save] without a pause in between
- **TEST** `meditate-gtk/src/timer/mod.rs::save_joins_pause_when_preparation_ends`

#### Scenario: Save while running keeps the time so far
- **WHEN** a 20-minute countdown has run 8 minutes with a 1-minute pause and the user taps Save without pausing
- **THEN** a 7-minute session is saved with the note written in an earlier pause, if any, and Setup shows again
- **TEST** `meditate-android/src/app.rs::save_while_running_keeps_the_time_so_far`

#### Scenario: Save after the time ran out keeps the planned length
- **WHEN** a 20-minute countdown has run 3 minutes into overtime and the user taps Save
- **THEN** a 20-minute session is saved with the note
- **TEST** `meditate-core/src/session/mod.rs::finish_overtime_returns_target_secs`

#### Scenario: Add after the time ran out keeps the overtime
- **WHEN** a 20-minute countdown has run 3 minutes into overtime and the user taps Add
- **THEN** a 23-minute session is saved with the note
- **TEST** `meditate-core/src/session/mod.rs::add_overtime_and_finish_returns_running_plus_overtime`

#### Scenario: The Add button says that it saves, on the laptop
- **WHEN** a countdown is 3 minutes into overtime on the laptop
- **THEN** the button reads "+ 03:00 and Save", on two lines where one doesn't fit
- **TEST** `meditate-gtk/src/timer/imp.rs::the_add_button_says_that_it_saves`

#### Scenario: The Add button says that it saves, on the phone
- **WHEN** a countdown is 3 minutes into overtime on the phone
- **THEN** the button reads "+ 03:00 and Save", on two lines where one doesn't fit, never cut off
- **TEST** `meditate-android/src/app.rs::the_add_button_says_that_it_saves`

#### Scenario: Discard ends without saving
- **WHEN** a running or paused session with no note is discarded
- **THEN** nothing is saved, the recovery snapshot is cleared and Setup shows again
- **TEST** `meditate-android/src/app.rs::discard_returns_to_idle_without_saving`

#### Scenario: Discard with a note asks first
- **WHEN** a note was typed during a pause and the user taps Discard, while paused or after resuming
- **THEN** "Discard Session?" asks first; Cancel leaves the session as it was, still running if it was running and a ringing bell still ringing
- **TEST** `meditate-android/src/app.rs::discarding_a_note_and_deleting_a_bell_ask_first`

#### Scenario: Linux has no Done page
- **WHEN** a session ends on the laptop by any button
- **THEN** it is saved or discarded from the running page; no Done page, no label pick
- **TEST** `meditate-gtk/src/timer/mod.rs::the_running_page_is_the_only_end_screen`

#### Scenario: The phone has no Done page
- **WHEN** a session ends on the phone by any button
- **THEN** it is saved or discarded from the running page; no Done page, no label pick
- **TEST** `meditate-android/src/app.rs::the_running_page_is_the_only_end_screen`

#### Scenario: A failed save keeps the running page
- **WHEN** Save fails, on either device
- **THEN** the failure is shown and the running page stays with its note, so Save can be tapped again
- **TEST** `meditate-android/src/app.rs::a_failed_save_keeps_the_session_and_says_so`

#### Scenario: Space never saves on Linux
- **WHEN** Space is pressed in overtime or after a session ended
- **THEN** nothing happens; Space only pauses and resumes
- **TEST** `meditate-gtk/src/timer/mod.rs::space_never_ends_a_session`

#### Scenario: A failed save keeps the running page on Linux
- **WHEN** Save fails on the laptop
- **THEN** the failure toast shows and the running page stays with its note
- **TEST** `meditate-gtk/src/timer/mod.rs::only_a_successful_save_leaves_the_running_page`

#### Scenario: How it looks
- **WHEN** a session is paused, then resumed, then runs into overtime, on the phone at 360 dp and on the laptop, in German, in Timer and Box Breath
- **THEN** Discard never changes its place, the time and the buttons don't jump when the note appears or goes, "+ 03:00 und speichern" fits, nothing is cut off, and the note keeps its text across Resume and is hidden while running
- **MANUAL** layout and the soft keyboard over the note need a real screen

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

### Requirement: A running session survives a display change
On the phone, a change of font size, bold text, screen size or keyboard during a session SHALL NOT end the session, and an app start SHALL stop any notification, track or bell left over from a session that is gone.

#### Scenario: Changing the font size during a session
- **WHEN** the user changes the system font size while a session runs
- **THEN** the session keeps running with its time
- **TEST** `meditate-android/src/app.rs::configuration_changes_keep_the_session`

#### Scenario: The screen restarts with a session's service still running
- **WHEN** the app's screen starts while a foreground service, guided track or bell from an earlier screen is still running, as after a language change mid-session
- **THEN** they are stopped, and no notification stays
- **TEST** `meditate-android/src/app.rs::startup_stops_what_an_old_screen_left_running`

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

### Requirement: Each bell is a bead on the ring
The ring SHALL show each bell of the session as a bead at its time, small for a repeating bell and larger for a one-off bell, filled in the accent once it rang and hollow before, outlined in the faint colour of the ring's track.

#### Scenario: A one-off bell before and after it rings
- **WHEN** a 30 minute Timer has a bell 3 minutes from the start and 2 minutes before the end, and 10 minutes have passed
- **THEN** there is a large filled bead at 3 minutes and a large hollow bead at 28 minutes
- **TEST** `meditate-core/src/session/mod.rs::one_off_bells_are_large_beads`

#### Scenario: A one-off bell slept through stays hollow
- **WHEN** a 30 minute Timer has a bell 2 minutes before the end and the device sleeps from 27:00 to 31:00
- **THEN** in overtime its bead is still hollow, because it never rang
- **TEST** `meditate-core/src/session/mod.rs::a_one_off_bell_slept_through_stays_hollow`

#### Scenario: A repeating bell lists every ring that fits
- **WHEN** a 30 minute Timer has a bell every 5 minutes without spread, and 12 minutes have passed
- **THEN** small beads sit at 5, 10, 15, 20 and 25 minutes, the first two filled
- **AND** the counter reads "2 of 5" and, once the last has rung, "5 of 5": no bead and no count for 30:00, where it would not ring
- **TEST** `meditate-core/src/session/mod.rs::repeating_bells_are_small_beads`

#### Scenario: A bell with growing gaps
- **WHEN** a 30 minute Timer has a bell every 5 minutes growing by 1 minute
- **THEN** beads sit at 5, 11, 18 and 26 minutes
- **TEST** `meditate-core/src/session/mod.rs::repeating_bells_are_small_beads`

#### Scenario: A bell skipped by a suspend
- **WHEN** a 30 minute Timer has a bell every 5 minutes without spread and the device sleeps from 4:00 to 12:00
- **THEN** the bell rings once at 12:00: its 10 minute bead rides to 12:00 and is filled, its 5 minute bead stays hollow because it never rang, and the counter reads "1 of 5"
- **TEST** `meditate-core/src/session/mod.rs::repeating_bells_are_small_beads`

#### Scenario: Beads before they ring
- **WHEN** a Timer with a bell every 5 minutes runs, with the accent Rose on the phone and the laptop's accent set to purple
- **THEN** the beads that have not rung yet and the start point before the session starts are outlined in the faint accent of the ring's track, not grey or white
- **MANUAL** on the FP5 and the laptop: colours on the running page need a person to see them.

### Requirement: A random bell waits at its earliest time and stays where it rang
A repeating bell with random spread SHALL show each bead hollow at the earliest time its ring can come, ride a bead along the front of the fill once the fill's step reached its time, until it rings, and keep it where it rang.

#### Scenario: The bell rings late
- **WHEN** a 30 minute Timer has a bell every 5 minutes give or take 1 minute, which rings first at 5:40
- **THEN** at 3:00 its beads are hollow at 4, 9, 14, 19, 24 and 29 minutes; at 5:20 the first is hollow on the fill's step at 5:20; after the ring it is filled at 5:40 and the next is still at 9:00
- **TEST** `meditate-core/src/session/mod.rs::a_random_bell_rides_the_fill_until_it_rings`

#### Scenario: The bell rings early
- **WHEN** the same bell rings first at 4:30
- **THEN** at 4:15 its first bead is hollow on the fill's step at 4:15; after the ring it is filled at 4:30 and the next is still at 9:00
- **TEST** `meditate-core/src/session/mod.rs::a_random_bell_rides_the_fill_until_it_rings`

### Requirement: The bells are counted under the time
The running page SHALL show one counter under the time for all the session's bells, the starting and end bells included, as "rung of total" in a countdown and as the plain number in the Timer stopwatch, and none when no bell rings between the starting and the end bell.

#### Scenario: Every bell of a countdown, starting and end bell included
- **WHEN** a 30 minute Timer has a starting bell, a bell 3 minutes in, a bell every 5 minutes and an end bell
- **THEN** the counter reads "1 of 8" once the starting bell rang, "0 of 8" before it during preparation, "4 of 8" at 12 minutes, and "8" once the end bell rang
- **TEST** `meditate-core/src/session/mod.rs::the_counter_counts_every_bell`

#### Scenario: Two repeating bells share the counter
- **WHEN** a 30 minute Timer has a bell every 7 minutes and one every 5 minutes, and 12 minutes have passed
- **THEN** the counter reads "3 of 9"
- **TEST** `meditate-core/src/session/mod.rs::the_counter_counts_every_bell`

#### Scenario: Only a starting and an end bell
- **WHEN** a Timer has a starting and an end bell and no bell between them
- **THEN** no counter shows
- **TEST** `meditate-core/src/session/mod.rs::the_counter_counts_every_bell`

#### Scenario: One-off bells count too
- **WHEN** a 30 minute Timer has bells 3 minutes in and 2 minutes before the end, and 10 minutes have passed
- **THEN** the counter reads "1 of 2"
- **TEST** `meditate-core/src/session/mod.rs::one_off_bells_are_large_beads`

#### Scenario: Stopwatch counts without a total
- **WHEN** a Timer stopwatch with a starting bell and a bell every 5 minutes has run 12 minutes
- **THEN** the counter reads "3" and there is no ring
- **TEST** `meditate-core/src/session/mod.rs::the_stopwatch_counts_without_a_total`

#### Scenario: The counter text in every language
- **WHEN** the app runs in any of its nine languages
- **THEN** the counter reads "2 of 5" in that language, in both apps
- **TEST** `meditate-android/src/app.rs::ui_text_is_translated_whole`

### Requirement: Preparation fills a small ring at the start point
During the preparation before the starting bell, the page SHALL show the ring empty, its beads hollow, with a small ring around the start point that fills over the preparation time.

#### Scenario: Halfway through a 10 second preparation
- **WHEN** a Timer with 10 seconds of preparation is 5 seconds in
- **THEN** the small ring is half filled, the big ring is empty, and the start point is hollow
- **AND** after the starting bell the small ring is gone and the start point is filled
- **TEST** `meditate-core/src/session/mod.rs::preparation_fills_the_small_ring`

### Requirement: Overtime shows a full ring
Once a countdown passes its end, the ring SHALL be full with every rung bead filled, and the counter SHALL show only its number, still counting the bells that ring in overtime.

#### Scenario: A bell rings on in overtime
- **WHEN** a 30 minute Timer with a bell every 5 minutes give or take 1 has rung six times and passes the end
- **THEN** the ring is full and the counter reads "6"
- **AND** when it rings again in overtime the counter reads "7"
- **TEST** `meditate-core/src/session/mod.rs::overtime_shows_a_full_ring`

### Requirement: The phone's session notification controls the session
On the phone, the running session's media control SHALL offer the session page's buttons plus Discard, act like them, follow the headphones' play/pause button, and show the app's accent colour with the white lotus.

#### Scenario: The buttons follow the session page in every state
- **WHEN** a session is running, preparing, paused, paused in preparation, or in overtime
- **THEN** the media control offers Pause, Save and Discard; Pause and Discard; Resume, Save and Discard; Resume and Discard; Save, Add and Discard
- **TEST** `meditate-android/src/app.rs::the_notification_offers_the_session_buttons`

#### Scenario: A button in the notification does what the app's button does
- **WHEN** the user taps Pause, Resume, Save or Add in the media control
- **THEN** the session behaves as after the same tap in the app: a guided track pauses and resumes with it, a paused phone may sleep, Save and Add save with the note
- **TEST** `meditate-android/src/app.rs::a_notification_tap_goes_through_the_session_buttons`

#### Scenario: Discard from the notification with and without a note
- **WHEN** the user taps Discard in the media control, once with an empty note and once after writing a note
- **THEN** without a note the session is discarded at once; once a note is written, Discard is no longer offered there
- **TEST** `meditate-android/src/app.rs::discard_from_the_notification_spares_a_note`

#### Scenario: The headphones' button pauses and resumes, but not in overtime
- **WHEN** the user presses play/pause on the headphones while running, while paused, and in overtime
- **THEN** the session pauses, resumes, and in overtime nothing changes
- **TEST** `meditate-android/src/app.rs::the_headphone_button_toggles_the_pause`

#### Scenario: The media control shows the accent colour and the lotus
- **WHEN** a session runs with the accent set to System, then to Rose, on the lock screen and in the notification shade
- **THEN** the media control's background follows the accent, the white lotus shows on it sharply with the accent showing between its petals and as the small symbol, and the play or pause symbol matches the session
- **MANUAL** on the FP5: the system draws the media control, so only a phone shows it.

### Requirement: The media control's buttons use the app's own symbols
On the phone, every button of the session's media control SHALL show the symbol the app itself uses: Pause and Resume as the app's pause and play, Save as a check mark, Add as the app's plus, Discard as an X.

#### Scenario: A paused session and overtime in the media control
- **WHEN** a session is paused, and later another one runs into overtime, with the media control opened on the lock screen
- **THEN** paused shows the app's play symbol, a check mark and an X; overtime shows a check mark, the app's plus and an X; while running it shows the app's pause symbol
- **MANUAL** on the FP5: the system draws the media control, so only a phone shows it.

#### Scenario: A later edit brings back a system symbol or another drawing
- **WHEN** any media control button's symbol is changed to a system symbol or a drawing other than the app's
- **THEN** the build's tests fail
- **TEST** `meditate-android/src/app.rs::the_media_buttons_show_the_apps_own_symbols`

### Requirement: The "Meditation complete" notification shows the lotus
On the phone, the notification that a session reached its end in the background SHALL show the lotus as its symbol in the status bar, like the running session.

#### Scenario: A session ends while the app is in the background
- **WHEN** a timed session reaches its end while another app is open
- **THEN** the status bar and the notification show the lotus, not a play triangle
- **MANUAL** on the FP5: the system draws the status bar.

#### Scenario: A later edit brings back a system symbol
- **WHEN** the notification's symbol is changed to one of Android's
- **THEN** the build's tests fail
- **TEST** `meditate-android/src/app.rs::the_complete_notification_shows_the_lotus`

### Requirement: The phone shows the streak in an accent pill
On the phone, the streak above the timer SHALL sit in a pill like the laptop's: a light tint of the accent behind bold capitals in the accent colour.

#### Scenario: A streak with Rose and with System
- **WHEN** the Timer page shows a streak, once with the accent Rose and once with System, in light and dark mode
- **THEN** the streak reads in capitals, in the accent colour, on a light accent-tinted pill that hugs the text
- **MANUAL** on the FP5: colours and the pill's shape need a render.

#### Scenario: Before the streak is known
- **WHEN** the app starts and the streak has not been read yet
- **THEN** no empty pill shows above the timer
- **MANUAL** on the FP5: the first frames after start need a device.

### Requirement: The ring moves smoothly
The session ring and the preparation ring SHALL move one device pixel at a time, as smoothly as the screen can show, and the app SHALL wake up for the ring only when it reaches its next pixel: core counts one step per device pixel of each ring's circumference and says how long it is until the next step; between two steps the app neither draws the ring nor looks at it.

#### Scenario: The ring wakes at its next pixel
- **WHEN** a 10 minute Timer runs with a ring of 1600 device pixels and 10 seconds of preparation with a small ring of 200 pixels
- **THEN** 4 s into the preparation the next wake is in 50 ms; at 10 s, before the tick moves the session on, it is when the session's first step is due (375 ms), and none once a late tick let that pass too; a full ring waits for its tick without a wake; 1 s into the session (11 s in all) it is in 125 ms; with a ring of 1606 pixels every wake lands on a new step (rounded up to whole milliseconds, never 0); a 1 s preparation wakes no faster than every 16 ms; paused, overtime, stopped and in a stopwatch there is none
- **TEST** `meditate-core/src/session/mod.rs::the_ring_wakes_at_its_next_pixel`

#### Scenario: A sharper screen gets more steps
- **WHEN** the same 10 minute Timer is 1 s into the session, once with a ring of 1600 device pixels and once with 3200
- **THEN** the ring is filled to 2/1600 and to 5/3200 of its length
- **TEST** `meditate-core/src/session/mod.rs::the_ring_has_a_step_per_pixel`

#### Scenario: Each screen measures its ring
- **WHEN** the laptop's 300 px ring is drawn at a scale of 1, 1.5 and 2, and the phone's ring is 320 px wide at a scale factor of 2.625 and 220 px at 2
- **THEN** the laptop's ring has about 804, 1206 and 1608 device pixels and its preparation ring about 113, 170 and 226; the phone's about 2276 and 1106, its preparation ring about 297 and 226
- **TEST** `meditate-core/src/session/mod.rs::the_ring_counts_its_pixels`

#### Scenario: The phone draws the ring core measures
- **WHEN** the phone's ring is drawn
- **THEN** its track sits core's 22 px inside the ring and its preparation ring has core's 18 px radius, and the app counts its pixels from the ring's own width and the screen's scale factor
- **TEST** `meditate-android/src/app.rs::the_ring_counts_its_pixels`

#### Scenario: The laptop sleeps between steps
- **WHEN** a Timer countdown runs on the laptop
- **THEN** a step due before the next quarter-second look wakes the ring on a timer set to core's next step (later steps that look catches), never on the frame clock; no wake before the page shows, and none once it is hidden
- **TEST** `meditate-gtk/src/window/imp.rs::the_ring_sleeps_between_its_steps`

#### Scenario: The phone sleeps between steps
- **WHEN** a Timer countdown runs on the phone
- **THEN** a step due before the next 200 ms tick wakes a one-shot timer set to core's next step that updates only the ring (later steps the tick catches), none while the app is in the background, and the ring, its preparation ring and its beads have no animation
- **TEST** `meditate-android/src/app.rs::the_ring_sleeps_between_its_steps`

#### Scenario: Less work on the Librem 5
- **WHEN** a 10 minute Timer runs on the Librem 5
- **THEN** the frame clock runs only for the frames that draw (`GDK_DEBUG=frames`), and the app takes about half of the 9 % of a core it took before
- **MANUAL** CPU and frames need the real phone

#### Scenario: How it looks
- **WHEN** a 2 minute Timer with 10 seconds of preparation runs on the FP5 and on the laptop
- **THEN** both rings move as smoothly as the Box Breath dot, and pause, resume and the end still look right
- **MANUAL** motion on a real screen; a person checks the FP5 (release-type build) and the laptop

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

### Requirement: On Linux a session shows as a media player
On Linux, while a session runs, the app SHALL show as a media player in the system's media controls with the title and line above, pause and resume from its play/pause button and from the play/pause keys, except in overtime, offer no previous or next, and disappear when the session stops.

#### Scenario: Play/pause in each state
- **WHEN** the player's play/pause is used while running, while paused, while preparing, and in overtime
- **THEN** the session pauses, resumes, pauses, and in overtime nothing changes
- **TEST** `meditate-gtk/src/mpris.rs::play_pause_follows_the_session_buttons`

#### Scenario: What the player reports
- **WHEN** a 20 minute Timer has run 5:12, then is paused
- **THEN** the player reports the title "Meditate", the line "14:48 left", a length of 20:00 at 5:12, playing, then paused with "Paused, 14:48 left"; previous, next and seeking are off
- **AND** it shows the app icon as its cover; in overtime it reports paused, "Overtime +02:13", stays among the media players, and its play/pause does nothing; once stopped it reports nothing
- **TEST** `meditate-gtk/src/mpris.rs::the_player_reports_the_session`

#### Scenario: On GNOME and on the Librem 5
- **WHEN** the maintainer runs a session on the laptop (GNOME) and on the Librem 5 (Phosh), opens the shade and locks the screen, presses play/pause there and on the keyboard, then saves the session
- **THEN** the player shows the app icon as cover and a filled lotus as the small app symbol, title and line, updating every second, play/pause pauses and resumes, it stays through overtime, and it is gone once the session stops
- **MANUAL** the shell draws it; only a desktop and the phone show it.

### Requirement: Void-Controls turn and shake the phone to control a session
On the phone with Void-Controls on, turning the phone face down SHALL pause a session, turning it face up SHALL resume it, and shaking it SHALL save it, each only where the session page offers that button, with a short vibration when the session acts on it.

#### Scenario: Each gesture in every state
- **WHEN** face down, face up and shake arrive while running, preparing, paused, paused in preparation, and in overtime of 30 s and of 90 s
- **THEN** running: Pause, nothing, Save; preparing: Pause, nothing, nothing; paused: nothing, Resume, Save; paused in preparation: nothing, Resume, nothing; overtime 30 s: nothing, nothing, Save; overtime 90 s: nothing, nothing, Add
- **TEST** `meditate-android/src/app.rs::each_void_gesture_stands_for_one_session_button`

#### Scenario: A gesture acts like the button and vibrates
- **WHEN** a gesture the session offers arrives, and one it doesn't offer
- **THEN** the first goes through the same path as the media control's button and vibrates once briefly; the second changes nothing and doesn't vibrate
- **TEST** `meditate-android/src/app.rs::a_void_gesture_goes_through_the_session_buttons`

#### Scenario: The sensor listens only with the switch on and a session live
- **WHEN** a session starts with the switch off, the switch is turned on and off during it, and a session starts with it on and ends
- **THEN** the phone listens for gestures only while the switch is on during a session, and stops when the session ends; it listens to the linear sensor too, only on a phone with a gyroscope, and then counts shakes from it alone
- **TEST** `meditate-android/src/app.rs::void_controls_listen_only_during_a_session`

#### Scenario: Turning, shaking and the vibration on the phone
- **WHEN** on the FP5 with the screen off, a Timer session runs; the phone lies face up, is turned face down, waits, is turned face up, is shaken; the start happens with the phone already face down; the phone is knocked once on the floor and set down hard; a vibrating interval bell plays while it lies face up on a hard table; the phone is carried around in a pocket for a minute
- **THEN** face down pauses with one short vibration, face up resumes with one, shaking saves with one; starting face down does not pause; a single knock or a hard set-down does not save; a brisk turn face down with a hard set-down pauses and does not save; a turn during a shake does not also pause; an interval bell with a long vibration pattern while it lies face down does not save; carrying it in a pocket may set it off (what the explanation warns about)
- **MANUAL** on the FP5: sensors and vibration exist only on a phone.

#### Scenario: Shaking in different ways on the phone
- **WHEN** on the FP5 a running session is shaken five times each way, starting a new session each time: a double shake held flat, a shake sideways, a shake towards oneself, a whip, a shake up and down
- **THEN** each of the 25 shakes saves the session with one short vibration
- **MANUAL** on the FP5: a real hand and accelerometer; the host tests only see readings written by hand.

### Requirement: The Linux streak follows a new day on the Timer page
When the date changes while the Linux app runs, the Timer page SHALL show the streak for the new day without a restart or a tab switch.

#### Scenario: The app stays open past midnight on the Timer page
- **WHEN** the app is open on the Timer page with a streak that yesterday's session kept, and midnight passes without a session today
- **THEN** after midnight the streak line shows the new day's value
- **MANUAL** on the laptop: set the clock to 23:59 with the app on the Timer page, wait past midnight (GTK views can't run in host tests)

### Requirement: A session ends the same way however it is ended
A session SHALL count as ended once it is stopped, whether it was running, paused or in preparation, and SHALL record only meditation time as its length.

#### Scenario: Stopped while paused
- **WHEN** a running session is paused and then stopped (Save, and the save fails so the page stays)
- **THEN** it shows as ended with Save and the note, the play key does nothing, and the media control no longer offers Resume
- **TEST** `meditate-core/src/session/mod.rs::a_session_stopped_while_paused_is_ended`

#### Scenario: Stopped during preparation
- **WHEN** a Timer with 30 seconds of preparation is stopped 20 seconds in
- **THEN** it ends with a length of 0 seconds; the preparation is never recorded as meditation
- **TEST** `meditate-core/src/session/mod.rs::a_stop_during_preparation_records_no_time`

#### Scenario: The app is killed during preparation
- **WHEN** a Timer with 5 minutes of preparation is killed 2.5 minutes in, and the app starts again
- **THEN** no session with the preparation's minutes is recovered: the crash-recovery heartbeat records 0 during preparation, on both apps
- **TEST** `meditate-core/src/session/mod.rs::a_stop_during_preparation_records_no_time`

#### Scenario: An ended session shows its length, on the laptop
- **WHEN** a 45 minute countdown ends (by itself, in overtime by Save or Add, or by Save after 7 minutes) and the running page stays up
- **THEN** the time reads the length that is saved: 45:00, 45:00 or the overtime-added length, and 07:00
- **TEST** `meditate-core/src/session/mod.rs::an_ended_session_shows_its_length`

#### Scenario: An ended session shows its length, on the phone
- **WHEN** a 45 minute countdown ends on the phone and the running page stays up
- **THEN** the time reads 45:00, not 00:00
- **TEST** `meditate-android/src/app.rs::an_ended_session_shows_its_length`

### Requirement: No bell rings after the end bell
When a countdown reaches its end, whether its time ran out or a guided track ended early, the session SHALL skip every bell due by its planned length, so none rings just after the end bell.

#### Scenario: A guided track ends a second early
- **WHEN** a guided file of 900 seconds has bells due at 899 and at 900 seconds and the track ends at 899.4 seconds
- **THEN** the end bell rings and neither bell rings afterwards; a bell due at 960 seconds still rings in overtime
- **TEST** `meditate-core/src/session/mod.rs::a_guided_track_ending_early_rings_no_bell_after_the_end_bell`

### Requirement: "Meditation complete" comes only at an end the session reached by itself
Both apps SHALL post "Meditation complete" with the planned length, while the app is not in front, once when a session reaches its planned end by itself, and never when the user ends it.

#### Scenario: Each way a session can end
- **WHEN** a 60 second Timer runs into overtime; a Box Breath countdown reaches its end; a countdown with Auto-Finish ends; and, separately, sessions end by Save, by Save in overtime and by Add
- **THEN** the first three each say "complete" once with the planned length (60 s for the Timer), at the crossing and not on the ticks after; the hand ends say nothing
- **TEST** `meditate-core/src/session/mod.rs::only_an_end_reached_by_itself_is_complete`

#### Scenario: On the laptop and the phone
- **WHEN** a 1 minute Timer runs out while another app is in front, on the laptop and on the phone
- **THEN** "Meditation complete" with 01:00 shows once; ending a session by Save shows nothing
- **MANUAL** notifications only show on a real desktop or phone

### Requirement: The phone's ended page shows the session as Linux does
After a session ends and until Save or Discard, the phone's running page SHALL show the saved length, the bell ring and the bell count at that length, as Linux does.

#### Scenario: A countdown with interval bells ends
- **WHEN** a 2 minute Timer with a bell every 30 seconds runs into overtime and Save ends it, and the page stays (a failed save keeps the ended session, `a_failed_save_keeps_the_session_and_says_so`)
- **THEN** the ended session shows 02:00, the ring full and the count of bells heard
- **TEST** `meditate-android/src/app.rs::an_ended_session_keeps_its_ring`

### Requirement: Pause on the phone follows core
Every pause or resume on the phone (the Pause and Resume buttons, the headphones' key, a call taking the audio) SHALL do what core's `toggle_action` says: pause while preparing or running, resume while paused, nothing in overtime or after the end.

#### Scenario: Overtime
- **WHEN** a Timer is in overtime and the headphones' key is pressed, or a call takes the audio
- **THEN** nothing changes: the overtime keeps counting, and Save stores the planned length
- **TEST** `meditate-android/src/app.rs::a_pause_in_overtime_does_nothing`

### Requirement: A session keeps what it started with
On both apps, a session SHALL save the mode, guided file, title and Local Folder play fixed at its Start, whatever the Setup page selects later, and only a Guided session carries a guided file.

#### Scenario: The Guided selection changes before Save
- **WHEN** a Guided session starts with file A, and the Guided selection becomes file B (a sync re-selects) before Save
- **THEN** the saved session names file A and its title, and counts A's Local Folder play
- **TEST** `meditate-android/src/app.rs::a_session_keeps_the_file_it_started_with`

#### Scenario: Only Guided carries a file
- **WHEN** a Timer or Box Breath session starts while a guided file is selected on the Guided tab
- **THEN** its record carries no guided file, on both apps
- **TEST** `meditate-core/src/session/started.rs::only_guided_carries_a_guided_file`

#### Scenario: The save and the crash backup come from the same Start
- **WHEN** a Guided session with file A starts at 08:00 and runs 7 minutes, on either app
- **THEN** the crash backup and the saved session both say 08:00, Guided, file A and its title; the backup 7 minutes so far, the saved session its final length
- **TEST** `meditate-core/src/session/started.rs::the_save_and_the_backup_come_from_the_start`

### Requirement: Both apps start the same session shape
Both apps SHALL take the session's shape from core: Timer and Box Breath count down from the set length or count up with Stopwatch Mode, a Box Breath countdown ends on a full cycle, Guided counts down its Duration or up without an end with Stopwatch Mode, and a Timer or Box Breath countdown of 0 seconds or a Guided file of 0 seconds starts nothing.

#### Scenario: Each mode
- **WHEN** core builds the shape for Timer 10 min, Timer with Stopwatch Mode, Box Breath 60 s with a 16 s cycle, Box Breath with Stopwatch Mode, a 900 s Guided file counting down at its length, at 1500 s, and with Stopwatch Mode, and Timer of 0 s counting down and Guided of 0 s counting down and up
- **THEN** it gives a 600 s countdown, a stopwatch, a 64 s Box Breath countdown, a Box Breath stopwatch, a 900 s and a 1500 s guided countdown with a 900 s track, a guided stopwatch, and nothing for the three 0 s cases
- **TEST** `meditate-core/src/session/settings.rs::each_mode_builds_its_shape`

### Requirement: The session's label is decided once
Both apps SHALL save a session with its mode's label only when that mode's label switch is on and the label still exists.

#### Scenario: Switch off, on, and the label gone
- **WHEN** the label for Timer is set and its switch is off; then on; then the label is deleted
- **THEN** the session's label is none; the label; none
- **TEST** `meditate-core/src/labels.rs::a_session_takes_its_label_only_when_the_switch_is_on`

### Requirement: The bell counter counts the starting and end bell only when they rang
The running page's counter SHALL count the starting and end bell as heard only once they rang, and SHALL leave a bell the mode's signal setting mutes out of the total.

#### Scenario: Both bells muted by the mode's signal setting
- **WHEN** a 30 minute Timer with a fixed bell at 10 minutes has a sound-only starting and end bell, and the Timer's signal setting is vibration only
- **THEN** the counter reads "0 of 1" at the start, "1 of 1" at 12 minutes and "1" after the end
- **TEST** `meditate-core/src/session/mod.rs::a_muted_starting_or_end_bell_is_not_counted`

#### Scenario: A suspend through preparation skips the starting bell
- **WHEN** a 1 minute Timer with 30 s preparation, a starting and end bell and a fixed bell at 30 s is suspended 5 s in and woken 3 minutes later
- **THEN** only the end bell rings, and the counter reads "1": the starting bell never rang
- **TEST** `meditate-core/src/session/mod.rs::a_starting_bell_skipped_by_a_suspend_is_not_counted`

### Requirement: The ring moves in steps too small to see
The ring's fill, its preparation ring and a bead riding the fill (once the fill reached the bead's time) SHALL move in steps of one device pixel of their circumference, rounded down, and both apps SHALL build and draw the ring and its counters again only when a step, a bell, a pause or the phase changed them.

#### Scenario: A 1 hour ring holds still between steps
- **WHEN** a 1 hour Timer countdown with a bell every 5 seconds and a ring of 2000 device pixels has run 15:00, then 15:01, then 15:02
- **THEN** at 15:00 and 15:01 the ring is the same, filled 500 of 2000 steps; at 15:02 it is filled 501 of 2000
- **TEST** `meditate-core/src/session/mod.rs::a_long_ring_holds_still_between_steps`

#### Scenario: A random bell's bead rides the stepped fill
- **WHEN** a ring of 2000 device pixels: a 1 hour Timer has a bell every 10 minutes give or take 1 minute, and 9:10 has passed without its first ring; and a 50 minute Timer has a bell whose earliest first ring is at 16:41, seen at 16:40.5, 16:41.1 and 16:43
- **THEN** in the first its bead sits exactly at the front of the fill; in the second it stays at 16:41 while the fill's step is still below that time (16:40.5 and 16:41.1), never earlier, and at 16:43 it sits at the front of the fill
- **AND** a 2 hour Timer stopped a second before its end shows a ring one step short of full, not a complete one
- **TEST** `meditate-core/src/session/mod.rs::a_long_ring_holds_still_between_steps`

#### Scenario: The quick check changes exactly when the ring or its counters do
- **WHEN** a Timer countdown with a 10 second preparation and a bell every 5 seconds is checked within one step, across a step, when its preparation ends, when a bell rings, when it is paused, when it reaches its end and when it is stopped
- **THEN** the quick check stays the same within the step and changes at each of the others, and it says the ring moves only while running or preparing and not paused
- **TEST** `meditate-core/src/session/mod.rs::the_ring_check_changes_with_the_ring`

#### Scenario: A new session on the phone draws its own beads
- **WHEN** a session with bells is discarded within its first second and a session with other bells starts
- **THEN** the phone shows the new session's beads at once
- **TEST** `meditate-android/src/app.rs::a_new_session_brings_its_own_ring`

#### Scenario: A long session costs little on the Librem 5
- **WHEN** a 1 hour Timer countdown runs on the Librem 5, once with a bell every 5 seconds and once without bells, and Meditate is measured with `top` for 30 seconds
- **THEN** both stay far below the 60 % and 98 % of one core measured before, and a 1 minute ring still moves smoothly
- **MANUAL** load and smoothness on the device; Claude reads `top` over SSH, Janek watches the ring

### Requirement: The Linux app ticks on the session's whole seconds
The Linux app SHALL tick when the session's clock reaches each whole second, also after the preparation ends and after Resume, so a bell rings at its second and its bead does not ride the fill first.

#### Scenario: Bells ring on time after a preparation and after a pause
- **WHEN** a Timer countdown with a 10 second preparation and a bell every 5 seconds sees the tick that ends its preparation 0.4 s late, and is later paused 6.3 s in and resumed
- **THEN** the next tick is due 0.6 s after that late tick, the bell rings on the tick 5 s into the meditation, and after Resume the next tick is due 0.7 s later
- **TEST** `meditate-core/src/session/mod.rs::the_next_tick_lands_on_the_sessions_whole_seconds`

#### Scenario: The Linux tick waits for the session's next second
- **WHEN** the Linux app starts its once-a-second tick for a Timer or Guided session
- **THEN** it waits until the session's next whole second and sets the next tick from there, not a fixed second from the start
- **TEST** `meditate-gtk/src/timer/mod.rs::the_tick_follows_the_sessions_seconds`

#### Scenario: A bead fills in place after a preparation on the Librem 5
- **WHEN** a 1 minute Timer with a 10 second preparation and a bell every 5 seconds runs on the Librem 5
- **THEN** each bead fills at its place when its bell rings, without riding the fill first
- **MANUAL** Janek watches the ring

### Requirement: The ring's unfilled track is one even colour
The ring's faint track SHALL look the same all the way round, also where a hollow bead's outline crosses it.

#### Scenario: A hollow bead does not brighten the track beside it
- **WHEN** the Linux app draws a ring with a hollow bead at a quarter of the circle on the black page
- **THEN** the track just beside the bead, where the bead's outline crosses it, has the same colour as the track far from any bead
- **TEST** `meditate-gtk/src/window/imp.rs::the_track_beside_a_hollow_bead_is_not_brighter`

#### Scenario: The phone's track is even
- **WHEN** a session with a bell every 5 minutes runs on the Fairphone 5
- **THEN** the unfilled ring shows no brighter spots beside the hollow beads, the beads' outlines have the track's shade, and their inside is black like the page
- **TEST** MANUAL on the Fairphone 5 (the Slint ring cannot be drawn on the host)

### Requirement: On the phone a riding bead keeps pace with the fill
On Android a random bell's hollow bead riding the front of the fill SHALL move with the fill's arc, one pixel step at a time, not jump on each tick.

#### Scenario: The riding bead keeps pace with the arc
- **WHEN** a session with a bell every 5 seconds, spread on, runs on the Fairphone 5 and a bead rides the fill
- **THEN** the bead moves as smoothly as the arc's front and stays on it
- **TEST** MANUAL on the Fairphone 5 (the Slint ring cannot be drawn on the host)

### Requirement: Void-Controls tell a turn from a knock
On the phone, a side SHALL count once the phone stays face down or face up for half a second, a shake SHALL take movement of over 8 m/s² beyond gravity, in any direction, for a quarter second within half a second, measured by the phone's linear sensor where it has one backed by a gyroscope, and turns SHALL be ignored for two seconds after a shake.

#### Scenario: Turning face down and back
- **WHEN** readings show the phone face up, turned evenly within half a second, face down for 600 ms, turned back and face up for 600 ms
- **THEN** the detector reports face down once and face up once; the first side reports nothing
- **TEST** `meditate-android/src/void_controls.rs::a_held_turn_counts_once`

#### Scenario: A turn too short to count
- **WHEN** the phone is face down for 400 ms and back
- **THEN** nothing is reported
- **TEST** `meditate-android/src/void_controls.rs::a_short_turn_counts_nothing`

#### Scenario: Knocks and jolts, then a shake and a turn right after it
- **WHEN** the phone lying face up gets one knock of several hard readings, a knock that rings back and forth for 300 ms, and three single jolts 300 ms apart; then it is shaken for half a second at 4 Hz with 20 m/s²; then it is turned face down
- **THEN** the knocks and jolts report nothing; the shake reports once; the turn reports nothing for two seconds, and the side it ends on is the new baseline
- **TEST** `meditate-android/src/void_controls.rs::a_shake_needs_a_quarter_second_of_hard_movement_and_quiets_turns`

#### Scenario: The same shake sideways, towards oneself and up and down, slow and fast
- **WHEN** the phone lies face up and is shaken for one second at 4 Hz with 15 m/s² along each of the screen's three axes, and sideways at 2 Hz and at 7 Hz with 20 m/s², and held at about 45° and shaken along the screen at 4 Hz with 15 m/s², with a reading every 20 ms and again every 5 ms; and sideways at 3 Hz with 15 m/s² on a phone that reads every 60 ms
- **THEN** each shake reports a shake exactly once
- **TEST** `meditate-android/src/void_controls.rs::a_shake_counts_in_every_direction`

#### Scenario: Gentle shaking, turns, walking and readings out of order
- **WHEN** the phone is shaken at 4 Hz with 10 m/s² along each axis; turned over evenly within half a second and back; turned face down within 120 ms, set down hard so it rings, and turned back within 120 ms right after it paused; carried with a footfall of 20 m/s² for 60 ms twice a second for three seconds; given one jolt after a 300 ms gap in the readings; and given readings with the same and an older time, then a shake
- **THEN** no shake is reported until that last shake, which counts; the turns report face down and face up
- **TEST** `meditate-android/src/void_controls.rs::gentle_movement_is_no_shake`

#### Scenario: A phone with the linear sensor
- **WHEN** the phone sends its linear sensor next to the accelerometer, and the linear sensor shows a back-and-forth at 4 Hz for one second along each of the three axes with 15 m/s², then with 10 m/s², with a reading every 20 ms and again every 5 ms
- **THEN** each 15 m/s² shake reports a shake exactly once, the 10 m/s² one nothing
- **TEST** `meditate-android/src/void_controls.rs::a_shake_on_the_linear_sensor_counts_in_every_direction`

#### Scenario: A quick turn on a phone with the linear sensor
- **WHEN** the phone sends its linear sensor, is turned face down within 260 ms and set down so it rings, then turned up and straight back down within half a second
- **THEN** it reports face down once and no shake
- **TEST** `meditate-android/src/void_controls.rs::with_the_linear_sensor_a_quick_turn_is_no_shake`

### Requirement: A pause or resume never leaves a media session behind
On the phone, a pause or resume that reaches the session service after the session ended SHALL stop the service instead of starting a media session.

#### Scenario: A late pause after the service stopped
- **WHEN** the session service was stopped and a pause or resume reaches it
- **THEN** no notification or media control appears and the service stops
- **TEST** `meditate-android/src/app.rs::void_controls_listen_only_during_a_session` (source rule: the service is Kotlin and not exported, so neither the host nor adb can send it a late pause)

### Requirement: Notification texts come from the app's translations
On the phone, every text of the session and "Meditation complete" notifications SHALL come from the app's own translations, in the language the app shows.

#### Scenario: The notification in German
- **WHEN** the app shows German and a session runs, then ends in the background
- **THEN** the channel names, the running line and "Meditation complete" are German from the app's catalogue
- **TEST** `meditate-android/src/app.rs::the_notification_texts_are_translated`

### Requirement: Save ends a session by its state
Both apps SHALL end a session on Save as core decides: in overtime with the planned length, after an end with the length already ended at, otherwise stopped with the meditation time so far.

#### Scenario: Save in each state
- **WHEN** Save is pressed on a 20-minute countdown running 7 minutes, paused at 7 minutes, 3 minutes into overtime, and already ended at 12 minutes
- **THEN** the lengths are 7, 7, 20 and 12 minutes, and the ended one rings nothing again
- **TEST** `meditate-core/src/session/mod.rs::save_ends_a_session_by_its_state`

### Requirement: A crash backup that fails is tried again
Both apps SHALL try a failed crash backup write or a failed Discard's clear again every 5 seconds until it lands, without a message, clearing before writing, and SHALL drop a pending write once its session is saved or discarded.

#### Scenario: A write fails once
- **WHEN** the backup write at Start, a heartbeat or the session's end fails because the database is busy, and it is free again 5 seconds later
- **THEN** the backup holds the session's time from then on, and nothing is said
- **TEST** `meditate-core/src/session/backup.rs::a_failed_write_is_tried_again_until_it_lands`

#### Scenario: A Discard's clear fails, then a new session starts
- **WHEN** clearing a discarded session's backup fails, and a new session starts before a retry landed
- **THEN** the discarded session is cleared first and never saved into the Log; the new session's backup is written
- **TEST** `meditate-core/src/session/backup.rs::a_failed_clear_goes_before_the_next_session`

#### Scenario: Saved before the retry
- **WHEN** a session's backup write failed and the session is then saved or discarded
- **THEN** no retry writes its backup back, so it is never saved a second time
- **TEST** `meditate-core/src/session/backup.rs::a_saved_session_is_not_written_back`

#### Scenario: Saved, then undone, before the retry
- **WHEN** the end's backup failed, Auto-Finish saved the session, and the user tapped Undo before the retry came due
- **THEN** the session stays gone: no retry writes its backup, and the next launch recovers nothing
- **TEST** `meditate-core/src/session/backup.rs::an_undone_save_is_not_brought_back`

#### Scenario: Retries wait their turn
- **WHEN** a write failed 2 seconds ago, then 5 seconds ago
- **THEN** nothing is tried at 2 seconds; at 5 seconds it is tried once
- **TEST** `meditate-core/src/session/backup.rs::a_retry_waits_five_seconds`

#### Scenario: On the laptop and the phone
- **WHEN** a second connection holds the database locked (`sqlite3` with `BEGIN EXCLUSIVE`) while a session runs, then the session is discarded with the lock held, and the lock is let go
- **THEN** no message shows; after the lock goes, the backup holds the time, and after the Discard it is gone
- **MANUAL** a real lock from a second process takes the busy timeout per attempt, too slow for the suite: checked on the laptop with a one-off widget test (2026-12-06: kept, landed after 5.7 s with 120 s, the Discard's clear landed after the lock went); the emulator image has no sqlite3, and the phone runs the same core

### Requirement: Closing the window never loses or doubles a session
On Linux, a window closed while Save writes SHALL close once Save is done, and stay open with the session when Save fails; a close otherwise keeps the backup of a running or ended session current.

#### Scenario: Save, then close at once
- **WHEN** Save is tapped and the window is closed while its write is in flight
- **THEN** the window closes when the write landed, the backup stays cleared and the next start saves nothing again; when the write fails, the window stays with "Couldn't save session" and the session to save
- **TEST** `meditate-gtk/src/timer/imp.rs::save_then_close_at_once`

#### Scenario: Close during or after a session
- **WHEN** the window is closed during a running session, or on an ended one whose backup failed
- **THEN** the backup keeps its time, so the next launch recovers it
- **TEST** `meditate-gtk/src/timer/imp.rs::closing_the_window_keeps_the_backup_current`

### Requirement: The running page's buttons rest while Save writes
On Linux, the running page's buttons, Discard among them, SHALL be greyed out while Save writes the session, so a session shown as discarded is never saved into the Log.

#### Scenario: Save waits on a busy database
- **WHEN** Save is tapped and its write waits on a busy database
- **THEN** Discard and the other buttons are greyed out; when the write lands the page closes, when it fails they answer again and the session is there to save or discard
- **TEST** `meditate-gtk/src/timer/imp.rs::save_then_close_at_once`

### Requirement: Linux withdraws "Meditation Complete" when the user is back
On Linux, the "Meditation Complete" notification SHALL be withdrawn when the window becomes active again, which every next Start needs, as the phone withdraws it on its return.

#### Scenario: A session ends while another window has the focus
- **WHEN** a session ends while Meditate's window isn't active, the notification shows, and the user clicks into Meditate's window
- **THEN** the notification leaves GNOME's notification list
- **MANUAL** on the GNOME desktop: no test can read the shell's notification list

### Requirement: A session whose settings can't be read doesn't start
When the settings a session starts with (bells, preparation, end bell, cues, Auto-Finish) can't be read, both apps SHALL start nothing and say "The session didn't start: Meditate can't read its data right now. Try again in a moment.".

#### Scenario: The settings can't be read at Start
- **WHEN** Start is tapped while the settings can't be read
- **THEN** reading them is an error, not a session without its interval bells
- **TEST** `meditate-core/src/session/settings.rs::unreadable_settings_are_an_error_not_a_session_without_bells`

#### Scenario: Laptop, Start while the settings can't be read
- **WHEN** on the laptop Start is pressed while the settings can't be read
- **THEN** no session runs, the Setup page stays, and "The session didn't start: Meditate can't read its data right now. Try again in a moment." shows
- **TEST** `meditate-gtk/src/timer/imp.rs::a_start_with_unreadable_settings_starts_nothing`

#### Scenario: Phone, Start while the settings can't be read
- **WHEN** on the phone Start is tapped while the settings can't be read
- **THEN** no session runs and "The session didn't start: Meditate can't read its data right now. Try again in a moment." shows
- **TEST** `meditate-android/src/app.rs::a_start_with_unreadable_settings_starts_nothing`

### Requirement: The phone's session pauses when the headphones go
On the phone, a session SHALL pause when its audio leaves the headphones for the loudspeaker, and SHALL resume by itself when headphones connect again while it is still in that pause.

#### Scenario: Unplugged and plugged back in
- **WHEN** a Timer session runs with Bluetooth earbuds, they disconnect, and later connect again
- **THEN** the session pauses at the disconnect, as with the Pause button, and resumes when they are back
- **TEST** `meditate-android/src/app.rs::unplugged_headphones_pause_and_replugging_resumes`

#### Scenario: The user touched the pause in between
- **WHEN** the session paused at a disconnect, the user taps Resume and Pause (in the app, the media control or by turning the phone), then the earbuds connect again
- **THEN** the session stays paused
- **TEST** `meditate-android/src/app.rs::unplugged_headphones_pause_and_replugging_resumes`

#### Scenario: Already paused, in overtime, or plugged in without a disconnect
- **WHEN** the headphones disconnect while the session is paused by the user, or in overtime; or headphones connect while it runs or is paused by the user
- **THEN** nothing changes
- **TEST** `meditate-android/src/app.rs::headphones_coming_and_going_leave_other_states_alone`

#### Scenario: The phone listens only while a session is live
- **WHEN** a session starts and ends
- **THEN** the session service listens for the audio leaving the headphones and for headphones being added from its start, and stops listening when it ends
- **TEST** `meditate-android/src/app.rs::the_session_service_hears_headphones_come_and_go`

#### Scenario: On the phone
- **WHEN** the maintainer runs a Timer, a Box Breath and a Guided session with Bluetooth earbuds, switches them off and on again; does the same with wired headphones; and once switches them off, taps Resume, Pause, and switches them on
- **THEN** each session pauses with no bell from the loudspeaker and resumes when they are back, a guided track with it; after his own taps it stays paused
- **MANUAL** on the FP5: Android's audio routing exists only on a phone

### Requirement: A phone session can silence notifications
On Android 10 and later, a session started in a mode whose Do Not Disturb switch is on SHALL turn on Meditate's own Do Not Disturb rule until the session ends, without touching the user's own Do Not Disturb or schedules.

#### Scenario: The switch is off until turned on, per mode
- **WHEN** a fresh install shows Setup in Timer, Guided and Box Breath, and the switch is turned on in Timer only
- **THEN** it reads off in every mode before, and afterwards on only in Timer
- **TEST** `meditate-core/src/settings_keys.rs::do_not_disturb_is_remembered_per_mode`

#### Scenario: Not offered before Android 10
- **WHEN** Setup is shown on Android 8 or 9
- **THEN** there is no Do Not Disturb switch
- **TEST** `meditate-android/src/app.rs::the_do_not_disturb_switch_needs_android_10`

#### Scenario: A session turns Do Not Disturb on and its end turns it off
- **WHEN** Do Not Disturb is off, the switch is on and access is granted, and a session is started, paused, resumed and then ended with Save (again with Discard, and with Auto-Finish)
- **THEN** Do Not Disturb is on from the start through the pause, shown as "Meditate", and off after each end
- **MANUAL** the phone's system state; `adb shell settings get global zen_mode` reads 1 during, 0 after (no Android system on the test host)

#### Scenario: Do Not Disturb that was already on stays on
- **WHEN** the user turned Do Not Disturb on before starting a session with the switch on, and the session ends
- **THEN** Do Not Disturb is still on
- **MANUAL** the phone's system state, as above

#### Scenario: A schedule that starts during the session
- **WHEN** a Do Not Disturb schedule of the user's starts during a session with the switch on, and the session ends before the schedule does
- **THEN** Do Not Disturb stays on for the schedule
- **MANUAL** the phone's system state, as above; a schedule starting a minute after the session

#### Scenario: The user turns Do Not Disturb off during the session
- **WHEN** the user turns Do Not Disturb off during the session, and the session ends
- **THEN** the app doesn't turn it back on during the session, and it is off after the end
- **MANUAL** the phone's system state, as above

#### Scenario: A session swiped away or killed
- **WHEN** a session with Do Not Disturb running is swiped away from recents, or its process is killed, and the app is opened again
- **THEN** Do Not Disturb is off after the swipe, and after the kill once the app is open again
- **MANUAL** the phone's system state, as above; `adb shell am force-stop` for the kill

#### Scenario: Turning the switch on without access
- **WHEN** the switch is turned on and Meditate has no Do Not Disturb access, and the user comes back to Meditate with or without granting it
- **THEN** the switch is on and saved at once, and Android's Do Not Disturb access page opens; nothing waits for the way back (without the access, every start asks)
- **TEST** `meditate-android/src/app.rs::turning_do_not_disturb_on_without_access_asks_for_it`

#### Scenario: The access page can't open
- **WHEN** the switch is turned on without access on a phone that has no Do Not Disturb access page
- **THEN** the switch is on and saved, and "Allow Meditate to use Do Not Disturb" shows
- **TEST** `meditate-android/src/app.rs::a_missing_access_page_says_so`

#### Scenario: A phone without access, the switch stored on
- **WHEN** the switch was turned on (on this phone before the access was taken away, or on another device and synced), and a session is started on a phone without access
- **THEN** Setup shows the switch on, the session runs without Do Not Disturb, "Allow Meditate to use Do Not Disturb" shows at every start until the access is granted or the switch turned off, and the start writes nothing
- **TEST** `meditate-android/src/app.rs::a_session_without_do_not_disturb_access_runs_without_it`

#### Scenario: Allowed from the start's message
- **WHEN** a session started without access shows "Allow Meditate to use Do Not Disturb", the user taps its Allow button, grants the access and comes back
- **THEN** the access page opened, and Do Not Disturb is on for the rest of that session; on a phone without the page the message shows again, without the button
- **TEST** `meditate-android/src/app.rs::the_do_not_disturb_message_opens_the_access_page`
- **MANUAL** emulator: zen_mode 0 at the start, 1 after the grant, 0 after Save

#### Scenario: The rule opened from Android's settings
- **WHEN** a session runs and the user taps the "Meditate" rule in Android's Do Not Disturb settings
- **THEN** Meditate comes to the front with the session still running
- **TEST** `meditate-android/src/app.rs::the_rule_opens_the_running_app`
- **MANUAL** emulator: Settings, Do Not Disturb, Schedules, Meditate during a session

#### Scenario: The bells sound under Do Not Disturb
- **WHEN** the user's own Do Not Disturb policy mutes media and alarms, and a session runs with the switch on
- **THEN** the session's bells and guided recording still sound; everything else follows the user's policy
- **TEST** `meditate-android/src/app.rs::do_not_disturb_keeps_the_bells`
- **MANUAL** emulator: media muted in the Do Not Disturb settings, the end bell sounds during the session

#### Scenario: Do Not Disturb in German at 360 dp
- **WHEN** Setup is shown in German, French or Russian on a 360 dp wide screen
- **THEN** the Do Not Disturb switch is fully visible and its texts show in full
- **MANUAL** layout on a phone
