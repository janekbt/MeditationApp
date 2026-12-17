# Presets

## Purpose
Presets store a mode's whole setup under a name, so the user can apply
it with one tap; they can be starred, renamed, overridden, deleted and
restored with Undo, and they sync between devices.

## Requirements

### Requirement: A preset write that fails says so
A failed preset write SHALL show "Couldn't save. Try again in a moment; if it keeps failing, free up storage." or "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." in place of any success message or Undo.

#### Scenario: Override while a sync holds the database (laptop)
- **WHEN** the user overrides a preset and the write fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows, no "overridden" message, and the preset keeps its old setup
- **TEST** `meditate-gtk/src/db/mod.rs::no_write_result_is_dropped`

#### Scenario: Delete fails on the phone
- **WHEN** the user deletes a preset and the write fails
- **THEN** "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows without Undo, the dialog closes and the preset stays listed
- **TEST** `meditate-android/src/app.rs::failed_dialog_writes_say_so_and_close`

#### Scenario: Override fails on the phone, then the user tries again
- **WHEN** an override fails and the user opens the dialog again
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." showed, and the dialog works on the second try
- **TEST** `meditate-android/src/app.rs::failed_dialog_writes_say_so_and_close`

### Requirement: A preset carries Auto-Finish
A preset SHALL save the mode's Auto-Finish switch and set it again when applied; a preset saved before Auto-Finish existed SHALL apply it as off.

#### Scenario: Save and apply
- **WHEN** a Timer preset is saved with Auto-Finish on, the switch is turned off, and the preset is applied
- **THEN** Auto-Finish is on again
- **TEST** `meditate-core/src/preset_config.rs::a_preset_keeps_auto_finish`

#### Scenario: A preset from an older version
- **WHEN** a preset whose stored setup has no Auto-Finish value (written by 26.10.1, or synced from it) is applied
- **THEN** it applies normally and Auto-Finish is off
- **TEST** `meditate-core/src/preset_config.rs::a_preset_from_before_auto_finish_applies_it_off`

#### Scenario: Hidden for a stopwatch, ignored for the active preset
- **WHEN** the Timer is set to stopwatch and a preset differs from Setup only in Auto-Finish
- **THEN** that preset still shows as active
- **TEST** `meditate-core/src/preset_config.rs::a_hidden_auto_finish_does_not_change_the_active_preset`

### Requirement: Only the widget starts a session from outside the app
On the phone, a preset or a guided file SHALL start from outside the app only through a tap on the home-screen widget, never through a command another app sends.

#### Scenario: Another app sends the widget's start command
- **WHEN** another app sends the widget's start command with a preset's or a file's id
- **THEN** no session starts, now or at the next launch
- **TEST** `meditate-android/src/app.rs::only_the_widget_can_start_a_preset`

#### Scenario: Tapping a starred preset in the widget
- **WHEN** the user taps a preset in the home-screen widget
- **THEN** the app opens and that preset's session starts
- **MANUAL** tap a widget row on the phone; the widget host can't run on the laptop

### Requirement: Editing a bell a preset uses leaves the preset's bell alone
Editing an interval bell that a saved preset uses SHALL put the edit into a new bell at the same place in the list, on or off as the old one was, and switch the old bell off unchanged; a bell no preset uses SHALL be changed in place.

#### Scenario: The bell was edited after the preset was saved
- **WHEN** a preset ringing a 5 min bell is saved, the bell is changed in Setup to 7 min with another sound and volume, and the preset is applied
- **THEN** the list holds the 5 min bell with its saved sound and volume, switched on, and the 7 min bell, switched off, and no other bell
- **TEST** `meditate-core/src/preset_config.rs::editing_a_preset_bell_makes_a_new_bell`

#### Scenario: A save that changes nothing
- **WHEN** a bell a preset rings is saved with every setting as it was
- **THEN** no bell is added
- **TEST** `meditate-core/src/preset_config.rs::a_save_without_changes_copies_nothing`

#### Scenario: Bells a preset keeps off, and Box Breath presets
- **WHEN** a bell is edited that the saved Timer presets keep switched off, or that only a Box Breath preset carries
- **THEN** it changes in place
- **TEST** `meditate-core/src/preset_config.rs::only_bells_a_preset_rings_are_copied`

