# Vibration

## Purpose
Bells and Box Breath cues can vibrate on devices with a vibration
motor (the Librem 5 through feedbackd, Android phones). This area
says when a running vibration is kept, replaced or stopped.

## Requirements

### Requirement: A bell without vibration leaves a running vibration alone
On Linux, a bell that only plays a sound SHALL NOT stop a vibration that is already playing.

#### Scenario: A vibration bell and a sound-only bell at the same moment
- **WHEN** two bells are due at 10:00, one set to Vibration and one to Sound
- **THEN** the sound plays and the vibration plays in full
- **TEST** `meditate-gtk/src/vibration.rs::a_bell_without_vibration_keeps_the_running_one`

#### Scenario: Pausing during a vibration
- **WHEN** a long vibration is playing and the user pauses or stops the session
- **THEN** the vibration stops
- **MANUAL** on the Librem 5, start a 1-minute session whose starting bell has a long pattern, press Pause during it; the motor stops (feedbackd can't run on the host)

### Requirement: A replaced vibration sends nothing more
On Linux, when a new vibration replaces one that is still playing, the old one SHALL send no further parts of its pattern.

#### Scenario: A long pattern replaced by the next bell
- **WHEN** a pattern longer than one part is playing and another bell's vibration starts
- **THEN** only the new pattern plays to its end; no part of the old one interrupts it
- **TEST** `meditate-gtk/src/vibration.rs::a_replaced_pattern_sends_no_more_parts`

#### Scenario: Previewing another pattern
- **WHEN** a long pattern's preview is playing in the Vibrations list or the pattern editor and the user previews another one
- **THEN** only the second preview plays
- **TEST** `meditate-gtk/src/vibration.rs::a_replaced_pattern_sends_no_more_parts`

### Requirement: A pattern write that fails says so
A failed vibration pattern delete, rename Undo or delete Undo SHALL show "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." or "Couldn't save. Try again in a moment; if it keeps failing, free up storage." in place of any success message or Undo.

#### Scenario: Delete fails on the laptop
- **WHEN** the user deletes a pattern and the write fails
- **THEN** "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows instead of "Deleted · Undo", and the pattern stays listed
- **TEST** `meditate-gtk/src/db/mod.rs::no_write_result_is_dropped`

#### Scenario: Delete fails on the phone
- **WHEN** the user confirms deleting a pattern and the write fails
- **THEN** "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows and the pattern stays listed
- **TEST** `meditate-android/src/app.rs::failed_dialog_writes_say_so_and_close`

### Requirement: Editing a pattern keeps what was stored
Opening a vibration pattern in the editor SHALL show its stored points and chart kind unchanged, also on a phone without amplitude control; only points the user drags there round to off or full.

#### Scenario: A Line pattern is opened and saved unchanged on a phone without amplitude control
- **WHEN** "Wave" (Line, 0.3, 0.6, 0.9) is opened in the phone's editor and saved without a change
- **THEN** it is still Line 0.3, 0.6, 0.9, on this phone and after a sync on every other device
- **TEST** `meditate-android/src/app.rs::editing_a_pattern_loads_its_stored_points_and_kind`

#### Scenario: The FP5 keeps a pattern through Edit and Save
- **WHEN** on the FP5 a custom Line pattern with soft points is opened, renamed and saved
- **THEN** reopening it shows the same soft curve and Line, under the new name
- **MANUAL** the FP5 is the phone without amplitude control; ui.rs only runs on Android

### Requirement: Save keeps a typed Duration and Points
Saving in the phone's vibration editor SHALL first apply a Duration or Points value that was typed but not yet confirmed, so the saved pattern is the one on screen.

#### Scenario: Points typed and Save tapped at once
- **WHEN** 12 is typed into Points of a 7-point pattern and Save is tapped without leaving the field
- **THEN** the pattern is saved with 12 points
- **TEST** `meditate-android/src/app.rs::vibration_save_applies_typed_duration_and_points_first`

#### Scenario: A shorter Duration typed and Save tapped at once
- **WHEN** 1.0 s is typed into Duration of a 20-point pattern and Save is tapped without leaving the field
- **THEN** the pattern is saved with no more points than 1.0 s allows
- **TEST** `meditate-android/src/app.rs::vibration_save_applies_typed_duration_and_points_first`

### Requirement: The vibration editor reaches every row
The phone's vibration editor SHALL scroll the part above the chart, so every row is reachable in landscape and split screen.

#### Scenario: The editor in landscape
- **WHEN** the vibration editor is opened with the phone in landscape
- **THEN** every row above the chart can be scrolled to and used
- **MANUAL** layout on a phone

### Requirement: Pattern chooser rows leave room for the name
Each row of the phone's pattern chooser SHALL show its controls as icon buttons in the laptop's order (check, play, edit, delete), so a long name in any language shows in full.

#### Scenario: A long German pattern name at 360 dp
- **WHEN** a custom pattern named "Sanftes Ansteigen am Morgen" is listed in German at 360 dp width
- **THEN** the full name shows, wrapped if needed, next to the play, edit and delete icons
- **MANUAL** layout on a phone

### Requirement: Undo after a pattern Save appears only for a change
After Save in the Linux vibration pattern editor, the app SHALL offer Undo only when the pattern changed.

#### Scenario: Saving a pattern without a change
- **WHEN** a pattern is saved with its own values, its points off by less than a millionth
- **THEN** the save reports no change and nothing is sent
- **TEST** `meditate-core/src/db/vibration_patterns.rs::saving_an_unchanged_pattern_reports_no_change`

#### Scenario: On the laptop, with and without a change
- **WHEN** the maintainer opens a pattern on the laptop, saves it once unchanged and once with one point moved
- **THEN** the Undo toast shows only after the moved point
- **MANUAL** the toast only shows in the running app

### Requirement: A bundled pattern is changed through a copy, on both apps
Each bundled vibration pattern row SHALL offer one Edit action in both apps, which opens the pattern editor on a new pattern copied from it (its curve, length and kind, named "<name> copy"); a bundled pattern itself SHALL NOT be renamed or edited.

#### Scenario: Editing "Pulse" on Linux
- **WHEN** the user taps the pencil on the bundled "Pulse" row in the Linux pattern chooser
- **THEN** the editor opens as "New Pattern" with Pulse's curve and the name "Pulse copy"; Save adds a new pattern and "Pulse" stays as it was; the row has no Rename
- **MANUAL** the GTK chooser row and editor page are walked by a person; core's insert is tested

#### Scenario: Editing "Pulse" on the phone
- **WHEN** the user taps the pencil on the bundled "Pulse" row on the phone
- **THEN** the same happens as on Linux, as it does today
- **MANUAL** the Slint chooser can't be driven from the host

### Requirement: A pattern preview stops when its page goes
On Linux, leaving the pattern chooser or the vibration editor (Back, Save, picking a pattern) SHALL stop its preview, as on the phone.

#### Scenario: Leave the chooser or the editor
- **WHEN** a pattern previews in the chooser or the editor (both use the one preview button) and the page is hidden, then hidden again
- **THEN** the pattern stops once and its button shows Play; the second hide stops nothing
- **TEST** `meditate-gtk/src/preview_button.rs::leaving_a_page_stops_its_preview`
- **TEST** `meditate-gtk/src/preview_button.rs::both_pattern_pages_stop_their_preview_when_left`

#### Scenario: On the device
- **WHEN** a 10 s pattern previews and the user taps Back
- **THEN** the vibration stops at once
- **MANUAL** on the Librem 5: vibration can't run on the host

### Requirement: A cancelled touch ends a point drag
When the system cancels a touch on the vibration editor's plot (a back swipe, the notification shade), the editor SHALL end the drag as if the finger lifted.

#### Scenario: The notification shade during a drag
- **WHEN** the user drags a point and the notification shade is pulled down
- **THEN** the drag ends and its preview stops
- **TEST** `meditate-android/src/app.rs::a_cancelled_touch_ends_the_drag`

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

### Requirement: One pattern preview at a time on the phone
On the phone, starting a pattern preview in the pattern chooser or the vibration editor SHALL stop the other one's preview and show Play on its button.

#### Scenario: The editor previews while a chooser row plays
- **WHEN** a pattern previews in the pattern chooser, the user opens the vibration editor and taps its Preview
- **THEN** only the editor's pattern vibrates, and the chooser's row shows Play again at once
- **TEST** `meditate-android/src/app.rs::previews_on_one_output_stop_each_other`

### Requirement: A pattern preview that can't vibrate says so
On the phone, a pattern preview SHALL say "Playback failed" and show Play when the phone did not vibrate, as on a device without a vibrator.

#### Scenario: A tablet without a vibrator
- **WHEN** the user taps Play on a pattern on a device whose vibrator refuses the pattern
- **THEN** "Playback failed" shows and the row shows Play, not Stop
- **TEST** `meditate-android/src/app.rs::a_preview_that_cannot_play_says_so`

### Requirement: Deleting a pattern stops its preview
On Linux, deleting a vibration pattern that is previewing SHALL stop the preview first and turn its button back to Play.

#### Scenario: Delete the pattern that vibrates
- **WHEN** pattern "a" previews in the pattern chooser and the user confirms deleting "a"
- **THEN** the vibration is cancelled before the delete and "a"'s button shows Play; with "b" previewing instead, "b" keeps going
- **TEST** `meditate-gtk/src/vibrations.rs::deleting_a_previewing_pattern_stops_it`
- **TEST** `meditate-gtk/src/vibrations.rs::a_pattern_preview_stops_before_its_delete`

#### Scenario: On the device
- **WHEN** a 10 s pattern previews on the Librem 5 and the user deletes it
- **THEN** the vibration stops at once
- **MANUAL** on the Librem 5: vibration can't run on the host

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

### Requirement: Vibration follows Play Bells as Alarm
On the phone, every vibration (bells, previews, the pulse after a session button) SHALL go out as a media vibration while "Play Bells as Alarm" is off, and as an alarm vibration while it is on, on every Android version. The text above the switch SHALL say that it covers vibration too.

#### Scenario: Alarm vibration off in Android, the switch off
- **WHEN** Android's "Alarm vibration" is off, "Play Bells as Alarm" is off, and a Vibration bell rings or a pattern preview plays
- **THEN** the phone vibrates (a media vibration), on Android 13 and newer and below it
- **TEST** `meditate-android/src/app.rs::vibrations_follow_the_alarm_switch`
- **MANUAL** emulator: `dumpsys vibrator_manager` shows Usage=MEDIA, status finished, for the start bell and for a 10 s end bell with the screen locked; also under Do Not Disturb (alarms only); and on the phone

#### Scenario: The switch on
- **WHEN** "Play Bells as Alarm" is on and a Vibration bell rings
- **THEN** it goes out as an alarm vibration, as before #32
- **TEST** `meditate-android/src/app.rs::vibrations_follow_the_alarm_switch`
- **MANUAL** emulator: `dumpsys vibrator_manager` shows Usage=ALARM

#### Scenario: The text above the switch
- **WHEN** Preferences is open in any of the ten languages
- **THEN** the text above "Play Bells as Alarm" says bells then play and vibrate on the alarm channel
- **TEST** `meditate-android/src/app.rs::the_bells_group_holds_the_alarm_switch`
- **TEST** `meditate-android/src/app.rs::ui_text_is_translated_whole`

### Requirement: A Line pattern changes its strength smoothly
Playback of a Line pattern SHALL change its strength every 40 ms to the exact value of the drawn line at that moment, on every device, and play a value below 5 % (half a grid step) as off, as a 0 % bar.

#### Scenario: A slow rise between two points
- **WHEN** a 10 s Line pattern with points 30 % and 100 % plays
- **THEN** each 40 ms piece plays the line's value at its middle, not a value rounded to 10 %
- **TEST** `meditate-core/src/vibration.rs::a_line_plays_its_exact_value_every_40_ms`

#### Scenario: A length that 40 ms does not divide
- **WHEN** a 950 ms Line pattern with points 0 % and 100 % plays
- **THEN** its pieces last 40 ms give or take 1 ms and add up to exactly 950 ms
- **TEST** `meditate-core/src/vibration.rs::a_line_keeps_its_exact_length`

#### Scenario: A line through zero, also on a phone that can only buzz fully
- **WHEN** a 10 s Line pattern 100 %, 0 %, 100 % plays, with or without the Librem 5 profile
- **THEN** it is off for about half a second around the dip, where the line is below 5 %
- **TEST** `meditate-core/src/vibration.rs::a_line_is_off_where_it_dips_to_zero`

#### Scenario: A long Line pattern handed from one call to the next
- **WHEN** a 10 s Line pattern plays on Linux, where each call to the vibration service holds at most ten pieces
- **THEN** each next call starts while the one before still has 200 ms to play, so a late call leaves no gap
- **TEST** `meditate-core/src/vibration.rs::a_long_line_hands_over_with_200_ms_to_spare`

#### Scenario: On the Librem 5
- **WHEN** the 10 s pattern 30 %, 100 % previews on a Librem 5, and plays as a session's end bell with the screen locked
- **THEN** the motor speeds up and slows down evenly, with no felt steps
- **MANUAL** feedbackd and the motor exist only on the phone; measure the motor speed with the phone's microphone and feel it

### Requirement: The Librem 5 plays every strength above zero
On a Librem 5, playback SHALL play every strength it does not play as off at 28 % plus 72 % of it, where its motor turns; other devices play the strength unchanged.

#### Scenario: A 10 % bar and a 0 % bar on the Librem 5
- **WHEN** a Bar pattern with points 10 %, 0 %, 100 % plays on a Librem 5
- **THEN** it plays 35.2 %, off, 100 %
- **TEST** `meditate-core/src/vibration.rs::the_librem_lifts_every_strength_above_zero`

#### Scenario: The same pattern on any other device
- **WHEN** the same pattern plays on a phone without a profile
- **THEN** it plays 10 %, off, 100 %
- **TEST** `meditate-core/src/vibration.rs::other_devices_play_the_strength_unchanged`

#### Scenario: Which machine is a Librem 5
- **WHEN** the kernel names the machine "Purism Librem 5r4", "Purism Librem 5 Evergreen", "Pine64 PinePhone", or nothing
- **THEN** the first two play with the Librem 5 profile, the others without
- **TEST** `meditate-core/src/vibration.rs::the_librem_is_recognised_by_its_machine_name`

#### Scenario: A rise from zero on the Librem 5
- **WHEN** a 4 s Line pattern 0 %, 100 %, 0 % previews on a Librem 5
- **THEN** the motor is felt from the start of the rise to the end of the fall, without a jolt
- **MANUAL** feedbackd and the motor exist only on the phone; measure with the phone's microphone and feel it
