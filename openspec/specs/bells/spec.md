# Bells

## Purpose
Bells mark a session: a starting bell, interval bells during it and
an end bell. Each can play a sound, a vibration or both, at the time
the user set.

## Requirements

### Requirement: An interval bell rings at most once per tick
After a time jump, an interval bell SHALL ring once and continue from its next due time after now, not ring for every interval it missed.

#### Scenario: Suspend across several intervals
- **WHEN** a session with a bell every 5 minutes is suspended at 4:59 and woken at 25:00
- **THEN** the bell rings once, and next at 30:00
- **TEST** `meditate-core/src/bells.rs::an_interval_bell_rings_once_after_a_time_jump`

### Requirement: The end bell is not followed by an interval bell
An interval bell due at or before the moment the countdown ends SHALL NOT ring after the end bell.

#### Scenario: Interval bell due exactly at the end
- **WHEN** a 10-minute countdown has a bell every 5 minutes
- **THEN** at 10:00 only the end bell rings, and no interval bell rings at 10:01
- **TEST** `meditate-core/src/session/mod.rs::an_interval_bell_due_at_the_end_gives_way_to_the_end_bell`

### Requirement: A volume change is saved for the bell and mode it was made in
On Linux, a bell volume set on a slider SHALL be saved for the bell and the mode that were showing when the slider moved, even when the page closes or the mode changes before the preview plays.

#### Scenario: The interval bell page closes right after the change
- **WHEN** the user drags an interval bell's volume to 20% and goes back within 0.4 s
- **THEN** the bell keeps 20%; only the preview doesn't play
- **TEST** `meditate-gtk/src/volume_row.rs::a_volume_is_saved_even_when_the_page_has_closed`

#### Scenario: The mode changes right after an End Bell change
- **WHEN** the user drags Timer's End Bell volume to 20% and switches to Guided within 0.4 s
- **THEN** Timer's End Bell is at 20% and Guided's End Bell keeps its own level
- **TEST** `meditate-gtk/src/timer/mod.rs::a_volume_change_keeps_the_mode_it_was_made_in`

#### Scenario: The mode changes right after a Starting Bell change
- **WHEN** the user drags the Starting Bell volume to 20% and switches mode within 0.4 s
- **THEN** the slider in the new mode shows 20%, the level that was saved
- **TEST** `meditate-gtk/src/timer/mod.rs::a_pending_volume_is_saved_before_the_rows_reload`

#### Scenario: Start right after a Starting Bell change
- **WHEN** the user drags the Starting Bell volume to 20% and presses Start within 0.4 s
- **THEN** the starting bell rings at 20%
- **TEST** `meditate-gtk/src/timer/mod.rs::start_saves_a_pending_volume_first`

#### Scenario: The window closes right after a change
- **WHEN** the user drags a bell's volume to 20% and closes the window within 0.4 s
- **THEN** after a restart the bell is at 20%
- **MANUAL** drag the End Bell volume, close the window at once, start the app again: the new level shows (whether closing the window unmaps the slider needs a display; the test only proves the slider saves on unmap)

### Requirement: A volume preview plays the bell at each resting level
When the user lets go of a bell's volume slider, or a keyboard or scroll change rests for a moment, the app SHALL play that bell at the new level, restarting it if it is still ringing.

#### Scenario: The slider rests on a bell's Volume row
- **WHEN** the user changes a bell's volume with the arrow keys and stops
- **THEN** after a short pause the bell plays at the new level, with a Stop button while it rings
- **TEST** `meditate-gtk/src/volume_row.rs::a_volume_is_saved_even_when_the_page_has_closed`

#### Scenario: The user lets go of the slider
- **WHEN** the user taps a level or drags the slider and lets go, while the bell still rings
- **THEN** the ringing bell stops at once and plays again at the new level, without waiting
- **TEST** `meditate-gtk/src/volume_row.rs::letting_go_of_the_slider_plays_at_once`

#### Scenario: The slider is held still mid-drag
- **WHEN** the user drags the slider, holds it still for a second without letting go, then lets go
- **THEN** nothing restarts while it is held, and the bell plays once at the level let go on
- **AND** held still for 2 s or more, the bell plays once then, in case the release went to a swipe gesture
- **TEST** `meditate-gtk/src/volume_row.rs::letting_go_of_the_slider_plays_at_once`

#### Scenario: Several levels clicked in quick succession
- **WHEN** the user clicks one level after another on the same slider while the bell still rings
- **THEN** the bell restarts at each new level and the app keeps running
- **TEST** `meditate-gtk/src/volume_row.rs::a_volume_is_saved_even_when_the_page_has_closed`

#### Scenario: The last preview failed
- **WHEN** a bell's preview could not play (the audio output went away) and the slider rests again
- **THEN** the bell gets a new player and plays
- **TEST** `meditate-gtk/src/sound.rs::only_a_healthy_player_still_in_the_preview_slot_restarts`

### Requirement: A bell or sound write that fails says so
A failed write of an interval bell or a bell sound SHALL show "Couldn't save. Try again in a moment; if it keeps failing, free up storage." or "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." and leave any dialog usable.

#### Scenario: Toggling, editing or deleting an interval bell fails (laptop)
- **WHEN** an interval bell's switch, edit or delete fails to save
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." or "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows
- **TEST** `meditate-gtk/src/db/mod.rs::no_write_result_is_dropped`

#### Scenario: Deleting a sound fails (both apps)
- **WHEN** a sound delete fails
- **THEN** the message shows, the sound keeps its name and file, and on the phone the dialog closes and opens again normally
- **TEST** `meditate-android/src/app.rs::failed_dialog_writes_say_so_and_close`

### Requirement: Bell rows show the current sound and pattern names
After a sound or pattern is renamed or deleted, the Interval Bells list, the bell edit page and Setup's bell rows SHALL show its current name, or "Missing" when it is gone.

#### Scenario: A sound is renamed while the Interval Bells list is open (laptop)
- **WHEN** the user opens the sound chooser from a bell, renames the sound and goes back
- **THEN** the bell edit page and the Interval Bells list show the new name
- **TEST** `meditate-gtk/src/bells.rs::bell_pages_reread_names_when_shown`

#### Scenario: A pattern used by Setup is deleted (laptop)
- **WHEN** the user deletes the end bell's pattern in the chooser and goes back to Setup
- **THEN** Setup's end bell pattern row shows "Missing"
- **TEST** `meditate-gtk/src/timer/imp.rs::setup_rereads_bell_rows_when_shown_again`