#### Scenario: Further edits on the same page
- **WHEN** the new 7 min bell is edited again to 9 min
- **THEN** it changes in place: the list holds the 5 min bell and the 9 min bell
- **TEST** `meditate-core/src/preset_config.rs::the_new_bell_takes_further_edits_in_place`

#### Scenario: A bell no preset uses
- **WHEN** a bell that no saved preset uses is edited
- **THEN** it changes in place and no bell is added
- **TEST** `meditate-core/src/preset_config.rs::a_bell_no_preset_uses_is_edited_in_place`

#### Scenario: The new bell's place in the list
- **WHEN** of three bells the middle one, used by a preset, is edited
- **THEN** the new bell sits right next to the old one, before the third
- **TEST** `meditate-core/src/preset_config.rs::the_new_bell_sits_next_to_the_old_one`

#### Scenario: A preset saved before bells carried their id
- **WHEN** such a preset rings a 5 min bell and that bell is edited
- **THEN** the 5 min bell stays for it, as for a newer preset
- **TEST** `meditate-core/src/preset_config.rs::an_old_preset_keeps_its_bell_too`

#### Scenario: Another device gets the copy
- **WHEN** a bell a preset rings is edited and the other device syncs
- **THEN** it shows the same bells, on and off alike, the copy at the same place
- **TEST** `meditate-core/src/preset_config.rs::another_device_gets_the_copy_as_it_is`

#### Scenario: Two devices edit the same bell before they sync
- **WHEN** the phone changes a preset's 5 min bell to 7 min and the laptop, offline, changes it to 9 min, then they sync
- **THEN** both show the 5 min bell off and one copy, switched on, with one of the two edits, chosen by the rule that settles any edit made on two devices
- **TEST** `meditate-core/src/preset_config.rs::two_devices_editing_the_same_bell_keep_one_copy`

#### Scenario: The same bell copied a second time
- **WHEN** the preset's old bell is switched on again and edited once more
- **THEN** that edit becomes a further bell, the first copy stays
- **TEST** `meditate-core/src/preset_config.rs::a_second_copy_of_the_same_bell_is_a_bell_of_its_own`

#### Scenario: A preset whose bell was deleted and added back
- **WHEN** a preset's bell was deleted, applying the preset added it back, and that bell is edited
- **THEN** the edit becomes a new bell, as for the bell the preset was saved with
- **TEST** `meditate-core/src/preset_config.rs::a_preset_whose_bell_was_re_made_keeps_it_too`

#### Scenario: A deleted copy and a later edit
- **WHEN** a copy is saved in preset B and then deleted, and the old bell is edited again
- **THEN** that edit becomes a new bell, and applying B adds B's bell back as it was saved
- **TEST** `meditate-core/src/preset_config.rs::a_deleted_copy_is_not_brought_back_by_the_next_edit`

#### Scenario: Editing in both apps
- **WHEN** on Linux (fields save as they change) and on Android (Save button) a bell of a saved preset is edited, several fields one after another, and the preset is applied afterwards
- **THEN** once, at the first change, "Saved as a new bell, your presets keep the old one" shows in full, on Linux wrapped onto a second line in a narrow window; the list shows the old bell off and one new bell with every change; on Linux Delete on that page removes the new bell; the preset rings its old bell again
- **MANUAL** the edit pages are UI glue; checked on the laptop and the FP5

### Requirement: Presets stand in the order the user gives them
Moving a preset on the Manage Presets page SHALL put it at the new place in every list of that mode's presets, on every synced device.

#### Scenario: Dragging a preset to another place
- **WHEN** three Timer presets stand as A, B, C and C is moved to the top
- **THEN** the Manage list and the starred list read C, A, B
- **TEST** `meditate-core/src/db/presets.rs::a_moved_preset_takes_its_new_place`

#### Scenario: Moving down
- **WHEN** A, B, C and A is moved to the last place
- **THEN** the list reads B, C, A
- **TEST** `meditate-core/src/db/presets.rs::a_preset_moved_down_lands_below_the_others`

#### Scenario: A drop on its own place
- **WHEN** a preset is dropped where it already stands
- **THEN** nothing is written and nothing is sent to other devices
- **TEST** `meditate-core/src/db/presets.rs::a_preset_dropped_on_its_place_writes_nothing`

#### Scenario: Another device, also one with an older version
- **WHEN** a device moves a preset and another device syncs
- **THEN** the other device lists the presets in the new order
- **TEST** `meditate-core/src/db/presets.rs::another_device_gets_the_new_order`

