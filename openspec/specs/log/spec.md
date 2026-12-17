# Log

## Purpose
The Log lists every session as a card, grouped by date, with its
length, label, note and, for guided sessions, the file it played.

## Requirements

### Requirement: A guided session's card names the file it played
The Log SHALL show the name of the file a guided session played, whether it came from the library, the local folder or Open File, on every device the session syncs to.

#### Scenario: A local folder session shows its file name on another device
- **WHEN** a session played from a local folder file "Body Scan" syncs to a second device
- **THEN** the second device's Log card names "Body Scan"
- **TEST** `meditate-core/src/db/sessions.rs::a_guided_session_carries_its_file_name_to_a_peer`

#### Scenario: A library file renamed later shows its new name
- **WHEN** a session played a library file that was renamed afterwards
- **THEN** the Log card shows the new name; a file not in the library shows the stored name
- **TEST** `meditate-core/src/db/guided_files.rs::the_log_name_prefers_the_library_then_the_stored_name`

#### Scenario: An older app edits the note of such a session
- **WHEN** a device on the last release changes the note and syncs
- **THEN** the card still names the file
- **TEST** `meditate-core/src/db/sessions.rs::an_edit_without_a_file_name_keeps_the_stored_one`

#### Scenario: A name that arrived before this device updated shows after the update
- **WHEN** a device still on the last release received a session with a file name, then updates
- **THEN** its Log names the file
- **TEST** `meditate-core/src/db/sessions.rs::a_name_received_before_the_update_shows_after_it`

#### Scenario: A session recovered after a crash keeps its file name
- **WHEN** the app was killed during a local file session and starts again
- **THEN** the recovered session names the file
- **TEST** `meditate-core/src/db/session_in_progress.rs::a_recovered_session_keeps_its_file_name`

#### Scenario: A restored backup keeps the file names
- **WHEN** a backup is exported and imported into an empty database
- **THEN** each guided session keeps its file name
- **TEST** `meditate-core/src/data_io.rs::a_restored_backup_keeps_guided_file_names`

#### Scenario: A database from the last release opens
- **WHEN** the app opens a database written by 26.10.1
- **THEN** it opens, its sessions are there and new sessions store a file name
- **TEST** `meditate-core/src/db/sessions.rs::a_database_from_the_last_release_gains_the_file_name_columns`

#### Scenario: A round trip through a release before file names
- **WHEN** this version ran on a database, then 26.10.1 ran on it and pulled a phone's new guided session, and then this version starts again
- **THEN** the Log card names the file again
- **TEST** `meditate-core/src/db/sessions.rs::a_name_comes_back_after_a_round_trip_through_the_last_release`

#### Scenario: The card shows the name on both apps
- **WHEN** the maintainer plays a local file on the phone and an Open File pick on the laptop, then syncs
- **THEN** both Logs on both devices name both files
- **MANUAL** card layout and sync between two real devices

### Requirement: The Log's day headers follow the calendar day
The Log SHALL head the new day's sessions "Today" and yesterday's "Yesterday" after midnight, without a second "Today" section.

#### Scenario: A session saved the morning after the app stayed open
- **WHEN** the Log was built yesterday, the day changes and a session is saved
- **THEN** the Log is rebuilt first, so there is one "Today" and the old one reads "Yesterday"
- **TEST** `meditate-gtk/src/window/imp.rs::the_window_poll_reloads_both_pages_on_a_new_day`

### Requirement: A filtered Log shows only matching sessions
The Log SHALL show only sessions that match its filters, also right after a session is saved.