#### Scenario: A sound is renamed or deleted on the phone
- **WHEN** the user renames or deletes a sound used by an interval bell
- **THEN** the Interval Bells list shows the new name or "Missing"
- **TEST** `meditate-android/src/app.rs::label_and_sound_renames_reach_widget_and_bell_list`

#### Scenario: A chooser stays open across a sync on the phone
- **WHEN** a bell or pattern chooser is open, the app resumes, and the sync pulls another device's delete
- **THEN** the chooser no longer lists the deleted item
- **TEST** `meditate-android/src/app.rs::a_pull_follows_the_guided_file_and_refills_choosers`

#### Scenario: An interval bell's sound is gone on the phone
- **WHEN** the sound an interval bell uses was deleted (here or on another device) and the Interval Bells list is shown
- **THEN** that bell's row shows "Missing" as its sound, not an empty line
- **TEST** `meditate-android/src/app.rs::interval_bell_rows_say_when_a_sound_is_missing`

### Requirement: A bell preview stops when its editor closes and never shows a silent Stop
On the phone, a bell preview SHALL play only while its editor is open and a sound actually plays, with "Playback failed" when it cannot.

#### Scenario: Back pressed during a volume preview
- **WHEN** the user drags Volume in the interval-bell editor and presses the phone's Back
- **THEN** the bell stops and the editor closes as with Cancel
- **TEST** `meditate-android/src/app.rs::back_runs_each_pages_own_close`

#### Scenario: A sound whose file hasn't arrived yet
- **WHEN** the user taps Play on a sound or pattern that cannot play
- **THEN** "Playback failed" shows and the row keeps its Play button
- **TEST** `meditate-android/src/app.rs::a_preview_that_cannot_play_says_so`

#### Scenario: A volume bell whose file hasn't arrived yet
- **WHEN** the user releases a bell's Volume slider and its sound cannot play
- **THEN** "Playback failed" shows and the row shows no Stop
- **TEST** `meditate-android/src/app.rs::a_volume_preview_that_cannot_play_says_so`

#### Scenario: A preview cut short shows Play again
- **WHEN** a volume or sound-chooser preview stops before its end because headphones were plugged in or pulled
- **THEN** its Stop turns back into Play within a quarter second, not only after the sound's length; a preview that ends on its own reverts the same way, at the latest after its length
- **TEST** `meditate-android/src/app.rs::a_preview_cut_short_shows_play_again`

#### Scenario: Seen on the phone
- **WHEN** the maintainer drags Volume and presses Back; plays a long preview and plugs in or pulls headphones
- **THEN** the sound stops at once; the preview stops and its button shows Play again
- **MANUAL** sound needs a speaker

### Requirement: A volume drag the page takes over changes nothing
When the page takes over a touch that started on a volume slider (a quick swipe up or down in its first 0.1 s, before the slider holds the page), the slider SHALL keep the value it had before the touch, which is the saved one.

#### Scenario: A vertical swipe that starts on the slider
- **WHEN** a bell is at 80%, a finger lands on its slider at 30% and the page then takes the touch
- **THEN** the slider shows 80% again and the bell rings at 80%
- **TEST** `meditate-android/src/app.rs::a_cancelled_volume_drag_puts_the_slider_back`

#### Scenario: The same swipe on the FP5
- **WHEN** on the FP5 a quick swipe up starts on a bell's volume slider
- **THEN** the page scrolls and the slider shows the value it had before
- **MANUAL** touch handover between slider and page only happens on the phone

### Requirement: The interval-bell editor reaches every row
The phone's interval-bell editor SHALL scroll its body, so every row is reachable in landscape and split screen.

#### Scenario: The editor in landscape
- **WHEN** the interval-bell editor is opened with the phone in landscape
- **THEN** every row can be scrolled to and used, and the volume slider still sets its value
- **MANUAL** layout on a phone

### Requirement: Sound chooser rows leave room for the name
Each row of the phone's sound chooser SHALL show its controls as icon buttons in the laptop's order (check, play, edit, delete), so a long name in any language shows in full.

#### Scenario: A long imported sound name at 360 dp
- **WHEN** an imported sound with a long name is listed in Russian at 360 dp width
- **THEN** the full name shows, wrapped if needed, next to the play, edit and delete icons
- **MANUAL** layout on a phone

### Requirement: Interval bell times are set in seconds or minutes
Every interval bell's time SHALL be settable in seconds or minutes, from 5 s to 120 min, and SHALL ring at exactly that time.

#### Scenario: A bell 90 seconds from start
- **WHEN** a countdown has a bell "At 90 s"
- **THEN** it rings at 1:30
- **TEST** `meditate-core/src/bells.rs::a_bell_set_in_seconds_rings_at_that_second`

#### Scenario: A bell 30 seconds before end
- **WHEN** a 10-minute countdown has a bell "30 s before end"
- **THEN** it rings at 9:30
- **TEST** `meditate-core/src/bells.rs::a_bell_set_in_seconds_rings_at_that_second`

#### Scenario: A time keeps the unit it was set in
- **WHEN** a bell is set to 60 s and another to 1 min, and both are saved and read back
- **THEN** the first is 60 s and the second 1 min, and their titles say so
- **TEST** `meditate-core/src/db/interval_bells.rs::a_time_keeps_the_unit_it_was_set_in`

#### Scenario: Setting a time on the laptop and the phone
- **WHEN** a bell's time is set to 45 with the s switch, saved and reopened, in each app
- **THEN** the row reads "Every 45 s" and the editor shows 45 with s
- **MANUAL** editor widgets and the phone's UI don't run on the test host

### Requirement: Jitter is a time
A repeating bell's jitter SHALL be a time from 0 to half the bell's time, and each ring SHALL land anywhere from its planned time minus the jitter to its planned time plus the jitter, whenever the ring before it came.

#### Scenario: Every 7 minutes give or take one minute
- **WHEN** a bell rings every 7 min ±1 min
- **THEN** its first ring is between 6:00 and 8:00, its second between 13:00 and 15:00, and the lowest and highest draws give those bounds
- **TEST** `meditate-core/src/bells.rs::a_jitter_in_seconds_bounds_each_gap`

#### Scenario: A late ring does not delay the next
- **WHEN** a bell every 5 min ±1 min rings first at 5:59
- **THEN** its second ring is still between 9:00 and 11:00
- **TEST** `meditate-core/src/bells.rs::each_ring_keeps_to_its_own_planned_time`