#### Scenario: An edit elsewhere to a preset the move did not pass
- **WHEN** A, B, C, D; device 1 swaps A and B, device 2 renames D before it synced, then both sync
- **THEN** both devices read B, A, C, D with D renamed
- **TEST** `meditate-core/src/db/presets.rs::an_edit_elsewhere_to_a_preset_not_moved_keeps_the_order`

#### Scenario: An edit or delete elsewhere to a preset the move passes
- **WHEN** A, B, C; device 2 renames B and deletes A before it synced, device 1 moves C to the top later, then both sync
- **THEN** both devices read C, B with B renamed; A stays deleted
- **TEST** `meditate-core/src/db/presets.rs::an_edit_elsewhere_to_a_preset_the_move_passes_is_kept`

#### Scenario: A move past the end of the list
- **WHEN** A, B, C and A is moved to a place past the end
- **THEN** the list reads B, C, A
- **TEST** `meditate-core/src/db/presets.rs::a_move_past_the_end_lands_last`

#### Scenario: Two devices move presets before they sync
- **WHEN** A, B, C, D; device 1 moves D and device 2 moves C to the second place, then both sync
- **THEN** both devices show the same order, A first and B last
- **TEST** `meditate-core/src/db/presets.rs::two_devices_moving_before_they_sync_end_in_one_order`

#### Scenario: Many moves into the same place
- **WHEN** a preset is moved between the same two presets sixty times in a row, then twice to the top
- **THEN** each move lands where it was dropped and changes only the moved preset
- **TEST** `meditate-core/src/db/presets.rs::many_moves_into_one_gap_write_only_the_moved_preset`

#### Scenario: Two devices move into the same place, then a third move goes between them
- **WHEN** A, B, C, D; device 1 moves D and device 2 moves C to the second place, both sync, device 2 deletes A, device 1 moves B between C and D later, then both sync
- **THEN** both devices show the same three presets with B in the middle; A stays deleted
- **TEST** `meditate-core/src/db/presets.rs::moves_into_one_gap_on_two_devices_leave_room_between_them`

#### Scenario: Two devices move two presets into the same place
- **WHEN** A, B, C, D, where C's and D's ids start alike; device 1 moves D and device 2 moves C to the second place, both sync, then B is moved between them
- **THEN** B lands between them and only B is changed
- **TEST** `meditate-core/src/db/presets.rs::moves_of_two_presets_into_one_gap_never_share_a_place`

#### Scenario: The top two swapped again and again
- **WHEN** the first preset is moved to the second place two hundred times, then the last one to the top two hundred times
- **THEN** every preset's stored place stays short, so the data sent on every later change stays small
- **TEST** `meditate-core/src/db/presets.rs::swapping_the_top_two_again_and_again_keeps_the_place_short`

#### Scenario: A move to the top after moves in the middle
- **WHEN** A, B, C; C is moved to the second place, A to the end, then B to the top
- **THEN** the list reads B, C, A and each move changed only the moved preset
- **TEST** `meditate-core/src/db/presets.rs::a_move_to_the_top_after_moves_in_the_middle_writes_only_the_moved_preset`

#### Scenario: Many random moves on two devices that sync now and then
- **WHEN** six hundred random moves are made on two devices that sync every fifty moves
- **THEN** each move lands where it was dropped and changes only the moved preset, both devices show one order after every sync, and the stored places stay short
- **TEST** `meditate-core/src/db/presets.rs::random_moves_write_only_the_moved_preset`

#### Scenario: The two bundled Box Breath presets moved into one place on two devices
- **WHEN** device 1 moves 4-4-4-4 and device 2 moves 4-7-8-0 between the same two presets, both sync, then a preset is moved between them
- **THEN** it lands between them and only it is changed
- **TEST** `meditate-core/src/db/presets.rs::the_bundled_box_breath_presets_moved_into_one_gap_on_two_devices_leave_room`

#### Scenario: Moves to the end while this device's clock is behind
- **WHEN** the last preset's place was written by a device whose clock runs far ahead, and the last two are swapped two hundred times
- **THEN** each move lands where it was dropped, changes only the moved preset, and the stored places stay short
- **TEST** `meditate-core/src/db/presets.rs::swapping_the_last_two_while_the_clock_is_behind_keeps_the_place_short`