#### Scenario: A session with another label is saved while the Log is filtered
- **WHEN** the Log is filtered to "Yoga" and a "Zen" session is saved
- **THEN** the Log reloads from the database when shown, so it shows no Zen card, and Load more continues at the next Yoga session
- **MANUAL** on the laptop: filter the Log to one label, save a session with another, open the Log (GTK views can't run in host tests; every save now reloads the Log, the hand-added card that skipped the filter is gone)

### Requirement: The label filter shows the label it filters by
The label filter SHALL show the label the Log is filtered by, with its current name, and picking an entry SHALL filter by exactly the label it names, in both apps.

#### Scenario: Coming back to the Log tab while filtered
- **WHEN** the Log is filtered to "Morning" and the user leaves and re-enters the tab
- **THEN** the filter shows "Morning", and picking "All labels" shows all sessions
- **TEST** `meditate-core/src/db/sessions.rs::the_log_filter_maps_dropdown_rows_to_labels`
- **TEST** `meditate-gtk/src/log/mod.rs::the_filter_shows_and_maps_the_labels_it_was_built_from`

#### Scenario: A label was renamed after the Log loaded
- **WHEN** "Zen" was renamed "Afternoon" and the user opens the filter and picks "Morning"
- **THEN** the list shows "Afternoon" (the rename marked the Log, which re-read the labels) and the Log filters by Morning
- **TEST** `meditate-gtk/src/log/mod.rs::the_filter_shows_and_maps_the_labels_it_was_built_from`

#### Scenario: A label arrives by sync while the phone's filter is open
- **WHEN** the filter sheet shows "Morning", "Zen", a sync adds "Alpha" (sorted first) and the user picks "Zen"
- **THEN** the Log filters by Zen, the label the picked row showed
- **TEST** `meditate-android/src/app.rs::the_filter_maps_a_pick_through_the_labels_it_shows`

#### Scenario: The filtered label was deleted
- **WHEN** the Log is filtered by a label that is deleted (here or on another device)
- **THEN** the next time the Log or the filter is built the filter is cleared and all sessions show, in both apps; a filter open on the laptop during the sync shows the new list
- **TEST** `meditate-core/src/db/sessions.rs::the_log_filter_maps_dropdown_rows_to_labels`
- **TEST** `meditate-gtk/src/log/mod.rs::a_deleted_filter_label_clears_the_filter`
- **TEST** `meditate-android/src/app.rs::label_changes_reach_the_edit_rows`
- **TEST** `meditate-android/src/app.rs::the_filter_maps_a_pick_through_the_labels_it_shows`

#### Scenario: The labels cannot be read
- **WHEN** the Log is filtered to "Zen" and reading the labels fails
- **THEN** the filter stays on Zen in both apps and the failure is logged (no message yet: #545)
- **TEST** `meditate-gtk/src/log/mod.rs::a_deleted_filter_label_clears_the_filter`
- **TEST** `meditate-android/src/app.rs::the_filter_maps_a_pick_through_the_labels_it_shows`

#### Scenario: Picking the label already filtered
- **WHEN** the Log is filtered to "Zen" and the user picks "Zen" again
- **THEN** the Log does not reload, in both apps; the phone's sheet closes, the laptop's popover stays open (as before)
- **TEST** `meditate-core/src/db/sessions.rs::the_log_filter_maps_dropdown_rows_to_labels`
- **TEST** `meditate-gtk/src/log/mod.rs::the_filter_shows_and_maps_the_labels_it_was_built_from`
- **TEST** `meditate-android/src/app.rs::the_filter_maps_a_pick_through_the_labels_it_shows`

### Requirement: Editing a session keeps its start seconds
Saving the edit dialog SHALL keep the start's seconds unless the date, hour or minute is changed; a session added by hand starts at second 0.

#### Scenario: Only the note is changed
- **WHEN** a session that started at 07:12:45 gets a new note and is saved
- **THEN** it still starts at 07:12:45, and no start change syncs
- **TEST** `meditate-gtk/src/log/mod.rs::an_edit_keeps_the_start_seconds`

### Requirement: The day caption counts what the cards show
The caption above a day SHALL equal the sum of the minutes its cards show, also after a delete.

#### Scenario: Deleting a session with odd seconds
- **WHEN** a day holds a 10:20 and a 5:00 session (caption "15m") and the 10:20 one is deleted
- **THEN** the caption reads "5m"
- **TEST** `meditate-core/src/format.rs::a_log_day_totals_what_its_cards_show`
- **TEST** `meditate-core/src/format.rs::a_hidden_session_leaves_its_log_day`

### Requirement: A delete waiting for Undo survives a Log rebuild
A session deleted within the Undo time SHALL stay hidden when the Log rebuilds, leave its day's caption at once, come back on Undo, and be counted once when the delete goes through.

#### Scenario: A sync or another save rebuilds the Log during Undo
- **WHEN** session A is deleted and the Log rebuilds before the toast times out
- **THEN** A stays hidden, Undo brings it back, and without Undo the caption and Load more drop it once
- **TEST** `meditate-core/src/format.rs::a_hidden_session_leaves_its_log_day`
- **TEST** `meditate-gtk/src/log/mod.rs::the_log_captions_come_from_core_days`

#### Scenario: The caption during the Undo time
- **WHEN** a day holds a 10 min and a 5 min session, the 10 min one is deleted, and on another day the only session is deleted
- **THEN** until the toast ends the first day reads "1 session · 5m" and the other day shows no header (with nothing left to show, the empty state); Undo brings both back, in both apps
- **TEST** `meditate-core/src/format.rs::a_hidden_session_leaves_its_log_day`
- **TEST** `meditate-android/src/app.rs::log_hides_a_session_waiting_for_undo`
- **TEST** `meditate-gtk/src/log/mod.rs::the_log_captions_come_from_core_days`

#### Scenario: Every loaded card deleted, older sessions left
- **WHEN** the Log has loaded its first 15 sessions, more are older, and all 15 are deleted
- **THEN** the list stays with Load more, during the Undo time and after it, and "No sessions" shows only when none is left, in both apps
- **TEST** `meditate-gtk/src/log/mod.rs::the_log_captions_come_from_core_days`
- **TEST** `meditate-android/src/app.rs::the_log_keeps_load_more_while_older_sessions_remain`

#### Scenario: Seen on the laptop
- **WHEN** the maintainer deletes a session and saves another edit within 5 s
- **THEN** the deleted card stays away, the toast says "1 session deleted", and the caption is right afterwards
- **MANUAL** timing between a toast and a rebuild on a real screen

### Requirement: A Log delete that fails brings the session back
When deleting sessions fails after the Undo time, the Log SHALL show "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." and keep every one of them, in the Log and in Stats; the deletes waiting together land in one write, all or none.

#### Scenario: The delete fails on the laptop
- **WHEN** the user deletes a session, the Undo time runs out and the write fails
- **THEN** "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows and the Log reloads with the session in it
- **TEST** `meditate-gtk/src/log/mod.rs::a_failed_delete_brings_the_card_back`

#### Scenario: The delete fails on the phone
- **WHEN** the user deletes a session, the Undo message goes away and the write fails
- **THEN** the row stays in the Log and "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows after the Undo message is gone
- **TEST** `meditate-android/src/app.rs::a_failed_log_delete_keeps_its_row`

#### Scenario: Three deletes wait together
- **WHEN** three sessions are deleted within the Undo time and the write of the second fails
- **THEN** none of the three is deleted and no tombstone is written; without a failure all three go with one tombstone each, and an id no longer there is skipped
- **TEST** `meditate-core/src/db/sessions.rs::pending_log_deletes_land_in_one_write`

### Requirement: Label colours follow the accent
The Log SHALL colour each label from the current accent: sixteen colours, the first being the accent, the next seven stepping round the colour wheel from it, and the last eight the same hues turned half a step and set apart in brightness; a session without a label stays grey.

#### Scenario: A green accent on Android
- **WHEN** the accent is Green and the phone is in light mode
- **THEN** the first label colour is the green the app uses for its buttons, colours 1 to 8 have hues about 140, 185, 230, 275, 320, 5, 50 and 95 degrees, and colours 9 to 16 the same hues plus 22.5 degrees, darker than colours 1 to 8
- **AND** in dark mode colours 1 to 8 are lighter than in light mode, and colours 9 to 16 lighter than colours 1 to 8
- **TEST** `meditate-android/src/theme.rs::label_colours_start_at_the_accent_and_step_round_the_wheel`

#### Scenario: The Linux stylesheet's accent colours load
- **WHEN** the Linux app loads its stylesheet under libadwaita
- **THEN** the sixteen label colours, defined relative to the system accent, load without an error
- **TEST** `meditate-gtk/src/log/mod.rs::the_label_colours_load_relative_to_the_accent`

#### Scenario: The accent is changed while the Log is open
- **WHEN** the Log shows labelled sessions and the accent is changed (Linux: GNOME Settings, Appearance; Android: Preferences)
- **THEN** the stripes and the chips and dots take the new colours at once, each label keeps its place, and unlabelled sessions stay grey
- **MANUAL** on the laptop and the FP5: colour on screen can't be checked on the host

### Requirement: Labels take colours in the order they were created
Each label SHALL take the next of the sixteen colours in the order labels were created, the same on every device once synced, so the first sixteen labels all differ.

#### Scenario: Three labels, then a fourth
- **WHEN** "Morning", "Walking" and "Evening" are created in that order, then "Body Scan"
- **THEN** they take colours 1, 2, 3 and 4, and creating "Body Scan" changes none of the first three
- **TEST** `meditate-core/src/db/labels.rs::labels_take_colours_in_the_order_they_were_created`

#### Scenario: A label is renamed or deleted
- **WHEN** "Walking" (colour 2 of three) is renamed to "Walk", and later "Morning" (colour 1) is deleted
- **THEN** the rename keeps colour 2; after the delete "Walk" has colour 1 and "Evening" colour 2
- **TEST** `meditate-core/src/db/labels.rs::a_rename_keeps_a_label_colour_and_a_delete_moves_later_ones_up`

#### Scenario: Two devices created labels before they synced
- **WHEN** device A created "Morning" and device B created "Walking", each offline, and both have synced
- **THEN** both devices give each label the same colour
- **TEST** `meditate-core/src/db/labels.rs::synced_devices_agree_on_label_colours`

#### Scenario: A device made a label before its first sync
- **WHEN** a laptop has "Morning" and "Evening" after some sessions, and a new phone that never synced creates "Walking" (or restores a backup), then both sync
- **THEN** both devices agree on every label's colour, and "Walking" may take an early place, moving the laptop's labels on by one, once
- **TEST** `meditate-core/src/db/labels.rs::a_label_made_before_a_device_first_synced_moves_the_others_once`

#### Scenario: The seventeenth label
- **WHEN** seventeen labels exist
- **THEN** the seventeenth has colour 1 again
- **TEST** `meditate-core/src/db/labels.rs::labels_take_colours_in_the_order_they_were_created`

### Requirement: The Android date picker offers every year back to 2000
The Android edit dialog's year list SHALL offer every year from the current year back to 2000, newest first, and no future year, and picking one SHALL keep the day and month.

#### Scenario: The list in 2026
- **WHEN** the year list is built in 2026
- **THEN** it holds 27 years, 2026 first and 2000 last, with no gap
- **TEST** `meditate-android/src/app.rs::the_year_list_runs_from_this_year_back_to_2000`

#### Scenario: A session from 2022 is moved to another year
- **WHEN** the user edits a 2022 session on the phone and taps the year in the date picker
- **THEN** 2022 is marked as selected, this year as today, and picking 2019 saves the session in 2019
- **MANUAL** on the FP5: Slint layout and touch can't run on the host.

#### Scenario: Picking another year keeps the day and month
- **WHEN** the user picks 2019 in the year list for a session on 15 June 2022, or 2023 for one on 29 February 2024
- **THEN** the picker shows 15 June 2019, or 28 February 2023
- **TEST** `meditate-android/src/app.rs::picking_a_year_keeps_the_day_and_month_and_every_year_is_reachable`
- **TEST** `meditate-android/src/app.rs::a_month_has_its_calendar_length`

### Requirement: Android's Log groups sessions by the day they started
The Android Log SHALL put each session under the day it started, at its start time in the phone's clock format, with the day's count and total, and its label, colour and guided file on the card.

#### Scenario: Two sessions on one day and one on the day before
- **WHEN** the Log loads sessions of 10:20 and 20:00 on one day and one of 5:00 the day before
- **THEN** it shows two days, the first with 2 sessions and 30 minutes (what its cards show), the second with 1 session and 5 minutes
- **TEST** `meditate-android/src/app.rs::log_groups_sessions_by_start_day`

#### Scenario: A card's time in 24-hour and 12-hour clocks
- **WHEN** sessions started at 21:05 and 09:05
- **THEN** their cards read "21:05" and "09:05" on a 24-hour phone, "9:05 PM" and "9:05 AM" on a 12-hour one
- **TEST** `meditate-android/src/app.rs::log_card_time_follows_the_clock_format`

#### Scenario: A session waiting for Undo
- **WHEN** one of a day's two sessions is deleted and Undo is still offered
- **THEN** the day shows 1 session and only the other one's minutes
- **TEST** `meditate-android/src/app.rs::log_hides_a_session_waiting_for_undo`

#### Scenario: A card with a label and a guided file
- **WHEN** a session has a label and played a guided file
- **THEN** its card shows the label's name and colour place and the file's name, and a session whose label was deleted shows no label and no colour
- **TEST** `meditate-android/src/app.rs::log_card_shows_label_colour_and_guided_name`

### Requirement: A labelled card shows its label in a pill
On the phone, a Log card with a label SHALL show the label as a pill like the laptop's: a light tint of the label's colour behind a small dot and the name in that colour.

#### Scenario: Two labels in the Log
- **WHEN** the Log shows sessions with two different labels and one without
- **THEN** each labelled card shows a pill tinted in its label's colour, with the dot and the name in that colour, matching its stripe; the unlabelled card shows no pill
- **MANUAL** on the FP5: colours and the pill's shape need a render.

#### Scenario: A long label name
- **WHEN** a label's name is longer than the card is wide, in any language
- **THEN** the name wraps inside the pill and shows in full
- **MANUAL** on the FP5 at 360 px width: wrapping needs a render.

### Requirement: Linux, undoing a recovered session says when it fails
When the user undoes a recovered session on Linux, the app SHALL remove it from the Log, Stats and the streak at once, or show "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." and keep it.

#### Scenario: Undo of a recovered session with sync off
- **WHEN** the app starts after a crash, recovers a running session, and the user taps Undo with sync not set up
- **THEN** the session leaves the Log, Stats and the streak at once
- **MANUAL** on the laptop: kill the app during a session, restart, Undo, look at the Log (GTK views can't run in host tests)

#### Scenario: Undo of a recovered session when the write fails
- **WHEN** the user taps Undo on a recovered session and the delete fails
- **THEN** "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows and the session stays
- **MANUAL** on the laptop: as above with the database made read-only before Undo (GTK views can't run in host tests)

### Requirement: A recovered session's minutes match its Log card
The "Recovered N min session" notice SHALL count minutes as the Log card does: rounded to the nearest minute, at least 1.

#### Scenario: A 4 min 45 s session recovered after a crash
- **WHEN** the app starts after a crash and recovers a session of 4 min 45 s, or of 20 s
- **THEN** the notice says 5 min, or 1 min, the same as the session's Log card, in both apps
- **TEST** `meditate-core/src/format.rs::log_card_minutes_rounds_to_nearest_and_floors_at_one`

### Requirement: The Log reads the names of deleted guided files only where a session needs them
The guided-name lookup SHALL hold the last name of a file no longer in the library only when a session played it.

#### Scenario: Two deleted library files, one of them played
- **WHEN** two library files are renamed and deleted, and a session played only the first
- **THEN** the lookup holds the first file's last name and nothing for the second
- **TEST** `meditate-core/src/db/guided_files.rs::guided_file_names_keep_a_deleted_files_last_name`

### Requirement: Saving a session keeps the Log's loaded pages
Saving the Log's edit or add dialog SHALL keep as many sessions loaded as before (at least a page), in both apps, unless a label changed in the dialog's chooser (then the Log reloads); on the laptop only the cards of changed sessions are built again, and a failed save says "Couldn't save. Try again in a moment; if it keeps failing, free up storage." in the dialog, which stays open.

#### Scenario: An edit after two Load mores
- **WHEN** 45 sessions are loaded and one note is edited and saved
- **THEN** 45 sessions stay loaded with Load more as before, and on the laptop the other 44 cards are the same widgets
- **TEST** `meditate-gtk/src/log/mod.rs::a_save_keeps_the_loaded_log`
- **TEST** `meditate-android/src/app.rs::saving_or_undoing_a_session_refreshes_the_streak`

#### Scenario: An edit with every session loaded
- **WHEN** all 16 sessions are loaded (Load more hidden) and one is edited and saved, or a Log of exactly 15 sessions opens
- **THEN** Load more stays hidden; it shows only while older sessions remain, in both apps
- **TEST** `meditate-core/src/db/sessions.rs::load_more_shows_only_while_older_sessions_remain`
- **TEST** `meditate-android/src/app.rs::the_log_keeps_load_more_while_older_sessions_remain`
- **TEST** `meditate-gtk/src/log/mod.rs::a_save_keeps_the_loaded_log`

#### Scenario: The re-read after a save fails on the laptop
- **WHEN** the save lands but reading the Log back fails
- **THEN** the dirty mark stays, so the Log reads again when the dialog closes (a failed read keeps the rows shown and says so, #545)
- **TEST** `meditate-gtk/src/log/mod.rs::a_save_keeps_the_loaded_log`

#### Scenario: A label renamed in the dialog's chooser
- **WHEN** a label is renamed in the chooser and the dialog is saved and closed
- **THEN** the Log reloads, so every card shows the new name
- **TEST** `meditate-gtk/src/log/mod.rs::a_save_keeps_the_loaded_log`

#### Scenario: The save fails on the laptop
- **WHEN** the write of the dialog fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows in the dialog and it stays open with the edits
- **TEST** `meditate-gtk/src/application.rs::log_edit_keeps_failed_saves_and_long_sessions`

#### Scenario: Seen on the laptop and the phone
- **WHEN** the maintainer loads two more pages, scrolls down and edits a note
- **THEN** the list keeps its pages and stays near where it was
- **MANUAL** scroll position on a real screen

### Requirement: The phone's Log builds only the rows on screen
The Android Log SHALL show its day headers, cards and Load more as one row list that builds only the rows on screen, change rows in place on a render, and read its label and guided-file names when the Log reloads, not on every render.

#### Scenario: Load more after scrolling
- **WHEN** 15 sessions are shown and the user taps Load more
- **THEN** the next rows are added after the loaded ones and the rows already there stay as they were
- **TEST** `meditate-android/src/app.rs::put_rows_changes_a_list_in_place`
- **TEST** `meditate-android/src/app.rs::the_log_is_one_virtualized_row_list`

#### Scenario: A delete and its Undo
- **WHEN** a card is deleted and then brought back with Undo
- **THEN** the card leaves and returns without the Log reading labels or guided names again
- **TEST** `meditate-android/src/app.rs::the_log_reads_its_names_on_reload_only`

#### Scenario: A label or guided file renamed while the Log is loaded
- **WHEN** a label or a guided file is renamed here or by a sync
- **THEN** every card shows the new name: a label change reloads the Log, a guided change re-reads the names
- **TEST** `meditate-android/src/app.rs::the_log_reads_its_names_on_reload_only`

#### Scenario: The names cannot be read on a reload
- **WHEN** the Log reloads and reading the label or guided names fails
- **THEN** the cards keep the names the last read gave and the failure is logged (no message yet: #545)
- **TEST** `meditate-android/src/app.rs::log_names_keep_the_last_on_a_failed_read`
- **TEST** `meditate-android/src/app.rs::the_log_reads_its_names_on_reload_only`

### Requirement: The phone's Log day headers show in full
The Android Log's day header SHALL wrap its date and its caption instead of cutting them, and grow with them.

#### Scenario: A long date and caption
- **WHEN** a day header's date and "N sessions · time" together are wider than the phone
- **THEN** both show in full, wrapping onto more lines
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`

### Requirement: The phone's Log cards grow with a wrapping name
An Android Log card SHALL take its height from its content at its own width, so a wrapping file or label name never pushes the note out of the card.

#### Scenario: A guided card with a three-line file name
- **WHEN** a guided session's file name wraps to three lines on its card at 360 px
- **THEN** the card takes its height from its content at its width, so it grows and its note stays inside it
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`

### Requirement: Log times follow the device's clock setting
A Log entry's start time SHALL follow the device's 12- or 24-hour setting, on Linux the desktop's and on the phone the phone's, falling back to 24 hours when the setting can't be read.

#### Scenario: 12-hour clock
- **WHEN** the clock is set to 12 hours and a session started at 14:05
- **THEN** its Log entry shows 2:05 PM
- **TEST** `meditate-core/src/format.rs::time_of_day_follows_the_clock_format`

#### Scenario: A language that puts AM or PM first
- **WHEN** the clock is set to 12 hours in Chinese or Korean and a session started at 14:05
- **THEN** its Log entry shows the afternoon marker before the time, as the platform writes it ("下午2:05" on the phone)
- **TEST** `meditate-core/src/format.rs::the_marker_goes_where_the_language_puts_it`

#### Scenario: The Linux setting can't be read
- **WHEN** the desktop answers with no clock setting, or with 24h
- **THEN** the Log shows 14:05
- **TEST** `meditate-gtk/src/format.rs::the_desktop_clock_setting_picks_the_hours`

### Requirement: Editing a session's time follows the same clock setting
The Edit Session dialog SHALL show the start hour the way the Log does, "14" under a 24-hour setting and "2 PM" under a 12-hour one, stepping through the day from midnight to 11 PM and saving the hour shown.

#### Scenario: Editing a 14:05 session under a 12-hour setting
- **WHEN** the clock is set to 12 hours and the user edits a session that started at 14:05
- **THEN** the Hour row shows 2 PM, and saving it unchanged keeps 14:05
- **TEST** `meditate-core/src/format.rs::the_hour_field_reads_and_types_in_the_clock_format`

#### Scenario: Stepping across noon and the day's ends
- **WHEN** the clock is set to 12 hours and the user steps the hour up from 11 AM, or down from 12 AM
- **THEN** it reads 12 PM after 11 AM, and stops at 12 AM and at 11 PM, as the 24-hour row stops at 0 and 23
- **TEST** `meditate-core/src/format.rs::the_hour_field_reads_and_types_in_the_clock_format`

#### Scenario: Typing an hour
- **WHEN** the clock is set to 12 hours and the user types "2 pm", "14" or a bare "2" into the Hour row of an afternoon session
- **THEN** each reads as 14:00's hour; a bare number keeps the half of the day the row showed
- **TEST** `meditate-core/src/format.rs::the_hour_field_reads_and_types_in_the_clock_format`

### Requirement: A crashed session that can't be saved is kept and said
When the session left by a crash can't be saved at startup, the app SHALL keep it, say "The session from before the crash couldn't be saved. Meditate tries again at the next start.", and save it at the next start or when the next session starts.

#### Scenario: Saving the rescued session fails
- **WHEN** saving the crashed session fails at startup
- **THEN** the database opens, the notice is returned and the session is still kept
- **AND** at the next start without the failure, it lands in the Log
- **TEST** `meditate-core/src/startup.rs::a_failed_rescue_keeps_the_session_for_the_next_start`

#### Scenario: A new session starts before the next start
- **WHEN** a kept session from a crash exists and a new session writes its first heartbeat
- **THEN** the kept session lands in the Log first, and the new one is tracked
- **TEST** `meditate-core/src/db/session_in_progress.rs::a_new_session_saves_a_kept_one_first`

#### Scenario: Another session is discarded while one is kept
- **WHEN** a session kept from a crash exists and another session is discarded or ends at 0 s
- **THEN** the kept session is still there to be saved
- **TEST** `meditate-core/src/db/session_in_progress.rs::a_discard_leaves_a_kept_session`

#### Scenario: The time zone changes during a session
- **WHEN** the device's time zone changes while a session runs, then the session is saved or discarded
- **THEN** it keeps the start time it began with, at most one Log entry exists for it, and nothing is recovered at the next start
- **TEST** `meditate-android/src/app.rs::a_session_keeps_the_start_text_of_its_start`
- **TEST** `meditate-gtk/src/timer/mod.rs::a_session_keeps_the_start_text_of_its_start`

#### Scenario: The phone rebuilds its screen with a session on it
- **WHEN** the phone rebuilds its screen in the same process while a session runs or waits on its Done page
- **THEN** that session lands in the Log with the recovery notice and its Undo, as after a crash
- **TEST** `meditate-core/src/startup.rs::a_rebuilt_screen_saves_the_session_its_old_screen_held`

#### Scenario: The rescue on a rebuilt screen fails
- **WHEN** saving the old screen's session fails on the rebuild, and a new session starts in the same process
- **THEN** the new session saves the old one to the Log first, it is never overwritten
- **TEST** `meditate-core/src/startup.rs::a_rebuilt_screen_whose_rescue_failed_keeps_the_old_session`

### Requirement: Edit Session on the phone saves what the user sees
The phone's Edit Session SHALL offer Save by the same length rule Linux uses, show the date as the rest of the app does, and save the note including the word still being typed.

#### Scenario: An edited session set to 0:00
- **WHEN** a session from the Log is edited and its length set to 0 h 0 min
- **THEN** Save is offered exactly when core's edit rule gives a length, as on Linux
- **TEST** `meditate-android/src/app.rs::edit_save_follows_core`

#### Scenario: The date row in German
- **WHEN** Edit Session opens on a session from 5 December 2026 with the phone in German
- **THEN** the Date row shows the phone's short date with year ("5. Dez. 2026"), not "2026-12-05"
- **TEST** `meditate-android/src/app.rs::edit_date_row_uses_the_apps_date`

#### Scenario: Save while typing the last word
- **WHEN** the user types "calm" into the note and taps Save with the keyboard still up
- **THEN** the saved note ends with "calm"
- **TEST** `meditate-android/src/app.rs::edit_save_lets_go_of_the_note_first`

### Requirement: The phone's date and time pickers open on the session
Each time the phone's date or time picker opens in Edit Session, it SHALL show the session's current date or time, and Back SHALL close it without changing the session.

#### Scenario: A cancelled pick, then the picker again
- **WHEN** the user picks another day, taps Cancel, and opens the date picker again
- **THEN** it shows the session's date, and OK keeps that date
- **MANUAL** on the emulator: pick 1 Dec on a 4 Dec session, Cancel, reopen: the picker shows 4 Dec (Slint builds a popup anew on each show; its state can't be read on the host)

#### Scenario: Back with a picker open
- **WHEN** the date or time picker is open and the user presses Back
- **THEN** the picker closes, Edit Session stays open with its edits, and the app stays in front (not yet while the picker's own text field has the focus: its keyboard mode, its typed date; that waits for Slint)
- **TEST** `meditate-android/src/app.rs::back_closes_an_open_picker`

### Requirement: An edited long session can get its hours back
Custom Time SHALL let an edited session's hours go up to its stored length when that is longer than 23 hours, in both apps, also after the edit lowered them.

#### Scenario: A 30 h session lowered to 25 h and raised again
- **WHEN** a 30 h session is edited, Custom Time set to 25 h, and Custom Time opened again
- **THEN** the hours go up to 30 again, on the phone as on Linux
- **TEST** `meditate-core/src/format.rs::custom_time_keeps_an_edited_sessions_hours`

### Requirement: A Log card shows two lines of its note
A Log card on the phone SHALL show at most two lines of its session's note, ending in "…" when the note is longer, as on Linux.

#### Scenario: A long note
- **WHEN** a session's note runs to five lines at the card's width
- **THEN** its card shows the first two lines with "…" at the end of the second
- **TEST** `meditate-android/src/app.rs::a_log_note_shows_two_lines`

### Requirement: A cleared guided file name stays cleared
An edit that clears a session's guided file name SHALL clear it on every device running this release or later unless a device on 26.11.0 or 26.11.1 edits the session afterwards (it sends the old name again); only an edit that carries no name at all keeps the stored one.

#### Scenario: An edit clears the file name and syncs
- **WHEN** a session played from a local folder file "Body Scan" is edited to have no file name and the edit syncs to a second device on this release
- **THEN** neither device names a file on the session's card
- **TEST** `meditate-core/src/db/sessions.rs::a_cleared_file_name_stays_cleared_on_every_device`

#### Scenario: An app from before file names edits a session whose name was cleared
- **WHEN** the name was cleared and a device on a release from before file names (26.10.1) then edits the note
- **THEN** the session still names no file
- **TEST** `meditate-core/src/db/sessions.rs::an_older_apps_edit_after_a_clear_keeps_it_cleared`

### Requirement: A saved session survives a power cut
Saving a new session (at its end, recovered after a crash, or added by hand) or an edited one SHALL be written through to the disk before Save returns, in both apps, so a power cut right after Save loses neither, even before it syncs.

#### Scenario: A new session is saved
- **WHEN** a finished session is saved, a crashed one is recovered, or one is added by hand
- **THEN** its write is a durable one, and writes that follow (a setting, a slider) stay fast
- **TEST** `meditate-core/src/db/sessions.rs::saving_a_session_writes_it_through_to_disk`

#### Scenario: An edited session is saved
- **WHEN** a session's note is edited and saved
- **THEN** its write is a durable one; an edit that changes nothing writes nothing
- **TEST** `meditate-core/src/db/sessions.rs::saving_an_edit_writes_it_through_to_disk`

### Requirement: Edit Session's time dial follows the finger
On the phone, the time picker's dial SHALL let the hand be dragged to any hour or minute, and SHALL snap a tapped minute to the nearest five.

#### Scenario: Dragging the minute hand
- **WHEN** the user opens Edit Session's time picker, switches to minutes and drags the hand from 10 to 37
- **THEN** the hand follows the finger, the minutes read 37 on lift, and OK saves that minute
- **MANUAL** on the API 35 emulator: drags on the dial run only in the Slint UI; host tests can't send them.

#### Scenario: Dragging the hour hand to an inner-ring hour (24-hour clock)
- **WHEN** with the 24-hour clock the user drags the hour hand from 7 on the outer ring to 19 on the inner ring and lifts
- **THEN** the hour reads 19 and the picker moves on to the minutes
- **MANUAL** on the API 35 emulator.

#### Scenario: Tapping a minute
- **WHEN** the user taps the dial near 37 minutes
- **THEN** the minutes read 35
- **MANUAL** on the API 35 emulator.

### Requirement: Edit Session's time picker keeps AM and PM
On the phone, the time picker SHALL return the time it shows: with the 12-hour clock it SHALL open in the time's half of the day with the hour as 1 to 12, keep AM or PM when an hour is picked on the dial, and in keyboard mode, with either clock, SHALL return the typed time.

#### Scenario: Picking an hour on the dial in the afternoon (12-hour clock)
- **WHEN** with the 12-hour clock the user edits a session that started at 20:45, opens the time picker, taps 2 on the dial and then OK, then Save
- **THEN** the session starts at 14:45 (2:45 PM in the Log)
- **MANUAL** on the API 35 emulator; Slint's `tests/cases/input/material_time_picker_12_hour.slint` (#15417) runs against our file in a Slint checkout.

#### Scenario: An afternoon time opens as PM (12-hour clock)
- **WHEN** with the 12-hour clock the user opens the time picker of a session that started at 15:20
- **THEN** the hour reads 3, PM is selected and the dial marks 3
- **MANUAL** on the API 35 emulator; same Slint test.

#### Scenario: A typed time is saved
- **WHEN** the user switches the time picker to the keyboard, types 7 and 05, taps PM (12-hour clock) and OK, then Save; and with the 24-hour clock types 19 and 05
- **THEN** the session starts at 19:05 both times
- **MANUAL** on the API 35 emulator; same Slint test.

### Requirement: The laptop Log changes only the cards a change touches
On the laptop, a delete, Undo, delete going through, Load more or save in the Log SHALL leave every other card and day section where it is, so a long Log does not freeze.

#### Scenario: Several pages loaded, then a delete, Undo and Load more
- **WHEN** several pages are loaded and a card is deleted, brought back with Undo, deleted for good, and Load more is pressed
- **THEN** the other cards and the day sections are the same widgets as before, each day shows its cards in order with the right caption under one header (also a day split by a page), and a day left empty is gone until Undo brings it back
- **TEST** `meditate-gtk/src/log/mod.rs::a_log_change_keeps_the_cards_it_does_not_touch`

#### Scenario: A change after midnight
- **WHEN** the Log stayed open past midnight and a card is deleted, saved or loaded
- **THEN** every day kept on the feed reads its header anew, so yesterday's day no longer says "Today"
- **TEST** `meditate-gtk/src/log/mod.rs::a_log_change_keeps_the_cards_it_does_not_touch`

#### Scenario: Seen on the Librem 5
- **WHEN** ten pages are loaded and a card is deleted, Undo pressed, a delete goes through, Load more pressed and a note saved
- **THEN** each step costs about as much as with one page loaded, and the main thread replies within 0.5 s (the rest is drawing, not the Log)
- **MANUAL** stall timing needs the real phone