#### Scenario: A jitter longer than half the time
- **WHEN** a bell every 60 s has a jitter of 45 s
- **THEN** its first ring is between 30 s and 90 s, its second between 90 s and 150 s, and the stored jitter stays 45 s
- **TEST** `meditate-core/src/bells.rs::a_jitter_is_capped_at_half_the_time`

### Requirement: A repeating bell's gap can grow by a step
A repeating bell SHALL have a step, 0 to 60 min; each gap between planned times SHALL be the previous gap plus the step, and a jitter SHALL apply around each planned time.

#### Scenario: Every 60 seconds, growing by 5
- **WHEN** a bell rings every 60 s with a step of 5 s and no jitter
- **THEN** it rings at 1:00, 2:05, 3:15 and 4:30
- **TEST** `meditate-core/src/bells.rs::a_step_grows_each_gap`

#### Scenario: A time jump with a step
- **WHEN** that bell's session is suspended at 0:59 and woken at 3:20
- **THEN** the bell rings once, and next at 4:30
- **TEST** `meditate-core/src/bells.rs::a_step_survives_a_time_jump`

#### Scenario: A bell read with no time
- **WHEN** a repeating bell arrives with no time, from an old row or an older device's event
- **THEN** it rings once a second, and the session goes on
- **TEST** `meditate-core/src/bells.rs::a_bell_with_no_time_still_moves_on`

#### Scenario: A fixed bell has no jitter or step
- **WHEN** a bell every 60 s ±30 s, +5 s is switched to "At time from start", in either app
- **THEN** it is saved with no jitter and no step
- **TEST** `meditate-core/src/bells.rs::a_fixed_bell_keeps_no_jitter_or_step`

#### Scenario: The row title names all three
- **WHEN** a bell is every 120 s ±1 min with a step of 5 s, and another is the same with ±3 min
- **THEN** both rows read "Every 120 s ±1 min, +5 s" in both apps: a jitter shows as it rings
- **TEST** `meditate-core/src/bells.rs::the_title_key_carries_each_time_with_its_unit`

#### Scenario: The same titles on the laptop and the phone
- **WHEN** those two bells are listed in each app
- **THEN** the laptop reads "Every 120 s ±1 min, +5 s" and the phone "Every 120 s +/-1 min, +5 s" (its font has no plus-minus sign), for both rows
- **MANUAL** the GTK title is unit-tested (`bell_title_names_time_jitter_and_step_with_their_units`); the phone's title goes through Slint's catalogue, which only runs on Android

### Requirement: Bells from older versions keep their times
A bell written before this change, or by an older version over sync or in a preset, SHALL read with the same time and jitter it had and no step; a bell written now SHALL still read sensibly on the older version.

#### Scenario: A database from the last release
- **WHEN** a database from 26.10.1 with a bell every 7 min ±14 % is opened
- **THEN** the bell reads every 7 min, ±59 s, step 0
- **TEST** `meditate-core/src/db/mod.rs::a_bell_from_the_last_release_keeps_its_times`

#### Scenario: A synced bell from an older version
- **WHEN** an older version's edit of a bell (every 5 min ±20 %) arrives
- **THEN** the bell reads every 5 min, ±1 min, step 0
- **TEST** `meditate-core/src/db/interval_bells.rs::a_synced_bell_from_an_older_version_reads_in_seconds`

#### Scenario: A bell changed by an older version on this device
- **WHEN** a bell every 90 s, step 5 s is changed to 3 min by an older version on the same device, and this version opens the database again
- **THEN** the bell reads every 3 min, step 0
- **TEST** `meditate-core/src/db/interval_bells.rs::a_row_an_older_version_changed_reads_from_its_minutes`

#### Scenario: A bell written now, read by an older version
- **WHEN** a bell every 90 s ±30 s, step 5 s is saved
- **THEN** its event also carries 2 minutes and 33 %, which the older version reads
- **TEST** `meditate-core/src/db/interval_bells.rs::a_bell_in_seconds_also_writes_minutes_and_percent`

#### Scenario: A bell a newer device sent before this one updated
- **WHEN** a device on 26.10.1 receives a bell every 90 s ±30 s, step 5 s from an updated device, and then updates itself
- **THEN** after the update it reads every 90 s, ±30 s, step 5 s, like the other device
- **TEST** `meditate-core/src/db/mod.rs::a_bell_a_newer_device_sent_before_the_update_keeps_its_seconds`

#### Scenario: A newer device's change applied while this one was back on the older version
- **WHEN** a device goes back to 26.10.1, receives a change of a bell's step from 5 s to 10 s there, and updates again
- **THEN** the bell reads step 10 s
- **TEST** `meditate-core/src/db/mod.rs::a_change_received_on_the_older_version_is_kept_after_updating_again`

#### Scenario: A preset saved before this change
- **WHEN** a preset whose bell has only minutes 5 and jitter 20 % is loaded
- **THEN** its bell is every 5 min, ±1 min, step 0 and matches the same library bell, and a preset saved now still carries minutes and percent
- **TEST** `meditate-core/src/preset_config.rs::a_preset_bell_without_seconds_reads_from_minutes`

### Requirement: On Android a bell's volume sets the alarm step
On Android, a ringing bell SHALL set its stream (the alarm, or as media the media stream) to the step its volume needs, trimmed by the player's gain, so the volume slider works even on a device that reports a wrong volume range or ignores the gain.

#### Scenario: A device that reports no usable range
- **WHEN** a device with alarm steps 1 to 7 reports only 1.2 dB between its quietest and loudest step, almost all of it below step 2 (-1.2, -0.1, -0.08 ... 0 dB), and bells are at 0 %, 50 % and 100 %
- **THEN** they set the alarm to step 1, 4 and 7
- **TEST** `meditate-core/src/bell_volume.rs::the_slider_picks_the_alarm_step_by_its_position`

#### Scenario: A volume between two steps
- **WHEN** a device's steps 1 to 5 play at -40, -30, -20, -10 and 0 dB, and a bell is at 40 %
- **THEN** it sets step 3 and plays 4 dB below it, at -24 dB like before this change
- **TEST** `meditate-core/src/bell_volume.rs::a_volume_between_two_steps_is_trimmed_by_the_gain`

#### Scenario: A steep curve at the bottom
- **WHEN** a device's steps 1 to 5 play at -60, -55, -50, -20 and 0 dB, and a bell is at 25 %
- **THEN** it sets step 4 (step 2 by position plays at -55 dB, quieter than the -45 dB the bell needs) and plays 25 dB below it
- **TEST** `meditate-core/src/bell_volume.rs::the_curve_can_only_raise_the_step`