#### Scenario: A preset saved after a move to the end
- **WHEN** A, B; A is moved to the end, then C is saved
- **THEN** the list reads B, A, C
- **TEST** `meditate-core/src/db/presets.rs::a_preset_moved_to_the_end_stays_above_one_saved_later`

#### Scenario: Two presets created at the same moment
- **WHEN** two presets carry the same creation time and one of them is moved
- **THEN** the list reads in the new order all the same
- **TEST** `meditate-core/src/db/presets.rs::presets_with_the_same_time_can_still_be_moved`

#### Scenario: The other mode's presets
- **WHEN** a Timer preset is moved
- **THEN** the Box Breath presets keep their order
- **TEST** `meditate-core/src/db/presets.rs::a_moved_preset_takes_its_new_place`

#### Scenario: Dragging on Linux and on the phone
- **WHEN** on the Manage page a row is dragged by its handle and dropped on another row
- **THEN** it stands at that row's place; the home page's starred list and the Android widget follow
- **MANUAL** drag needs a pointer or a finger; on Linux and the FP5

#### Scenario: Without dragging on Linux
- **WHEN** on Linux a row has the keyboard focus and Alt+Up or Alt+Down is pressed
- **THEN** the preset moves one place up or down and keeps the focus; at the top or bottom nothing happens
- **MANUAL** keyboard input on the GTK page; on Linux

### Requirement: The starred presets can be moved on the Setup page
Moving a row in the Setup page's Presets list SHALL be the same move as on the Manage Presets page, so the new order shows in every list of that mode and on every synced device.

#### Scenario: Moving among the starred presets past an unstarred one
- **WHEN** the mode's presets are A (starred), u (not starred), B (starred) and B is moved to the top of the Setup list
- **THEN** the Setup list reads B, A and the Manage list B, A, u
- **TEST** `meditate-core/src/db/presets.rs::a_starred_preset_moved_on_setup_takes_its_place`

#### Scenario: Moving down on the Setup page
- **WHEN** the starred presets are A, B, C, with u unstarred between A and B, and A is moved to the last place
- **THEN** the Setup list reads B, C, A
- **TEST** `meditate-core/src/db/presets.rs::a_starred_preset_moved_down_on_setup_lands_last`

#### Scenario: Past the end of the Setup list
- **WHEN** the starred presets are A, B, with u unstarred between them, and B is moved one place further down
- **THEN** nothing changes and nothing is written
- **TEST** `meditate-core/src/db/presets.rs::a_starred_preset_moved_on_setup_takes_its_place`

#### Scenario: Dragging on the Setup page, Linux and the phone
- **WHEN** a Presets row on the Timer or Box Breath Setup is dragged by its handle and dropped on another row
- **THEN** it stands at that row's place; the Manage page and the Android widget follow; a swipe elsewhere on a row scrolls
- **MANUAL** drag needs a pointer or a finger; on Linux and the FP5

#### Scenario: Without dragging on the Setup page, Linux
- **WHEN** on Linux a Setup Presets row has the keyboard focus and Alt+Up or Alt+Down is pressed
- **THEN** the preset moves one place up or down and keeps the focus
- **MANUAL** keyboard input on the GTK page; on Linux

### Requirement: A switched-off label decides the check only as "off"
The check and highlight of a starred preset SHALL treat a switched-off label as off, whichever label was chosen behind the switch.

#### Scenario: A preset saved with the label off after a label was chosen elsewhere
- **WHEN** a preset is saved with the label off and no label chosen, another preset with a label is applied, and then the first preset is applied
- **THEN** the first preset shows its check and highlight
- **TEST** `meditate-core/src/preset_config.rs::a_preset_saved_with_the_label_off_keeps_its_check`

### Requirement: Applying a preset lands whole or not at all
Applying a preset SHALL write all of it, its length included, or nothing, and a failure SHALL say "Couldn't save. Try again in a moment; if it keeps failing, free up storage." with the setup from before still in place.

#### Scenario: A write fails halfway through a Timer preset
- **WHEN** a preset with two interval bells is applied and adding the second bell fails
- **THEN** no setting, bell or length of the preset is stored and no change goes to other devices
- **TEST** `meditate-core/src/preset_config.rs::a_preset_that_fails_halfway_stores_nothing`

#### Scenario: The preset's length comes with it
- **WHEN** a 25-minute Timer preset or a 4-7-8-0 Box Breath preset of 10 minutes is applied
- **THEN** the stored length is 25 minutes, or the pattern is 4-7-8-0 with 10 minutes
- **TEST** `meditate-core/src/preset_config.rs::applying_a_preset_stores_its_length`