#### Scenario: A quiet bell while a louder one rings
- **WHEN** a bell at 40 % starts while a bell at 100 % holds the stream at step 5 of that curve (-40 to 0 dB)
- **THEN** the quiet bell's gain at step 5 is 24 dB down, so it still plays at -24 dB
- **TEST** `meditate-core/src/bell_volume.rs::a_quieter_bell_keeps_its_level_under_a_louder_one`

#### Scenario: A report that isn't a curve
- **WHEN** the report is missing (before Android 9), has the wrong length, holds NaN, or falls from step to step
- **THEN** the steps are spread evenly over 40 dB
- **TEST** `meditate-core/src/bell_volume.rs::a_report_that_is_not_a_curve_falls_back_to_even_steps`

#### Scenario: The alarm volume comes back
- **WHEN** a bell rings and ends, and the user did not touch the alarm volume meanwhile
- **THEN** the alarm volume is what it was before
- **MANUAL** on the phone, set the alarm volume to 3 of 7, ring a bell at 100 %: the system alarm slider is back at 3 afterwards

#### Scenario: The slider changes the loudness on the device
- **WHEN** a bell's volume slider is dragged from 0 % to 100 % with the preview ringing
- **THEN** the bell gets clearly louder, on the FP5 as before
- **MANUAL** on the FP5, and on the tablet or by the reporter of #8

### Requirement: A touched volume slider holds the page still
While a finger rests on a bell's volume slider, the page SHALL not scroll, so a drag that drifts up or down keeps moving the slider.

#### Scenario: A drag that drifts up and down
- **WHEN** on the setup page or in the interval bell editor a finger lands on a volume slider and moves sideways and up or down, then lifts, and a swipe then starts beside the slider
- **THEN** the slider follows the finger sideways, the page does not move while the finger is down nor when it lifts, the value where it lifts is saved, and the swipe beside the slider scrolls the page
- **TEST** `meditate-android/src/app.rs::a_touched_volume_slider_holds_the_page_still`

#### Scenario: The same drag on the FP5
- **WHEN** on the FP5 a finger lands on a bell's volume slider in the Timer setup and in the interval bell editor, drags left and right while drifting up and down, then lifts; then swipes up beside the slider
- **THEN** the slider follows sideways and never snaps back, the page stays still while the finger is down and does not jump or glide when it lifts, and the later swipe scrolls
- **MANUAL** touch handover between slider and page only happens on the phone

### Requirement: On Android bells play as media unless set to play as an alarm
On Android, every bell and volume preview SHALL play as media, where music would play: only in connected headphones, else on the speaker, at a media step the app sets for the bell's volume and puts back afterwards. With "Play Bells as Alarm" on in Preferences (default off) they SHALL play as an alarm, which rings on every device, aimed at the same headphones media would play on, so with headphones they ring only there too (from Android 9; before it, on the speaker and the headphones at once); without headphones on the speaker.

#### Scenario: The switch until set and after it
- **WHEN** the setting was never written; it was turned on; it holds text that isn't true or false; it was turned off
- **THEN** bells play as media, as an alarm, as media, as media
- **TEST** `meditate-core/src/settings_keys.rs::bells_play_as_an_alarm_once_turned_on`

#### Scenario: The headphone slider stops at the hearing-safety step
- **WHEN** a device has media steps 0 to 15, its headphone curve plays at -60 dB to 0 dB evenly, and bells are at 0 %, 50 % and 100 %
- **THEN** they set media steps 1, 6 and 10 (index 10 is Android's default hearing-safety step), never above 10; a device with 30 media steps stops at 10 too
- **TEST** `meditate-core/src/bell_volume.rs::the_headphone_slider_stops_at_the_hearing_safety_step`

#### Scenario: Which stream and curve a bell uses
- **WHEN** the levels are worked out for a bell at 50 % from an alarm curve, a speaker media curve and a headphone media curve
- **THEN** each level comes from its own curve: the alarm step from the alarm curve, the speaker media step from the speaker's media curve, the headphone step from the headphone curve capped at the safe step (which stream is used is checked in the player's source check below)
- **TEST** `meditate-android/src/alarm_volume.rs::a_bell_takes_the_level_of_where_it_plays`

#### Scenario: The media path in the player
- **WHEN** a bell or preview plays with the switch off
- **THEN** it plays with media audio attributes, the media stream is held at its step like the alarm stream and put back when nothing rings (also after a crash), and it stops when its output changes (headphones pulled or plugged in); the step is put back on the output it was set on, and only while that output is current
- **TEST** `meditate-android/src/alarm_volume.rs::a_media_bell_holds_the_media_step_and_puts_it_back`

#### Scenario: The alarm path in the player
- **WHEN** a bell or preview plays with the switch on
- **THEN** it plays with alarm audio attributes at the alarm step as before, is aimed at the headphones media plays on when there are any (else Android's own alarm route; only alarm players are aimed, media keeps Android's own route), and stops when its output changes (headphones pulled or plugged in), like a media bell
- **TEST** `meditate-android/src/alarm_volume.rs::an_alarm_bell_plays_only_in_the_headphones`

#### Scenario: The Bells group in Preferences
- **WHEN** the Sound page of Preferences is opened on Android; the switch is turned on; the app is restarted
- **THEN** a Bells group at the top of the page shows the explanation under its heading and the switch off; on after the tap; still on after the restart; on Linux there is no such row
- **TEST** `meditate-android/src/app.rs::the_bells_group_holds_the_alarm_switch`; Android **MANUAL** on the FP5 for the layout at 360 px in German

#### Scenario: Bells on the FP5, as media and as an alarm
- **WHEN** the switch is off and a session with a starting, interval and end bell runs with wired headphones, with Bluetooth headphones, with none; headphones are pulled while a bell rings, and plugged in while one rings on the speaker; the switch is on and the same is done again
- **THEN** with headphones the bells ring only there and the speaker stays silent; without headphones they ring on the speaker; the same preset rings equally loud each time; the media volume is back where it was after each bell; pulling or plugging in headphones stops the bell, and both outputs' media volume is back afterwards; switched on, the same holds as an alarm, at the alarm volume, which is back where it was after each bell
- **MANUAL** on the FP5: routing and loudness only exist on a device

### Requirement: A Bluetooth bell can wake its output first
With "Wake-up Lead-in for Bluetooth" on, every bell and preview whose output is a Bluetooth device SHALL be preceded by a soft noise for the set length and a fixed 0.05 s of silence counted from where the noise really finished playing; on Android on the bell's own stream and output (media, or the alarm aimed at the headphones), on Linux when the default output is a Bluetooth sink. Other outputs get no lead-in.