#### Scenario: A failed apply on the phone is not written again
- **WHEN** applying a preset fails on the phone
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows and the app does not write the old setup again
- **TEST** `meditate-android/src/app.rs::a_failed_preset_apply_is_not_written_twice`

#### Scenario: A failed apply on the laptop is not written again
- **WHEN** applying a preset fails on the laptop
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows and the app does not write the old setup again
- **TEST** `meditate-gtk/src/timer/imp.rs::a_failed_preset_apply_is_not_written_twice`

### Requirement: Saving the current setup never drops what it can't read
Saving the current setup as a preset SHALL fail with "Couldn't save. Try again in a moment; if it keeps failing, free up storage." when the setup can't be read, instead of storing a preset with parts missing.

#### Scenario: The bell list can't be read during "Save current setup"
- **WHEN** the interval bells or a setting can't be read while the setup is saved
- **THEN** the save fails with an error and no preset is stored
- **TEST** `meditate-core/src/preset_config.rs::a_setup_whose_bells_cannot_be_read_is_not_saved`

### Requirement: A preset with the label switched on but none picked applies the mode's default label
Applying a preset saved with the label switch on and no label picked SHALL pick the mode's default label, a merge of that default into another label SHALL make the presets stored on the device at the merge use the kept label, and a preset with the switch off SHALL switch it off and put back the label it stored behind the switch, keeping the one there when it stored none.

#### Scenario: "Walking" is picked when such a preset is applied
- **WHEN** a preset saved with the label switch on and no label picked is applied while "Walking" is picked
- **THEN** the mode's default label is picked and the preset shows as active
- **TEST** `meditate-core/src/preset_config.rs::a_preset_without_a_label_picks_the_mode_default`

#### Scenario: A preset from an older version with the label switched off keeps the label picked behind the switch
- **WHEN** a preset saved by an older version with the label switch off and no label is applied while "Walking" is picked
- **THEN** the switch is off and "Walking" is still the label behind it
- **TEST** `meditate-core/src/preset_config.rs::a_preset_with_the_label_off_keeps_the_label_behind_it`

#### Scenario: A preset saved here with the label switched off
- **WHEN** the label switch is off with no label ever picked, the setup is saved as a preset, "Walking" is then picked behind the switch, and the preset is applied
- **THEN** the switch is off and the mode's default label is behind it again, as when the preset was saved
- **TEST** `meditate-core/src/preset_config.rs::a_preset_saved_with_the_label_off_puts_its_label_back`

#### Scenario: The mode's default label was merged into "Sitting"
- **WHEN** the default label is merged into "Sitting", "Walking" is picked, and a preset saved with the label on and none picked is applied
- **THEN** "Sitting" is picked and the preset shows as active
- **TEST** `meditate-core/src/preset_config.rs::a_preset_without_a_label_keeps_the_label_its_merged_default_went_into`

#### Scenario: Setup is saved while the mode's default label is in use
- **WHEN** the label switch is on, no label was ever picked, and the setup is saved as a preset
- **THEN** the preset holds the mode's default label itself, so an older app version on another device applies it the same way
- **TEST** `meditate-core/src/preset_config.rs::a_preset_saved_on_the_default_label_holds_that_label`

### Requirement: A preset that can't be read is not applied
Tapping a preset that holds an entry this version can't read SHALL change nothing and show "This preset was made by a newer Meditate. Update Meditate to use it.".

#### Scenario: A preset from a newer version names an unknown bell kind
- **WHEN** a Timer preset holds an interval bell of a kind this version doesn't know, and it is read to be applied
- **THEN** reading it fails with "can't be read", not with a database error, so nothing is written
- **TEST** `meditate-core/src/preset_config.rs::a_preset_with_an_unknown_entry_is_not_applied`

#### Scenario: The tap on the laptop says so
- **WHEN** such a preset is tapped on the laptop
- **THEN** "This preset was made by a newer Meditate. Update Meditate to use it." shows and the setup stays as it was
- **TEST** `meditate-gtk/src/timer/imp.rs::an_unreadable_preset_says_so`

#### Scenario: The tap on the phone says so
- **WHEN** such a preset is tapped on the phone
- **THEN** "This preset was made by a newer Meditate. Update Meditate to use it." shows, not "Couldn't save. Try again in a moment; if it keeps failing, free up storage.", and the setup stays as it was
- **TEST** `meditate-android/src/app.rs::an_unreadable_preset_says_so`

### Requirement: Stored presets keep their form
A preset saved or synced by an earlier version SHALL read with every signal mode, bell kind and phase it had, and a preset saved now SHALL store them in the same words.

#### Scenario: A preset from the last release
- **WHEN** a preset whose JSON holds the phases "in", "holdin", "out", "holdout", the kinds "interval", "fixed_from_start", "fixed_from_end" and the signal modes "sound", "vibration", "both" is read and saved again
- **THEN** it applies the same settings and the saved JSON holds the same words
- **TEST** `meditate-core/src/preset_config.rs::stored_presets_read_and_write_the_same_words`

### Requirement: A preset that can't be read keeps its bells
While a preset of the mode can't be read, editing an interval bell SHALL put the edit into a new bell, as for a bell a readable preset rings.

#### Scenario: A bell is edited while a synced preset can't be read
- **WHEN** a Timer preset can't be read and the user changes an interval bell's time
- **THEN** the list holds the old bell, switched off and unchanged, and the edited one as a new bell
- **TEST** `meditate-core/src/preset_config.rs::an_unreadable_preset_keeps_every_bell`

### Requirement: The phone's preset subtitle shows in full
The Android Setup preset list SHALL wrap a preset's subtitle (timing, label, bells) instead of cutting it.