#### Scenario: The lead-in sound
- **WHEN** the lead-in is built for 100 ms at 48000 Hz
- **THEN** it holds 4800 stereo frames of noise, never above 1000 of 32768 and starting and ending at 0 (20 ms fades), then 2400 frames of silence; the same length always gives the same samples, and its WAV holds exactly them
- **TEST** `meditate-core/src/lead_in.rs::the_lead_in_is_noise_then_a_short_silence`

#### Scenario: Which Linux output is Bluetooth
- **WHEN** a sink's properties have `device.api` "bluez5"; "bluez" (PulseAudio); a `node.name` "bluez_output.XX.1"; "bluez_sink.XX.a2dp_sink"; `device.api` "alsa" with `node.name` "alsa_output.pci"; none
- **THEN** Bluetooth, Bluetooth, Bluetooth, Bluetooth; not, not
- **TEST** `meditate-core/src/lead_in.rs::a_bluez_sink_counts_as_bluetooth`

#### Scenario: The player on Android
- **WHEN** a bell or preview starts with the lead-in on and its output is a Bluetooth device
- **THEN** the noise plays on a track with the bell's audio attributes, aimed at that device, at the bell's step; the bell starts when the track's playback reaches its end (noise and silence played), a bell due while a lead-in on the same output runs waits for that end and gets no noise; the track lives while any bell waits on it (a stopped preview's player leaves it; previews never play during a session on Android, so a preview stop stops all audio as before); stop and the output changing end it; a refused aim is logged; the bell starts at the planned time plus 5 s if the marker never comes (a cold link stalls the track); wired, USB and the speaker start at once
- **TEST** `meditate-android/src/alarm_volume.rs::a_bluetooth_bell_waits_for_its_lead_in`

#### Scenario: The vibration waits for the sound
- **WHEN** a session bell with sound and vibration rings with a lead-in
- **THEN** the vibration waits as long as the sound (the planned wait, or what is left of a running lead-in), on Android and on Linux; a Stop meanwhile drops it
- **TEST** `meditate-android/src/app.rs::a_bell_vibrates_when_its_sound_starts`; `meditate-gtk/src/sound.rs::the_lead_in_plays_before_a_bluetooth_bell`

#### Scenario: The player on Linux
- **WHEN** a bell or preview starts with the lead-in on and the default sink is Bluetooth
- **THEN** core's noise plays first and the bell starts at the noise's end of stream (its silence included), or 5 s after the planned end if that never comes; a bell due meanwhile waits for it; Stop cancels both; closing a chooser drops only its preview; another sink starts the bell at once; not finding the default sink is logged; finding the default sink asks the sound server only, so it never waits for a sleeping sound card and the window never stalls
- **TEST** `meditate-gtk/src/sound.rs::the_lead_in_plays_before_a_bluetooth_bell`

#### Scenario: The Linux default sink among the sound server's devices
- **WHEN** the sound server lists a Bluetooth microphone as the default input and the built-in speakers as the default output; the Bluetooth headphones as the default output next to the built-in speakers; no device marked default
- **THEN** not Bluetooth; Bluetooth; no default sink found (logged, the bell starts at once)
- **TEST** `meditate-core/src/lead_in.rs::only_the_default_sink_decides_the_lead_in`

#### Scenario: A bell in the Linux sandbox with the HDMI audio asleep
- **WHEN** the laptop runs the app without a PipeWire connection (as in the Flatpak), the lead-in is on, and Test is played after 60 s of silence, three times
- **THEN** the window never stalls (before: 2 s each time, the HDMI audio of the graphics card waking); the GStreamer log shows no ALSA probing
- **MANUAL** a sleeping sound card exists only on real hardware

#### Scenario: On the devices
- **WHEN** the FP5 with the Bluetooth box, media and then "Play Bells as Alarm", lead-in off then on at 0,10 s and 1,00 s, Test tapped after 60 s of silence, a Timer session with interval bells, a Box Breath session with sound cues; the laptop with the box
- **THEN** off: the asleep box swallows the woodblock; on and set right: only the bell is heard, the phone speaker silent on both channels; the bell rings late by the set time; vibration with the sound; Stop during the hiss ends both
- **MANUAL** routing, waking and timing exist only on a device

### Requirement: A random bell that can ring before the end does
In a countdown, a repeating bell's ring whose earliest time lies before the end SHALL ring before the end, anywhere from its earliest time to the end.

#### Scenario: The last window reaches past the end
- **WHEN** a 30 minute Timer has a bell every 5 min ±1 min
- **THEN** its sixth ring, planned at 30:00, rings between 29:00 and the end, for every draw
- **TEST** `meditate-core/src/bells.rs::a_ring_that_can_come_before_the_end_does`

#### Scenario: Without jitter nothing changes at the end
- **WHEN** a 30 minute Timer has a bell every 5 min without jitter
- **THEN** it rings at 5, 10, 15, 20 and 25 minutes, and not at 30:00
- **TEST** `meditate-core/src/bells.rs::a_ring_that_can_come_before_the_end_does`

### Requirement: The bundled Kansho bell has one name everywhere
The bundled Kansho bell SHALL be called "Kansho" in both apps and stay so after a sync, without sending anything; a name the user gave it, other than "Kanshō", is kept.

#### Scenario: A laptop that stored "Kanshō" updates
- **WHEN** a database holds the bundled bell as "Kanshō" and opens with this version
- **THEN** it is "Kansho", nothing is sent, and a synced phone shows "Kansho" too
- **TEST** `meditate-core/src/db/seeds.rs::the_bundled_kansho_bell_drops_its_macron_once`

#### Scenario: A laptop that stored "Kanshō" and ran Wipe Local updates
- **WHEN** the bundled bell is "Kanshō" with no sync history left for it, and the database opens with this version
- **THEN** it is "Kansho" and nothing is sent
- **TEST** `meditate-core/src/db/seeds.rs::a_kansho_bell_without_events_drops_its_macron_too`

#### Scenario: The user types the old spelling
- **WHEN** the user renames the bundled bell to "Kanshō"
- **THEN** it stays "Kansho" and nothing is sent
- **TEST** `meditate-core/src/db/seeds.rs::typing_kansho_with_its_macron_sends_nothing`

#### Scenario: The user renamed the bell
- **WHEN** the bundled bell is named "Temple" by the user and the database opens with this version
- **THEN** it stays "Temple"
- **TEST** `meditate-core/src/db/seeds.rs::a_user_name_on_the_kansho_bell_stays`

### Requirement: After a suspend only the latest missed fixed bell rings
When a device wakes from a suspend past several fixed bells, the session SHALL ring only the latest of them and leave the earlier ones unheard.

#### Scenario: Three fixed bells slept through
- **WHEN** a 60 minute Timer with fixed bells at 10, 20 and 30 minutes is suspended at 5 minutes and woken at 35
- **THEN** one bell rings; the 30 minute bead is filled, the 10 and 20 minute beads stay hollow, and the counter reads "1 of 3"
- **TEST** `meditate-core/src/session/mod.rs::after_a_suspend_only_the_latest_missed_fixed_bell_rings`

### Requirement: The Bells count leaves out bells that can't ring at the set length
The Timer's Bells subtitle and the main Bells row SHALL count only the enabled bells that can ring before the end at the Timer's set length and that the Timer's signal setting does not mute.

#### Scenario: A 10 minute Timer, then 40 minutes
- **WHEN** the enabled bells are fixed at 5 minutes, fixed at 30 minutes, every 15 minutes and 20 minutes before the end, and the Timer is set to 10 minutes; then to 40 minutes
- **THEN** the count is 1; then 4
- **TEST** `meditate-core/src/bells.rs::the_bell_count_leaves_out_bells_that_cannot_ring`

#### Scenario: A bell the Timer's signal setting mutes
- **WHEN** a sound-only fixed bell at 5 minutes and a vibration-only one at 6 minutes are enabled, and the Timer's signal setting is vibration only
- **THEN** the Bells count is 1, and a session shows one bead and "0 of 1"
- **TEST** `meditate-core/src/session/settings.rs::a_muted_bell_is_left_out`

#### Scenario: The length or the signal setting changes on the Setup page
- **WHEN** on either app the Timer length goes from 40 to 10 minutes with the bells above (on the main screen or the Session page), or the Timer's signal setting changes so a bell is muted
- **THEN** the main Bells row and the Bells page's count show the new number at once, and an open Manage Bells (its start bar sets the length too) greys or frees its bells at once
- **MANUAL** the refresh is UI wiring; checked on the laptop and the phone

### Requirement: Manage Bells greys out a bell that can't ring
Manage Bells SHALL show a switched-on bell that can't ring at the Timer's set length, or that the Timer's signal setting mutes, as off and greyed, without changing the saved switch, as it does for a bell timed from the end in Stopwatch.

#### Scenario: A 10 minute Timer
- **WHEN** a switched-on fixed bell at 30 minutes, a switched-on fixed bell at 5 minutes and a switched-off fixed bell at 5 minutes are listed with the Timer at 10 minutes
- **THEN** the 30 minute bell is off and greyed, the switched-on 5 minute bell is on, and the switched-off one is off and can be switched on
- **TEST** `meditate-core/src/bells.rs::a_bell_that_cannot_ring_is_greyed_off`

### Requirement: The Bells row names only bells that ring
The main Bells row SHALL leave out a starting bell, an end bell or Box Breath phase cues that the mode's signal setting mutes.

#### Scenario: Sound-only bells under a vibration-only setting
- **WHEN** the Timer has a sound-only starting and end bell and its signal setting is vibration only
- **THEN** the main Bells row names neither
- **TEST** `meditate-core/src/preset_config.rs::bells_summary_leaves_out_muted_bells`

### Requirement: A preset counts only the bells that ring
A preset's subtitle SHALL count only the switched-on bells that can ring at the preset's length and under its signal setting.

#### Scenario: A 10 minute preset
- **WHEN** a 10 minute Timer preset carries switched-on fixed bells at 5, 15 and 20 minutes, and one at 6 minutes that is sound-only while the preset's signal setting is vibration only
- **THEN** its subtitle counts 1 bell
- **TEST** `meditate-core/src/format.rs::a_preset_counts_only_bells_that_can_ring`

### Requirement: An unreadable sound library is not shown as missing sounds
When the sounds or patterns can't be read, bell rows SHALL show no sound or pattern name instead of "Missing", and the page SHALL show "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." once per refresh.

#### Scenario: A name read fails in core
- **WHEN** a bell's sound or pattern name is looked up and the read fails
- **THEN** the lookup returns the error, not "Missing"
- **TEST** `meditate-core/src/bells.rs::a_name_read_that_fails_is_an_error`

#### Scenario: The library is locked while the laptop's bell rows refresh
- **WHEN** the Interval Bells list or Setup's bell rows refresh and the sound library can't be read
- **THEN** no row says "Missing", the names are empty, and one "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." shows
- **TEST** `meditate-gtk/src/bells.rs::an_unreadable_sound_library_says_so_once`

#### Scenario: The library is locked while the phone's bell rows refresh
- **WHEN** the Interval Bells list or Setup's bell rows refresh on the phone and the sound library can't be read
- **THEN** no row says "Missing", the names are empty, and one "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." shows
- **TEST** `meditate-android/src/app.rs::an_unreadable_sound_library_says_so_once`

### Requirement: A new interval bell is saved in one write
A new interval bell SHALL be stored with all its settings, its volume included, in one write that sends one change to other devices.

#### Scenario: A new bell with a changed volume
- **WHEN** a new interval bell is saved with a volume of 80
- **THEN** one bell exists with volume 80 and one change is queued for sync
- **TEST** `meditate-core/src/db/interval_bells.rs::a_new_bell_with_its_volume_is_one_change`

#### Scenario: Save on the phone's new-bell editor
- **WHEN** the user creates a bell on the phone, moves its volume and taps Save
- **THEN** exactly one new bell is in the list, with that volume
- **TEST** `meditate-android/src/app.rs::a_new_bell_with_a_changed_volume_is_saved_once`

#### Scenario: A preset brings back a bell the list no longer has
- **WHEN** a preset whose bell was deleted is applied
- **THEN** the bell is added with the preset's volume in one change
- **TEST** `meditate-core/src/preset_config.rs::a_readded_preset_bell_is_one_change`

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

### Requirement: A WAV bell imported on the phone stays a WAV
A bell sound imported on the phone SHALL be stored under the extension and type of what it holds: a WAV or OGG file as itself, anything else converted to OGG.