#### Scenario: A long label in Russian
- **WHEN** the phone is in Russian and a preset's subtitle, with a long label name, is wider than its row at 360 px
- **THEN** the subtitle wraps onto more lines instead of being cut
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`

### Requirement: A preset's subtitle lists the same parts in both apps
A preset's subtitle SHALL list its timing (stopwatch, minutes, or the Box Breath phase lengths followed by stopwatch or minutes), then its label if the label still exists, then the number of bells that ring if any, separated by " · ", in both apps.

#### Scenario: A Box Breath preset with a label and two bells
- **WHEN** a Box Breath preset of 4-4-4-4 for 10 minutes carries the label "Walking" and two bells that ring
- **THEN** its subtitle reads 4-4-4-4 · 10 min · Walking · 2 bells
- **TEST** `meditate-core/src/format.rs::preset_subtitle_lists_its_parts_in_order`

#### Scenario: The preset's label was deleted
- **WHEN** a Timer preset's label no longer exists
- **THEN** its subtitle shows the timing and the bells without a label
- **TEST** `meditate-core/src/format.rs::preset_subtitle_skips_a_deleted_label`

#### Scenario: A preset saved with the label on and none picked
- **WHEN** a Timer preset from an older version has the label switch on and no label picked
- **THEN** its subtitle names the Timer's default label, "Meditation"
- **TEST** `meditate-core/src/format.rs::preset_subtitle_names_the_default_label`

### Requirement: A widget row starts the preset it shows
On the phone, a tap on a widget row SHALL start the preset or file that row shows, also after starred rows were reordered or unstarred.

#### Scenario: Reordering starred presets with the widget on the home screen
- **WHEN** the user stars A, B and C, then moves C to the top and unstars A, and taps the widget's first row
- **THEN** the row shows C and C starts
- **MANUAL** on the emulator with the widget on the home screen; the launcher exists only on a device

### Requirement: A widget tap that can't start says why
On the phone, a widget tap on a preset that can't start SHALL bring the app forward as it was, with any page or dialog left open, and say why: "This preset no longer exists" for one deleted on another device, "This preset was made by a newer Meditate. Update Meditate to use it." for one that can't be applied.

#### Scenario: The preset was deleted on the other device
- **WHEN** the user taps a widget row whose preset was deleted by a sync since the widget was drawn
- **THEN** the app opens as the user left it, with a dialog being filled in still open, "This preset no longer exists" shows and nothing starts
- **TEST** `meditate-android/src/app.rs::a_widget_tap_that_cannot_start_says_why`

#### Scenario: The preset can't be applied
- **WHEN** the tapped preset's settings can't be read, or the link names a Guided preset
- **THEN** "This preset was made by a newer Meditate. Update Meditate to use it." shows and nothing starts
- **TEST** `meditate-android/src/app.rs::a_widget_tap_that_cannot_start_says_why`

#### Scenario: The new text in every language
- **WHEN** the phone shows one of the nine languages
- **THEN** "This preset no longer exists" is in that language
- **TEST** `meditate-android/src/app.rs::the_widget_messages_are_translated`

### Requirement: A preset whose label was deleted applies like any preset on a deleted label
Applying a preset with the label switch on whose label no longer exists SHALL switch the label on with none picked, and the preset SHALL show as active.

#### Scenario: The mode's default label was deleted and "Walking" is picked
- **WHEN** the mode's default label was deleted, "Walking" is picked, and a preset saved with the label on and none picked is applied
- **THEN** the label row shows "(none, pick one)" and the preset shows as active
- **TEST** `meditate-core/src/preset_config.rs::a_preset_on_a_deleted_default_label_applies_like_a_pinned_one`

#### Scenario: A preset from before a merge of the default
- **WHEN** a preset with the label on and none picked reaches this device after the mode's default label was merged into "Sitting", and it is applied
- **THEN** the label row shows "(none, pick one)", as for any preset on a deleted label
- **TEST** `meditate-core/src/preset_config.rs::a_preset_from_before_a_merge_applies_like_one_on_a_deleted_label`

### Requirement: Tapping a preset that is already applied writes nothing
Applying a preset whose every value is already stored SHALL write nothing and SHALL not wait for another writer, such as a running sync.

#### Scenario: A sync holds the database while the applied preset is tapped
- **WHEN** another connection holds the write lock and the preset that is already applied is tapped
- **THEN** the tap returns at once without an error and no event is written
- **TEST** `meditate-core/src/preset_config.rs::applying_the_applied_preset_takes_no_lock`

#### Scenario: The preset differs only behind a switch
- **WHEN** the preset shows as active but the label picked behind its switched-off label switch differs from the stored one, and it is tapped
- **THEN** the preset's label is written behind the switch, as before
- **TEST** `meditate-core/src/preset_config.rs::a_preset_that_differs_behind_a_switch_is_still_applied`

### Requirement: A preset's minutes and bells stay with their numbers
A preset row's subtitle SHALL keep each number on one line with the unit after it ("10 Min.", "3 Glocken"), in both apps; label and breath names stay as written.

#### Scenario: A 10-minute preset (laptop)
- **WHEN** a Timer preset of 10 minutes is shown
- **THEN** its subtitle reads "10 min" with a space that never breaks
- **TEST** `meditate-gtk/src/preset_subtitle.rs::a_preset_keeps_its_minutes_together`

#### Scenario: The same on the phone
- **WHEN** the phone shows a preset with minutes, a label and bells
- **THEN** minutes and bells keep their numbers, the label name is as the user wrote it
- **TEST** `meditate-android/src/app.rs::preset_subtitles_keep_numbers_with_their_units`

### Requirement: A preset carries Do Not Disturb
A preset SHALL save the mode's Do Not Disturb switch and set it again when applied where the switch is shown; a preset saved before the switch existed SHALL apply it as off.

#### Scenario: Save and apply
- **WHEN** a Timer preset is saved with Do Not Disturb on, the switch is turned off, and the preset is applied
- **THEN** Do Not Disturb is on again
- **TEST** `meditate-core/src/preset_config.rs::a_preset_keeps_do_not_disturb`

#### Scenario: A preset from an older version
- **WHEN** a preset whose stored setup has no Do Not Disturb value (written by 26.11.1, or synced from it) is applied
- **THEN** it applies normally and Do Not Disturb is off
- **TEST** `meditate-core/src/preset_config.rs::a_preset_from_before_do_not_disturb_applies_it_off`

#### Scenario: Not shown, ignored for the active preset
- **WHEN** a device doesn't show the Do Not Disturb switch (Linux, Android 8 and 9) and a preset differs from Setup only in Do Not Disturb
- **THEN** that preset still shows as active
- **TEST** `meditate-core/src/preset_config.rs::a_hidden_do_not_disturb_does_not_change_the_active_preset`

#### Scenario: Not shown, a preset leaves it alone
- **WHEN** a preset is applied on a device that doesn't show the Do Not Disturb switch (Linux, Android 8 and 9)
- **THEN** the stored Do Not Disturb choice stays as it was, so it isn't turned off on the phone through sync
- **TEST** `meditate-core/src/preset_config.rs::a_hidden_do_not_disturb_is_left_alone_by_a_preset`