#### Scenario: A WAV, an OGG and an MP3 bell
- **WHEN** the phone imports "Chime.wav", "Bowl.ogg" and "Gong.mp3" as bell sounds
- **THEN** they are stored as `<uuid>.wav` with type `audio/wav`, `<uuid>.ogg` with `audio/ogg` and `<uuid>.ogg` with `audio/ogg`, and a guided "Talk.wav" is stored as `<uuid>.ogg`
- **TEST** `meditate-android/src/app.rs::a_wav_bell_import_keeps_its_wav_name`

#### Scenario: The WAV bell plays and syncs
- **WHEN** a WAV bell imported on the phone is previewed there and on a synced laptop
- **THEN** it plays on both
- **MANUAL** on the FP5 with a WAV file and a synced Linux app: audio playback can't run on the host

### Requirement: Deleting a sound stops its preview
Deleting a bell sound that is previewing SHALL stop the preview, in both apps.

#### Scenario: Delete while it plays
- **WHEN** sound "a" is previewing and "a" is deleted, or sound "b" is previewing and "a" is deleted
- **THEN** the preview of "a" stops and its button shows Play; the preview of "b" keeps playing
- **TEST** `meditate-core/src/preview.rs::deleting_a_sound_stops_only_its_own_preview`

#### Scenario: Linux stops it before the delete, also after the list was rebuilt
- **WHEN** the user previews a sound, renames another one (the list rebuilds), and deletes the previewing sound
- **THEN** its preview is stopped first, also when the delete then fails
- **TEST** `meditate-gtk/src/sounds.rs::the_sound_delete_stops_its_preview_first`

#### Scenario: The phone stops it before the delete
- **WHEN** the user confirms deleting a sound on the phone
- **THEN** its preview is stopped first, also when the delete then fails
- **TEST** `meditate-android/src/app.rs::a_deleted_bell_takes_its_file`

### Requirement: An audio import that fails says so in plain words
When importing a bell sound or a guided file fails for an unexpected reason, both apps SHALL show "Couldn't import this file. Try another audio file." and keep the technical message for Diagnostics.

#### Scenario: GStreamer refuses the file (Linux)
- **WHEN** a bell or guided import, or the guided picker's check, fails with an unexpected error, or its worker dies
- **THEN** the toast says "Couldn't import this file. Try another audio file." with no technical text, and a file without audio still says "This file has no audio track. Pick an audio file."
- **TEST** `meditate-gtk/src/sound.rs::an_unexpected_audio_error_says_import_failed`

### Requirement: Picking a bell sound doesn't block the window
On Linux, picking a sound file SHALL open the name dialog without probing it first; a file without audio is refused by the conversion, and a file whose size can't be read is refused with "Couldn't import this file. Try another audio file.".

#### Scenario: A file whose size can't be read
- **WHEN** the size check meets a path it can't read
- **THEN** it refuses the file, instead of counting it as 0 bytes
- **TEST** `meditate-gtk/src/sounds.rs::a_sound_file_whose_size_cant_be_read_is_refused`

#### Scenario: A video without sound
- **WHEN** a video-only file is imported as a bell sound
- **THEN** the conversion fails with `NoAudioTrack` ("This file has no audio track. Pick an audio file.")
- **TEST** `meditate-gtk/src/sounds.rs::bell_transcode_of_video_only_mp4_is_no_audio_track`

### Requirement: The bell error notice is used up only when shown
On Linux, "Couldn't play the bell sound. Check the sound output, or pick another sound." SHALL count as shown for the session only once it was posted.

#### Scenario: No window to post on
- **WHEN** a bell fails while no main window exists
- **THEN** the notice is not counted, so the next failure with a window shows it
- **TEST** `meditate-gtk/src/sound.rs::the_bell_error_notice_counts_only_when_posted`

### Requirement: The lead-in check doesn't hold up a bell
On Linux with the lead-in on, a bell SHALL use the last known answer to "is the output Bluetooth", refreshed off the main thread at start and after each bell; only with no answer yet is it asked on the spot.

#### Scenario: A known answer
- **WHEN** an answer is known and a bell rings
- **THEN** the bell uses it without asking the devices, and a refresh starts in the background
- **TEST** `meditate-gtk/src/sound.rs::a_bell_uses_the_last_bluetooth_answer`

#### Scenario: Switching to headphones
- **WHEN** Bluetooth headphones are connected during a session with interval bells
- **THEN** from the second bell after the switch on, each bell has its lead-in
- **MANUAL** on Linux with Bluetooth headphones: audio output can't be checked on the host

### Requirement: Closing Preferences stops the Bluetooth test sound
On Linux, closing Preferences SHALL stop the lead-in test sound.

#### Scenario: Close while it plays
- **WHEN** the Bluetooth test plays and Preferences closes
- **THEN** the preview slot is empty
- **TEST** `meditate-gtk/src/preferences.rs::closing_preferences_stops_the_test_sound`

### Requirement: An interval bell's title is one sentence translators can reorder
A recurring bell's title with a jitter, a step or both SHALL be one translated sentence per case, reading in English "Every 120 s ±1 min, +5 s" (Android: "+/-"), in all nine languages of both apps.

#### Scenario: A bell with jitter and step in English
- **WHEN** a recurring bell rings every 120 s with 1 min jitter and a 5 s step
- **THEN** its title on Linux reads "Every 120 s ±1 min, +5 s"
- **TEST** `meditate-gtk/src/bells.rs::bell_title_names_time_jitter_and_step_with_their_units`

#### Scenario: The sentences are translated on Linux
- **WHEN** the Linux app runs in any of the nine languages
- **THEN** the three title sentences are translated in it
- **TEST** `meditate-gtk/src/i18n.rs::every_language_translates_every_text`

#### Scenario: The sentences are translated on the phone
- **WHEN** the phone runs in any of the nine languages
- **THEN** the three title sentences are translated in it
- **TEST** `meditate-android/src/app.rs::ui_text_is_translated_whole`

### Requirement: The user's alarm step comes back after the bells
On Android, the first bell that raises a stream SHALL remember the user's step, and once the stream's last bell ends SHALL put it back, but only while the stream is still at the step the app set.

#### Scenario: A bell raises and ends
- **WHEN** the alarm is at step 3, a bell needing step 6 starts and ends
- **THEN** step 3 is saved before step 6 is set, and step 3 is set again at the end
- **TEST** `meditate-android/src/alarm_volume.rs::the_users_step_comes_back_after_the_bell`

#### Scenario: The user moves the volume while a bell rings
- **WHEN** a bell set step 6 and the user moves the stream to step 4 before it ends
- **THEN** the app no longer sets the stream while it rings, and leaves step 4 at the end
- **TEST** `meditate-android/src/alarm_volume.rs::a_step_the_user_moved_stays`

#### Scenario: The app died while a bell rang
- **WHEN** the app starts and the stream is still at the step the app saved as set, with the user's step saved
- **THEN** the user's step is put back; when the stream is elsewhere, nothing changes
- **TEST** `meditate-android/src/alarm_volume.rs::a_crash_leftover_is_put_back_at_start`

#### Scenario: A crash leftover is not taken for the user's step
- **WHEN** a bell raises while the stream is still at a step a crashed run set
- **THEN** the step saved from that run stays the one put back
- **TEST** `meditate-android/src/alarm_volume.rs::a_leftover_set_step_is_not_saved_as_the_users`

#### Scenario: Media moves to another output while a bell rings
- **WHEN** a bell plays as media and the headphones are unplugged while it rings
- **THEN** the app stops setting the stream until the bells end
- **TEST** `meditate-android/src/alarm_volume.rs::an_output_change_takes_the_stream_over`

### Requirement: A tapped interval bell switch stays
On the phone, switching an interval bell on or off SHALL update its row in place, so the tapped switch stays and finishes its movement.

#### Scenario: Turning an interval bell off
- **WHEN** the user taps an interval bell's switch
- **THEN** the list is updated in place, not built anew, and the bell's stored state is the switch's
- **TEST** `meditate-android/src/app.rs::interval_bells_have_an_on_off_switch`

### Requirement: A failed sound or pattern name read is logged once
On the phone, when the sound or pattern names can't be read, the failure SHALL be written to the diagnostics log once per "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." notice, when that notice starts, not once per row.

#### Scenario: A damaged database
- **WHEN** the Bells page shows ten rows and every name read fails
- **THEN** the log has one "bells.names" line, not one per row
- **TEST** `meditate-android/src/app.rs::an_unreadable_sound_library_says_so_once`

### Requirement: One sound preview at a time on the phone
On the phone, starting a sound preview in the sound chooser or on a Volume row SHALL stop the other one and take away its Stop.

#### Scenario: A chooser sound previews while a Volume row rings
- **WHEN** a Volume row's bell rings in the interval bell editor and the user opens its sound chooser and previews a sound
- **THEN** only the chooser's sound plays, and the Volume row no longer shows Stop
- **TEST** `meditate-android/src/app.rs::previews_on_one_output_stop_each_other`

### Requirement: A held bell time on Linux is saved once it rests
On Linux, the bell page's Time, Jitter and Step rows SHALL save once the number has rested for 400 ms (a switch between s and min included), and at once when the page closes or a chooser opens on it with a number still waiting.

#### Scenario: Holding + on an interval bell's Time
- **WHEN** an interval bell's Time is stepped from 5 to 15 faster than 400 ms apart, then rests
- **THEN** the bell is written once, with 15, and the Setup page is told once
- **TEST** `meditate-gtk/src/bells.rs::a_held_bell_time_is_saved_once_it_rests`

#### Scenario: The page closed while the number still moves
- **WHEN** Time is changed and the page is left within 400 ms
- **THEN** the new Time is saved
- **TEST** `meditate-gtk/src/bells.rs::a_held_bell_time_is_saved_once_it_rests`

### Requirement: A bell file without an extension is converted on Linux too
The Linux app SHALL store a bell sound file without an extension converted to OGG, as the phone does.

#### Scenario: An m4a bell named without an extension
- **WHEN** the user imports an AAC file named "bowl" as a bell sound
- **THEN** it is stored as `<uuid>.ogg` with type `audio/ogg` in the sounds folder
- **TEST** `meditate-gtk/src/sounds.rs::a_bell_file_without_an_extension_is_converted`

### Requirement: A bell's Sound and Pattern rows open on a click, with no warning
On the laptop, a click on a bell's Sound or Pattern row SHALL open its chooser, and showing a bell block SHALL leave no libadwaita warning about a row placed outside a list (GNOME 51), in light and dark style alike.

#### Scenario: Setup's bells on GNOME 51 (laptop)
- **WHEN** the Bells page shows a bell block and the user clicks its Sound row
- **THEN** the sound chooser opens, and each Sound, Volume and Pattern row sits in a list of its own, on the card's colour
- **TEST** `meditate-gtk/src/timer/bell_rows.rs::a_bells_rows_sit_in_lists_inside_their_revealers`

### Requirement: Interval bell rows show the volume
Each row in the Interval Bells list SHALL show its bell's volume after the sound name, so bells that differ only in volume can be told apart.

#### Scenario: A bell ringing "My Chime" at 80% (laptop)
- **WHEN** the Interval Bells list shows a bell ringing "My Chime" at 80%
- **THEN** its row reads "My Chime · 80%" under the title
- **TEST** `meditate-gtk/src/bells.rs::bell_pages_reread_names_when_shown`

#### Scenario: The same on the phone
- **WHEN** the Interval Bells list is shown on the phone
- **THEN** each row reads the sound name, " · " and the volume in percent
- **TEST** `meditate-android/src/app.rs::interval_bell_rows_name_their_volume`

### Requirement: A number in an interval bell row stays with what follows it
In the Interval Bells list, a number in a row's title or its volume SHALL stay on one line with the unit after it ("120 Sek.", "120. minucie", "80 %"), in every language of both apps; a language that puts the unit first ("minuto 5") is outside this.

#### Scenario: A German title and volume at phone width
- **WHEN** a row reads "Alle 120 Sek. +/-1 Min., +5 Sek." and "… · 80 %", and the line has to wrap
- **THEN** it wraps between words, never between a number and its unit
- **TEST** `meditate-core/src/format.rs::a_number_keeps_its_unit_on_one_line`

#### Scenario: A title with a jitter and a step (laptop)
- **WHEN** a bell rings every 120 s with 1 min jitter and a 5 s step
- **THEN** its title keeps "120 s", "1 min" and "5 s" each on one line
- **TEST** `meditate-gtk/src/bells.rs::bell_title_names_time_jitter_and_step_with_their_units`

#### Scenario: A sound name with a number keeps its own breaks (laptop)
- **WHEN** the sound "Our Chime 2" rings at 80%
- **THEN** the row reads "Our Chime 2 · 80%", the name as the user wrote it; only the volume is kept together
- **TEST** `meditate-gtk/src/bells.rs::bell_pages_reread_names_when_shown`

#### Scenario: The same on the phone
- **WHEN** the phone shows the Interval Bells list
- **THEN** its titles and lines keep each number with what follows
- **TEST** `meditate-android/src/app.rs::interval_bell_rows_name_their_volume`
