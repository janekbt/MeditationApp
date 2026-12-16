# Guided

## Purpose
Guided mode plays the user's own guided-meditation audio: files imported
into the synced library, a one-off Open File pick, or files in a local
folder the user manages outside the app.

## Requirements

### Requirement: A local folder is played in place and stays on the device
The app SHALL play audio files from the chosen local folder where they are, without copying them, and SHALL never send anything about them to the sync server.

#### Scenario: Audio files at every depth are listed, other files are not
- **WHEN** the chosen folder holds `a.mp3`, `notes.txt` and `Sleep/Short/b.ogg`
- **THEN** the folder's files are `a.mp3` and `Sleep/Short/b.ogg`
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_scan_keeps_audio_files_at_every_depth`

#### Scenario: Starring, playing and scanning write nothing to sync
- **WHEN** a folder is scanned, a file starred and a session from it saved
- **THEN** the only new sync event is the session itself
- **TEST** `meditate-core/src/db/local_guided_files.rs::local_folder_changes_write_no_sync_event`

#### Scenario: A local file plays on the phone without a copy
- **WHEN** the user picks a 40-minute file from the Local Folder on Android and starts a session
- **THEN** it plays, and the app's storage does not grow by the file's size
- **MANUAL** play on the FP5 and compare the app's storage in Android settings before and after; content-address playback can't run on the host

### Requirement: Folders view shows one level at a time, at any depth
The Folders view SHALL show the subfolders of the open folder, then its files, each group by name, with each subfolder's own folder and file counts.

#### Scenario: Subfolders come first, then files
- **WHEN** the open folder holds files `b.ogg`, `a.ogg` and folders `Sleep`, `Morning`
- **THEN** the rows are Morning, Sleep, a, b
- **TEST** `meditate-core/src/local_folder.rs::folders_view_lists_subfolders_then_files_by_name`

#### Scenario: A folder row counts only what is directly inside it
- **WHEN** `Sleep` holds two folders and five files, and those folders hold more files
- **THEN** its row says 2 folders, 5 files
- **TEST** `meditate-core/src/local_folder.rs::a_folder_row_counts_its_own_folders_and_files`

#### Scenario: A folder three levels down opens like the top one
- **WHEN** the user opens `Retreats/Autumn 2025/Day 3`
- **THEN** its rows are its own subfolders and files, and the page names "Day 3" under "Retreats / Autumn 2025"
- **TEST** `meditate-core/src/local_folder.rs::folders_view_opens_any_depth`

#### Scenario: Folders whose names differ only in case
- **WHEN** the open folder holds the folders `sleep`, `Sleep` and `SLEEP`
- **THEN** they come in the same order at every start
- **TEST** `meditate-core/src/local_folder.rs::folders_that_differ_only_in_case_keep_their_order`

### Requirement: List view shows every file with its folder, in the chosen order
The List view SHALL show every present file of the folder tree once, with its folder path, sorted by name, length, most played or least played, ties by name.

#### Scenario: Least played puts never-played files first
- **WHEN** files have 0, 3 and 0 plays and the sort is Least played
- **THEN** the two never-played files come first, by name, then the one with 3
- **TEST** `meditate-core/src/local_folder.rs::list_view_sorts_by_each_order_with_ties_by_name`

### Requirement: A file's length is read once and again only when it changed
The app SHALL keep each local file's length and read it again only when the file's size or modification date changed.

#### Scenario: An unchanged file keeps its length on the next scan
- **WHEN** a file's length was read and a later scan sees the same size and date
- **THEN** the file keeps its length and is not read again
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_rescan_keeps_the_length_of_an_unchanged_file`

#### Scenario: A replaced file is read again
- **WHEN** a later scan sees a different size or date for the same file
- **THEN** its length is unknown until it is read again
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_changed_file_needs_its_length_read_again`

#### Scenario: The first scan shows how far it got
- **WHEN** 41 files were found, one is gone, and 29 lengths are read
- **THEN** the folder line says 29 files and the refresh button shows the share read (see the refresh requirement)
- **TEST** `meditate-core/src/local_folder.rs::folder_line_counts_files_still_there`

### Requirement: A saved session counts one play of its local file
Saving a Guided session played from a local file SHALL add one play to that file on this device, together with the session or not at all.

#### Scenario: Saving the session counts the play
- **WHEN** a session from `Sleep/b.ogg` is saved
- **THEN** that file's play count goes from 2 to 3 and the session is in the Log
- **TEST** `meditate-core/src/db/local_guided_files.rs::saving_a_session_counts_one_play_of_its_local_file`

### Requirement: Local files can be starred and show in Starred Files
A local file SHALL be starrable in both views, and starred local files SHALL appear in Starred Files with the library's starred files, marked as a local file.

#### Scenario: A starred local file joins Starred Files
- **WHEN** one library file and one local file are starred
- **THEN** Starred Files lists both, and the local one is marked Local file with its length
- **TEST** `meditate-core/src/local_folder.rs::starred_files_list_library_and_local_files`

### Requirement: A missing local file is kept and shown as missing
A local file that a scan no longer finds SHALL keep its star and plays, SHALL stay in Starred Files marked as not found when starred, and SHALL get them back when it returns.

#### Scenario: A starred file deleted outside the app is marked not found
- **WHEN** a starred file is gone at the next scan
- **THEN** it leaves both views and stays in Starred Files marked not found
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_starred_file_gone_from_the_folder_stays_marked_missing`

#### Scenario: A file that comes back keeps its star and plays
- **WHEN** a missing file with 4 plays and a star is found again
- **THEN** it shows again with 4 plays and its star
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_file_back_in_the_folder_keeps_its_star_and_plays`

#### Scenario: Tapping a missing file selects nothing and says why
- **WHEN** the user taps a starred file marked not found
- **THEN** the current file stays as it was and a message says the file was not found in the local folder
- **MANUAL** tap the row on both apps; widget behaviour

#### Scenario: An unreachable folder changes nothing
- **WHEN** the folder can't be read (moved, access lost, card removed)
- **THEN** no file is marked missing and the Local Folder page shows Folder not reachable with Choose Again
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_failed_scan_changes_no_file`

### Requirement: Local folder data survives a folder change and Wipe Local
Choosing another folder or wiping local data SHALL keep the stars and plays of local files.

#### Scenario: Going back to an earlier folder brings its stars back
- **WHEN** the user switches from folder A to B and back to A
- **THEN** A's files have their stars and plays
- **TEST** `meditate-core/src/db/local_guided_files.rs::changing_the_folder_keeps_the_old_folders_stars_and_plays`

#### Scenario: Wipe Local keeps the local folder
- **WHEN** the user wipes local data after "remote data lost"
- **THEN** the folder, its stars and its plays are still there
- **TEST** `meditate-core/src/db/events.rs::wipe_local_event_log_keeps_the_local_folder`

#### Scenario: A database from the last release opens
- **WHEN** a database written by 26.10.1 is opened
- **THEN** the local folder is empty and every session and library file is unchanged
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_database_from_the_last_release_gains_the_local_folder_table`

### Requirement: The local folder refresh shows that it runs and when it is done
The Local Folder refresh button SHALL spin while the folder or new file lengths are being read. At the end of a scan whose reads failed for some files, it SHALL say how many couldn't be read, after a tapped refresh that read them all, that the folder was refreshed, and after a tapped refresh that couldn't reach the folder, that it is not reachable.

#### Scenario: A tapped refresh says so once when it ends
- **WHEN** the user taps refresh and the folder and all new lengths have been read
- **THEN** one "Folder refreshed" message shows; none while it runs and none for a walk the app started itself
- **TEST** `meditate-core/src/local_folder.rs::a_tapped_refresh_reports_once_when_done`

#### Scenario: A scan with files that can't be read
- **WHEN** a scan, tapped or started by the app, ends and two of its files couldn't be read
- **THEN** one "2 files couldn't be read" message shows, and no "Folder refreshed"
- **TEST** `meditate-core/src/local_folder.rs::a_scan_with_unreadable_files_counts_them`

#### Scenario: A tapped refresh of an unreachable folder shows no success
- **WHEN** the user taps refresh and the folder can't be read
- **THEN** the "can't be reached" banner shows, a "Folder not reachable" message says so wherever the user is, and no "Folder refreshed" message
- **TEST** `meditate-core/src/local_folder.rs::an_unreachable_folder_reports_no_refresh`

#### Scenario: A tapped refresh whose result could not be saved shows no success
- **WHEN** the user taps refresh and saving the scan or a length fails, or the length reading can't start
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." or "Couldn't read audio file" shows and no "Folder refreshed" message
- **TEST** `meditate-core/src/local_folder.rs::a_failed_write_reports_no_refresh`

#### Scenario: A failure while no refresh waits doesn't silence a later one
- **WHEN** starring a file fails to save, and later the user taps refresh and it succeeds
- **THEN** "Folder refreshed" shows
- **TEST** `meditate-core/src/local_folder.rs::a_failure_with_no_tapped_refresh_is_forgotten`

#### Scenario: The percentage counts only this refresh's files
- **WHEN** a folder of 400 read files gains 4 new ones and 1 of them has been read
- **THEN** the button shows 25%, and no number while the folder is still being walked
- **TEST** `meditate-core/src/local_folder.rs::the_refresh_percentage_counts_this_runs_files`

#### Scenario: Spin and message on both apps
- **WHEN** the maintainer adds files to the folder and taps refresh on the laptop and on the phone
- **THEN** the button spins with a rising percentage while the new files appear, then the message shows
- **MANUAL** animation and timing need a real device

### Requirement: A guided file write that fails says so and keeps the audio
A failed guided file write SHALL show "Couldn't save. Try again in a moment; if it keeps failing, free up storage." or "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." and leave the file and its audio in place.

#### Scenario: Delete fails during a sync (laptop)
- **WHEN** the user confirms deleting a guided file and the write fails
- **THEN** "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows with no Undo, the file stays listed and still plays
- **TEST** `meditate-gtk/src/guided.rs::a_failed_delete_keeps_the_audio_file`

#### Scenario: Star or Undo fails (laptop)
- **WHEN** starring a file or undoing its delete fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows
- **TEST** `meditate-gtk/src/db/mod.rs::no_write_result_is_dropped`

#### Scenario: Delete fails on the phone
- **WHEN** a guided delete fails
- **THEN** the message shows and the dialog opens normally next time
- **TEST** `meditate-android/src/app.rs::failed_dialog_writes_say_so_and_close`

#### Scenario: Undo of a delete fails (laptop)
- **WHEN** the user deletes a guided file, taps Undo, and the restore fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows with Undo again, and the audio stays until that offer ends
- **TEST** `meditate-gtk/src/guided.rs::a_failed_delete_keeps_the_audio_file`

#### Scenario: Undo of a delete fails (phone)
- **WHEN** the user deletes a guided file, taps Undo, and the restore fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows with Undo again, and the audio stays until that offer ends
- **TEST** `meditate-android/src/app.rs::a_failed_guided_undo_is_offered_again`

### Requirement: The selected guided file follows renames and deletes
When the selected guided file is renamed or deleted, here or on another device, Setup SHALL show its new name or clear the selection, outside a running or just-ended session.

#### Scenario: The selected file is deleted in Manage Files (laptop)
- **WHEN** "Body Scan" is selected and the user deletes it in Manage Files
- **THEN** Setup shows no file selected, and Start does not fail with a file error
- **TEST** `meditate-gtk/src/timer/imp.rs::manage_files_changes_follow_the_selected_file`

#### Scenario: The selected file is renamed in Manage Files (laptop)
- **WHEN** "Body Scan" is selected and renamed to "Evening Scan"
- **THEN** Setup shows "Evening Scan"
- **TEST** `meditate-gtk/src/timer/imp.rs::manage_files_changes_follow_the_selected_file`

#### Scenario: Another device deletes or renames it (laptop)
- **WHEN** a sync pulls a delete or rename of the selected file while Setup shows
- **THEN** the selection clears or shows the new name; during a session, until it is saved or discarded, it stays as it is
- **TEST** `meditate-gtk/src/timer/imp.rs::manage_files_changes_follow_the_selected_file`

#### Scenario: Another device deletes or renames it (phone)
- **WHEN** a sync pulls a delete or rename of the selected file while Setup shows
- **THEN** the selection clears or shows the new name; during a session, until it is saved or discarded, it stays as it is
- **TEST** `meditate-android/src/app.rs::a_pull_follows_the_guided_file_and_refills_choosers`

#### Scenario: The library can't be read for a moment
- **WHEN** a sync holds the database while Setup checks its selected file
- **THEN** the selection stays as it is, in both apps
- **TEST** `meditate-core/src/guided.rs::the_selected_file_follows_renames_and_deletes`

### Requirement: Undo of a deleted guided file selects it again
When the selected guided file is deleted and the delete is undone, Setup SHALL show that file selected again.

#### Scenario: Undo on the laptop
- **WHEN** "Body Scan" is selected, the user deletes it in Manage Files and taps Undo
- **THEN** Setup shows "Body Scan" selected (core's `GuidedChoice`, which both apps hold)
- **TEST** `meditate-core/src/guided.rs::the_choice_follows_rename_delete_and_undo`

#### Scenario: Undo on the phone
- **WHEN** "Body Scan" is selected, the user deletes it and taps Undo
- **THEN** Setup shows "Body Scan" selected
- **TEST** `meditate-android/src/app.rs::undo_of_a_deleted_guided_file_reselects_it`

#### Scenario: Something else was picked before Undo
- **WHEN** the selected file is deleted, the user picks another file, then taps Undo
- **THEN** the other file stays selected
- **TEST** `meditate-core/src/guided.rs::undo_of_a_delete_selects_the_file_again`

### Requirement: Starred Files marks the selected file
The Starred Files list on the Guided page SHALL show a check on the row of the selected file, in both apps, and on no other row.

#### Scenario: A starred file is picked
- **WHEN** a starred library file is tapped, then a starred local file
- **THEN** the check moves to the local file's row; the library file's row has none
- **MANUAL** row layout on the laptop and the phone

#### Scenario: The selected file is not starred
- **WHEN** the selected file is not in Starred Files
- **THEN** no row in Starred Files shows a check
- **MANUAL** row layout on the laptop and the phone

### Requirement: The phone's Guided buttons sit side by side
On the phone, Manage Imports and Local Folder SHALL sit next to each other under the guided file, each showing its whole text on up to two lines in every language.

#### Scenario: Russian at 360 dp
- **WHEN** the phone is set to Russian and Guided is open at 360 dp
- **THEN** "Управление файлами" and "Локальная папка" sit side by side, wrapped, neither cut off, both buttons as tall as the taller one
- **TEST** `meditate-android/src/app.rs::the_guided_buttons_sit_side_by_side`

#### Scenario: How it looks
- **WHEN** Guided is opened on the phone in German and in Russian
- **THEN** both buttons are side by side, tall enough for their text, and tap like the other buttons
- **MANUAL** wrapping with the real font needs the phone

### Requirement: A guided track plays only with the audio to itself
On the phone, a guided track SHALL start only when Android grants it the audio, SHALL give the audio back in full when it stops, and SHALL pause with its session when the headphones disconnect.

#### Scenario: Starting a guided session during a call
- **WHEN** the user starts a guided session while Android refuses the audio, as during a call
- **THEN** "Couldn't start playback. Check the sound output and that the file still plays, then try again." shows and no session starts
- **TEST** `meditate-android/src/app.rs::a_refused_audio_focus_starts_no_track`

#### Scenario: A guided session after a paused and resumed one
- **WHEN** a guided session is paused and resumed (in the app or from the notification), then ended or discarded, and another guided session is started
- **THEN** the new session starts and its track plays; the player asks for and gives back the audio through one and the same context every time
- **TEST** `meditate-android/src/app.rs::the_guided_player_owns_its_audio_focus`

#### Scenario: On the phone
- **WHEN** the maintainer starts a guided session, pauses and resumes it from the notification, discards it and starts another
- **THEN** the second one plays, and `adb shell dumpsys audio` lists no Meditate entry in the focus stack after it ends
- **MANUAL** on the FP5: Android's focus stack exists only on a phone

#### Scenario: Bluetooth earbuds disconnect during a guided session
- **WHEN** the earbuds disconnect while a guided session plays, and connect again
- **THEN** the session and its track pause instead of playing on the loudspeaker, and resume together when the earbuds are back
- **TEST** `meditate-android/src/app.rs::unplugged_headphones_pause_and_replugging_resumes`

### Requirement: A guided preview that can't play says so
On the phone, Play in Manage Files SHALL show "Couldn't start playback. Check the sound output and that the file still plays, then try again." when the file does not play.

#### Scenario: Play on a file whose audio hasn't arrived yet
- **WHEN** the user taps Play on a synced file whose audio is not on the phone yet
- **THEN** "Couldn't start playback. Check the sound output and that the file still plays, then try again." shows and no row's button shows Stop, also when another row was playing
- **TEST** `meditate-android/src/app.rs::a_guided_preview_that_fails_says_so`

### Requirement: Starred Files stand in the order the user gives them
Moving a row in Starred Files SHALL put it at the new place, with library and local files in any mix, and only the library files' order among themselves SHALL reach other devices.

#### Scenario: A local file moved between two library files
- **WHEN** Starred Files reads library A, library B, local x and x is moved to the second place
- **THEN** it reads A, x, B, and no sync event is written
- **TEST** `meditate-core/src/local_folder.rs::a_local_file_moves_between_library_files_without_sync`

#### Scenario: A library file moved only past local files
- **WHEN** it reads library A, local x, local y, library B and A is moved to the third place
- **THEN** it reads x, y, A, B, and no sync event is written
- **TEST** `meditate-core/src/local_folder.rs::a_library_file_moved_past_only_local_files_writes_no_sync`

#### Scenario: A library file moved past another reaches the other device
- **WHEN** it reads library A, local x, library B and B is moved to the top, then both devices sync
- **THEN** this device reads B, A, x; the other device's Starred Files read B, A; one sync event was written
- **TEST** `meditate-core/src/local_folder.rs::a_library_reorder_reaches_the_other_device`

#### Scenario: The other device reorders the library files
- **WHEN** this device reads library A, local x, library B, C and the other device moves C to the top, then they sync
- **THEN** this device reads C, A, x, B
- **TEST** `meditate-core/src/local_folder.rs::a_reorder_from_another_device_keeps_local_files_in_place`

#### Scenario: A file moved on Manage Imports
- **WHEN** the library holds A, B (not starred), C, Starred Files reads A, local x, C, and C is moved to the top of Manage Imports
- **THEN** Manage Imports reads C, A, B, Starred Files reads C, A, x, and one sync event is written
- **TEST** `meditate-core/src/local_folder.rs::a_move_on_manage_imports_shows_in_starred_files`

#### Scenario: A local file moved between two files imported at the same moment
- **WHEN** two starred library files carry the same import time and a local file is moved between them
- **THEN** Starred Files reads in the new order, and Manage Imports keeps its order, an unstarred file included
- **TEST** `meditate-core/src/db/starred_order.rs::a_move_with_no_room_keeps_the_manage_imports_order`

#### Scenario: A Manage Imports move between two files imported at the same moment
- **WHEN** an unstarred file is moved between two starred library files with the same import time, a local file standing after them
- **THEN** Manage Imports reads in the new order and Starred Files keeps its order
- **TEST** `meditate-core/src/db/starred_order.rs::a_manage_imports_move_with_no_room_keeps_local_places`

#### Scenario: A newly starred local file comes last
- **WHEN** a local file is starred while A, x, B are starred, or unstarred and starred again
- **THEN** it stands last
- **TEST** `meditate-core/src/local_folder.rs::a_newly_starred_local_file_comes_last`

#### Scenario: A drop on its own place
- **WHEN** a row is dropped where it stands
- **THEN** nothing is written
- **TEST** `meditate-core/src/local_folder.rs::a_starred_file_dropped_on_its_place_writes_nothing`

#### Scenario: Starred files from an older version keep their order
- **WHEN** a database from v26.11.0 with two starred library and two starred local files is opened
- **THEN** Starred Files reads the library files by import, then the local files by name, as before
- **TEST** `meditate-core/src/local_folder.rs::starred_files_from_an_older_database_keep_their_order`

#### Scenario: Dragging on Linux and on the phone
- **WHEN** on the Guided Setup a Starred Files row is dragged by its handle and dropped on another row
- **THEN** it stands at that row's place; a swipe elsewhere on a row, or a quick swipe on the handle on the phone, scrolls instead
- **MANUAL** drag needs a pointer or a finger; on Linux and the FP5

#### Scenario: Dragging on Manage Imports
- **WHEN** a Manage Imports row is dragged by its handle and dropped on another row, on Linux or the phone
- **THEN** it stands at that row's place there and in Starred Files
- **MANUAL** drag needs a pointer or a finger; on Linux and the FP5

#### Scenario: Without dragging on Linux
- **WHEN** on Linux a Starred Files or Manage Imports row has the keyboard focus and Alt+Up or Alt+Down is pressed
- **THEN** the file moves one place up or down and keeps the focus; at the top or bottom nothing happens
- **MANUAL** keyboard input on the GTK page; on Linux

#### Scenario: Only local files, moved for the first time
- **WHEN** Starred Files holds only the local files x, y, z, none of them moved before (no order key yet, as on a database written before this fix), and z is moved to the top
- **THEN** it reads z, x, y, and no sync event is written
- **TEST** `meditate-core/src/local_folder.rs::local_files_alone_move_on_the_first_try`

#### Scenario: A newly starred local file comes last with no library file starred
- **WHEN** Starred Files holds only the local files x, y, with or without an order key (a database written before this fix), and the local file a is starred
- **THEN** it reads x, y, a
- **TEST** `meditate-core/src/local_folder.rs::a_star_with_only_local_files_comes_last`

### Requirement: Starring on the Local Folder page keeps the place
Starring or unstarring a file on the Linux Local Folder page SHALL keep the focus on that file's star and the list where it was.

#### Scenario: Starring a file far down the list
- **WHEN** the user scrolls down the Local Folder page (Folders or List view) and stars a file, by mouse or keyboard
- **THEN** the list does not move and the star of that file keeps the focus
- **AND** a length read finishing later does not move the list either
- **MANUAL** On the laptop: a folder with 30 files, scroll to the bottom, click a star, then Tab to a star and press Space; the view stays put. Focus and scrolling need a real window, and the GTK tests run no widgets.

### Requirement: The chosen guided file comes back after a restart
Each device SHALL remember the Guided file chosen last, from the library or the local folder, and choose it again when the app starts, unless the file is gone or not found by then; this memory SHALL stay on the device.

#### Scenario: The app is started again
- **WHEN** a library file is chosen in Guided and the app is closed and started again
- **THEN** the same file is chosen in Guided
- **TEST** `meditate-core/src/guided.rs::the_chosen_file_comes_back_after_a_restart`

#### Scenario: A local folder file is started again
- **WHEN** a local folder file is chosen and the app is started again with the same folder
- **THEN** that file is chosen
- **TEST** `meditate-core/src/guided.rs::a_chosen_local_file_comes_back_after_a_restart`

#### Scenario: The file was deleted before the restart
- **WHEN** the chosen library file is deleted, here or on another device, before the next start
- **THEN** no file is chosen at the next start
- **TEST** `meditate-core/src/guided.rs::a_remembered_file_that_is_gone_stays_unchosen`

#### Scenario: The local file is missing or the folder changed
- **WHEN** the chosen local file is missing, or another local folder is chosen, before the next start
- **THEN** no file is chosen at the next start
- **TEST** `meditate-core/src/guided.rs::a_remembered_local_file_that_is_not_found_stays_unchosen`

#### Scenario: The local file's length was never read
- **WHEN** the chosen local file's length was still unread when the app ended
- **THEN** no file is chosen at the next start, and no notice shows
- **TEST** `meditate-core/src/guided.rs::a_remembered_local_file_without_a_length_stays_unchosen`

#### Scenario: A one-off Open File pick
- **WHEN** a library file is chosen, then a file is opened once with Open File, and the app is started again
- **THEN** no file is chosen
- **TEST** `meditate-core/src/guided.rs::a_one_off_pick_forgets_the_chosen_file`

#### Scenario: Another device chooses a file
- **WHEN** the laptop chooses a file and the devices sync
- **THEN** the phone's chosen file is unchanged
- **TEST** `meditate-core/src/guided.rs::the_chosen_file_stays_on_its_device`

#### Scenario: Android ends the app in the background
- **WHEN** a file is chosen in Guided on the phone, Android ends the app in the background, and the user opens it again
- **THEN** Guided is open with that file chosen
- **MANUAL** on the FP5: choose a file, end the app with `adb shell am kill` while it is in the background, open it; process death needs the phone

### Requirement: A starred guided file starts from the widget
The phone's home-screen widget SHALL list the starred guided files that can start (a library file, or a local file of the current folder that was found and has a length) after the Timer presets and before the Box Breath presets, in the Starred Files order with the second line Starred Files shows, and a tap on one SHALL open Guided and start that file.

#### Scenario: Files between the Timer and Box Breath presets
- **WHEN** Timer and Box Breath presets and two files are starred
- **THEN** the widget shows the Timer presets, then the two files in their Starred Files order, then the Box Breath presets
- **TEST** `meditate-android/src/widget.rs::the_widget_lists_files_between_timer_and_box_breath`

#### Scenario: A starred local file without a length, and one not found
- **WHEN** three local files are starred: one with a length, one whose length isn't read, one not found
- **THEN** the widget lists only the first; Starred Files lists all three
- **TEST** `meditate-android/src/app.rs::the_widget_lists_only_files_that_can_start`

#### Scenario: Tapping a starred file in the widget
- **WHEN** the user taps a starred file in the widget while no session runs
- **THEN** the app opens in Guided with that file chosen and its session starts
- **MANUAL** tap a widget file row on the phone; the widget host can't run on the laptop

#### Scenario: A tap while a session runs
- **WHEN** a session runs or waits to be saved and the user taps a file in the widget
- **THEN** the app shows that session and starts nothing
- **MANUAL** on the phone, during a Timer session tap a widget file row

#### Scenario: The tapped file is gone
- **WHEN** the tapped file was deleted, or the local file is not found or lost its length since the widget was drawn
- **THEN** the app comes forward as the user left it, with a dialog being filled in still open, says "File not found" and starts nothing
- **MANUAL** on the phone: star a local file, rename it on the phone's storage, refresh the folder, tap its widget row

### Requirement: Undo of an auto-finished save takes its play back
Undoing the save of an auto-finished session SHALL remove the play it added to its local file, together with the session.

#### Scenario: Undo after a local file auto-finished
- **WHEN** a session from a local file with 2 plays auto-finishes (3 plays) and the user taps Undo
- **THEN** the session is gone from the Log and the file shows 2 plays
- **TEST** `meditate-core/src/db/local_guided_files.rs::undoing_a_saved_session_takes_its_local_play_back`

#### Scenario: Undo never counts below zero
- **WHEN** the file's count was reset to 0 before the user taps Undo
- **THEN** the file shows 0 plays and the session is gone
- **TEST** `meditate-core/src/db/local_guided_files.rs::undoing_a_save_never_counts_below_zero`

#### Scenario: Undo after the session was already deleted
- **WHEN** the auto-finished session was deleted in the Log before the user taps Undo
- **THEN** the file keeps its count
- **TEST** `meditate-core/src/db/local_guided_files.rs::undo_after_the_session_is_gone_takes_no_play_back`

### Requirement: A guided preview plays like a bell preview
On Linux a guided file's preview SHALL play through the same preview slot as a bell's: after the Bluetooth wake-up lead-in when that is on, and turning the button of the preview it replaces back to Play.

#### Scenario: One preview path for both
- **WHEN** a guided file is previewed
- **THEN** it starts the way a bell preview starts, and the preview it replaces is told it stopped
- **TEST** `meditate-gtk/src/sound.rs::every_preview_plays_through_one_slot`

#### Scenario: On Bluetooth headphones
- **WHEN** the lead-in is on, the output is Bluetooth, and the user previews a guided file after previewing a bell sound
- **THEN** the guided file starts in full after the lead-in, and the bell row's button shows Play
- **MANUAL** on Linux with Bluetooth headphones: audio output can't be checked on the host

### Requirement: The Guided choice follows one rule in both apps
The Guided file on Setup SHALL be built, remembered, restored and followed through rename, delete, Undo and sync by core, in both apps.

#### Scenario: Only an Open File pick waits for its length
- **WHEN** the pick is an Open File pick whose length is not read yet, or a 0 s file whose length is read
- **THEN** the first shows its length being read while Start and Import File wait; a library or Local Folder file, or a pick with its length (also 0 s), is ready
- **TEST** `meditate-core/src/guided.rs::a_pick_waits_only_for_an_unread_length`

#### Scenario: A Local Folder file that isn't found is not picked
- **WHEN** a Local Folder row is missing, belongs to another folder, or has no length
- **THEN** a tap doesn't pick it
- **TEST** `meditate-core/src/guided.rs::a_local_file_that_isnt_found_is_not_picked`

#### Scenario: Rename, delete and Undo
- **WHEN** the chosen library file is renamed, deleted, and the delete is undone
- **THEN** the choice shows the new name, then clears and forgets it, then selects the file again
- **TEST** `meditate-core/src/guided.rs::the_choice_follows_rename_delete_and_undo`

### Requirement: A guided delete with Undo goes through core
Deleting a guided file SHALL remove its row at once, keep its audio while Undo is offered, restore the row on Undo, and remove the audio when the offer ends untaken or a name clash stops the restore; any other failure offers Undo again.

#### Scenario: Undo taken
- **WHEN** a guided file is deleted and Undo is tapped
- **THEN** the row is back with its uuid and name, and its audio file is still there
- **TEST** `meditate-core/src/guided.rs::undo_brings_a_deleted_guided_file_back`

#### Scenario: Undo not taken, or not possible
- **WHEN** the Undo offer ends untaken, or the restore fails on a name now taken, or it fails for another reason
- **THEN** in the first two the row stays deleted and its audio file is removed; in the third the audio stays and Undo is offered again
- **TEST** `meditate-core/src/guided.rs::a_guided_delete_drops_its_audio_when_undo_ends`
- **TEST** `meditate-core/src/db/guided_files.rs::an_undo_that_fails_otherwise_keeps_the_audio`

### Requirement: Opening a guided file doesn't block the window
On Linux, the length of a file picked with Open File SHALL be read off the main thread; the file shows on Setup at once with its length being read.

#### Scenario: Open a file
- **WHEN** the user picks a file with Open File
- **THEN** the probe call returns before its result arrives, and the result reaches the main loop afterwards
- **TEST** `meditate-gtk/src/guided.rs::the_open_file_probe_runs_off_the_main_thread`

#### Scenario: A file that can't be read gives the choice back
- **WHEN** "Body Scan" is chosen and remembered, and an Open File pick fails while its length is read (or a late result arrives for a pick no longer shown)
- **THEN** "Body Scan" is chosen again and still remembered; the late result changes nothing
- **TEST** `meditate-core/src/guided.rs::a_failed_open_file_keeps_the_choice_before`

#### Scenario: Start while the length is read
- **WHEN** Space, a media key or the widget starts a session while the Open File pick's length is read
- **THEN** nothing starts, "Reading length" shows, and no Undo notice is dismissed
- **TEST** `meditate-gtk/src/timer/imp.rs::a_failed_guided_track_pauses_and_says_so`

#### Scenario: A long file without a length header
- **WHEN** a long MP3 without a Xing header is opened on the Librem 5
- **THEN** the window stays responsive while "reading length" shows, then the length appears
- **MANUAL** on the Librem 5: the probe's speed depends on the device

### Requirement: A slow file says it is slow
On Linux, a file picked with Open File or imported that takes more than 5 s to open SHALL say "This file took too long to open. Copy it to this device and try again.", not "This file has no audio track. Pick an audio file.". (A Local Folder file's length read goes with the Local Folder job in core, P7 part 4.)

#### Scenario: The probe times out
- **WHEN** the probe's wait for the file runs out
- **THEN** the error is a timeout, not `NoAudioTrack`
- **TEST** `meditate-gtk/src/guided.rs::a_probe_that_times_out_says_so`

### Requirement: Guided audio that fails mid-session pauses it
In both apps, a playback error of the guided track during a session SHALL pause the session and say "Guided audio stopped playing. Check the sound output, then start the session again.".

#### Scenario: The track fails
- **WHEN** the guided track's player reports an error while the session runs
- **THEN** the playback's error callback runs, and the session's callback drops the player, then pauses and shows the notice, so Resume runs on without sound
- **TEST** `meditate-gtk/src/guided.rs::a_guided_playback_error_reaches_the_session`
- **TEST** `meditate-gtk/src/timer/imp.rs::a_failed_guided_track_pauses_and_says_so`

#### Scenario: The track fails on the phone
- **WHEN** the guided track's player on the phone reports an error while the session runs
- **THEN** the session pauses and "Guided audio stopped playing. Check the sound output, then start the session again." shows; no end bell rings
- **TEST** `meditate-android/src/app.rs::a_track_error_pauses_the_session_and_says_so`

#### Scenario: The output device goes away
- **WHEN** a guided session plays over USB or Bluetooth headphones and they are unplugged or switched off
- **THEN** either the audio moves to the speakers, or the session pauses with the notice
- **MANUAL** on Linux with removable headphones: device loss can't be made on the host

### Requirement: A local file shows once its length is read
A Local Folder file SHALL show in the Folders view, the List view, the folder line's count, Starred Files and the widget only while its length is known, so every file shown can be chosen and started at once.

#### Scenario: Files appear while the first scan reads
- **WHEN** a scan found three files and has read the length of one
- **THEN** the views, the folder line and the folder rows count and show that one file
- **TEST** `meditate-core/src/local_folder.rs::a_file_shows_once_its_length_is_read`

#### Scenario: A starred file being read again
- **WHEN** a starred file changed on disk and its new length is still being read
- **THEN** Starred Files and the widget mark it not found, and it can't be picked, until the length is in
- **TEST** `meditate-core/src/local_folder.rs::a_starred_file_being_read_again_is_not_offered`

### Requirement: The Local Folder refresh runs by one rule in both apps
Both apps SHALL walk the folder, read each unread length once per scan, and handle a folder change, a failed save and a failed read the same way.

#### Scenario: A scan reads each unread file once
- **WHEN** a scan finds three files without a length while one of them is still queued from the scan before
- **THEN** three lengths are read, each once, and the refresh share counts three
- **TEST** `meditate-core/src/local_folder.rs::a_scan_reads_each_unread_file_once`

#### Scenario: Another folder is chosen during the walk
- **WHEN** the user chooses another folder while the old one is still walked
- **THEN** the old walk is stored under the old folder, none of its lengths is read, and the new folder is walked next
- **TEST** `meditate-core/src/local_folder.rs::a_folder_chosen_during_the_walk_is_walked_next`

#### Scenario: A scan that can't be saved
- **WHEN** the walk succeeds but storing it fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows, no length is read and the folder is not called unreachable
- **TEST** `meditate-core/src/local_folder.rs::a_scan_that_cant_be_saved_reads_no_lengths`

#### Scenario: A file changes again, is deleted, or the folder goes while lengths are read
- **WHEN** a scan no longer lists a file waiting to be read (deleted, back to the version being read), or finds the folder unreachable
- **THEN** that waiting read is dropped, so no "couldn't be read" comes for it
- **TEST** `meditate-core/src/local_folder.rs::a_waiting_file_the_next_scan_no_longer_asks_for_is_not_read`
- **TEST** `meditate-core/src/local_folder.rs::a_file_back_to_the_version_being_read_drops_the_newer_one`

#### Scenario: A walk that can't start
- **WHEN** the phone can't start the folder's walk, after a tapped refresh while lengths are still read
- **THEN** the page shows the folder as not reachable, and a later scan the user didn't tap says nothing
- **TEST** `meditate-core/src/local_folder.rs::a_walk_that_cant_start_reports_nothing_later`

#### Scenario: A file that couldn't be read is tried again only on request
- **WHEN** a file's read failed, and a walk the user didn't tap runs later, then the user taps refresh
- **THEN** the untapped walk doesn't read it again, and the tapped refresh does
- **TEST** `meditate-core/src/local_folder.rs::a_failed_file_is_read_again_only_on_a_tapped_refresh`

### Requirement: A length is stored only for the file it was read from
A length read SHALL be stored only while the file still has the size and date it had when the read began.

#### Scenario: The file is replaced while its length is read
- **WHEN** a rescan sees a new size or date for a file whose old version is still being read
- **THEN** the late result is dropped, and the file is read again and shows with its new length
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_length_read_for_a_replaced_file_is_not_stored`
- **TEST** `meditate-core/src/local_folder.rs::a_dropped_length_is_read_again`

### Requirement: File and folder rows read the same in both apps
A Local Folder file row SHALL show its folder (in the List view), its length and its plays, and a folder row only the counts that aren't zero.

#### Scenario: Rows of a folder with subfolders and files
- **WHEN** a folder holds two subfolders and no files, and a file in the List view was never played
- **THEN** the folder row says "2 folders", and the file row says its folder, its length and "never played"
- **TEST** `meditate-core/src/local_folder.rs::rows_show_only_what_is_there`

### Requirement: On Linux reading lengths rebuilds the page at most once a second
On Linux, while lengths are read, each open Local Folder page SHALL be rebuilt at most once a second and once when the reading ends, and a closed page SHALL be freed.

#### Scenario: Ten lengths read within a second
- **WHEN** ten lengths are read within one second while the page is open
- **THEN** the page is rebuilt at most twice, and once the reading ends it shows all ten files
- **TEST** `meditate-gtk/src/local_folder.rs::many_lengths_rebuild_the_page_once_a_second`

#### Scenario: Going back from a subfolder
- **WHEN** the user opens a subfolder page and goes back
- **THEN** the subfolder page is freed and no later scan rebuilds it
- **TEST** `meditate-gtk/src/local_folder.rs::a_closed_local_folder_page_is_freed`

### Requirement: A guided track on the phone reports only for itself
On the phone, the end, the error and the opening of a guided track SHALL act only on the playback they belong to, and each SHALL act once.

#### Scenario: An older playback ends after a new one started
- **WHEN** a Manage Files preview or an earlier track ends just as a guided session starts
- **THEN** the new session goes on and does not enter Overtime
- **TEST** `meditate-android/src/app.rs::an_end_from_an_older_playback_is_ignored`

#### Scenario: A call during a Manage Files preview
- **WHEN** a call or another app takes the audio while a preview plays
- **THEN** the preview stops and its row shows Play again
- **TEST** `meditate-android/src/app.rs::a_call_stops_a_preview`

#### Scenario: The phone hands each signal over once
- **WHEN** the phone reports an end of track, a focus loss, a notification tap, import progress and a length in one tick
- **THEN** each is read once, in order, and none comes back on the next tick
- **TEST** `meditate-android/src/app.rs::the_event_queue_text_parses_each_kind`
- **MANUAL** in the emulator: fail a length read, refresh twice; the old result doesn't come back. The Kotlin queue can't run on the host

### Requirement: A guided Start on the phone waits for its track
On the phone, Start of a guided file SHALL open the file without blocking the app and SHALL start the session only once the track plays.

#### Scenario: A file that takes a while to open
- **WHEN** the user taps Start on a file that takes a while to open
- **THEN** Start shows "Opening file" and can't be tapped, the app stays usable, and the session starts when the track plays
- **TEST** `meditate-android/src/app.rs::a_session_starts_when_its_track_plays`

#### Scenario: A file that can't be opened
- **WHEN** the file fails to open, or doesn't open within 30 seconds
- **THEN** "Couldn't start playback. Check the sound output and that the file still plays, then try again." or "This file took too long to open. Copy it to this device and try again." shows and no session starts
- **TEST** `meditate-android/src/app.rs::a_track_that_cant_open_starts_no_session`

#### Scenario: The setup changes, the app leaves the screen or a call comes while the file opens
- **WHEN** the user changes the mode, picks another file, plays a preview or leaves the app, or a call takes the audio, while Start shows "Opening file"
- **THEN** the open is cancelled and no session starts; for the call, "Couldn't start playback. Check the sound output and that the file still plays, then try again." shows, as when Android refuses the audio at the tap
- **TEST** `meditate-android/src/app.rs::changing_the_setup_while_opening_cancels_it`

#### Scenario: A file from a cloud folder
- **WHEN** a Local Folder on Nextcloud or Drive holds a file not yet on the phone and the user taps Start
- **THEN** the app doesn't freeze, and the session starts once the file has arrived
- **MANUAL** on the phone with a cloud document provider; the emulator has none signed in

### Requirement: A local file gone since the scan says so when it should play
When a Local Folder file can't be found where the last scan saw it at the start of a session, the app SHALL say the file was not found in the local folder and SHALL offer a Refresh button that refreshes the folder; it SHALL NOT look for the file anywhere else.

#### Scenario: The phone starts a file deleted since the scan
- **WHEN** a Local Folder file is deleted outside the app after the scan and its session is started on the phone
- **THEN** no session starts, and the snackbar says the file was not found in the local folder, not that playback failed
- **TEST** `meditate-android/src/app.rs::a_file_gone_at_the_start_says_it_is_missing`

#### Scenario: Linux starts a file deleted since the scan
- **WHEN** the same happens on Linux
- **THEN** no session starts, and the toast says the file was not found in the local folder instead of "Couldn't start playback. Check the sound output and that the file still plays, then try again."
- **TEST** `meditate-gtk/src/guided.rs::a_local_file_gone_since_the_scan_is_missing`

#### Scenario: Refresh on the message refreshes the folder
- **WHEN** the user taps Refresh on that message
- **THEN** the folder is walked as by the Local Folder page's refresh button: the gone file leaves the lists, and the end says how it went, "Folder not reachable" too
- **MANUAL** delete a scanned file, start it, tap Refresh, in both apps (a snackbar and a toast button; simulated on the emulator and in Xephyr)

### Requirement: The local folder is walked only on request
The app SHALL walk the chosen local folder only when a folder is chosen and when the user taps Refresh (on the Local Folder page or on a missing file's message), and quietly at start when a refresh of it didn't end or an older version scanned it last.

#### Scenario: Entering Guided or opening the page walks nothing
- **WHEN** the user switches to the Guided mode or opens the Local Folder page, and a file was added to the folder outside the app since the last walk
- **THEN** no walk runs, the button doesn't spin, and the new file shows only after Refresh
- **MANUAL** both apps (simulated in Xephyr and on the emulator): add a file outside, switch modes and open the page, see nothing new, tap Refresh, see it

#### Scenario: The first start after the update fills in what the phone opens files by
- **WHEN** either app starts on a database whose chosen folder the last release scanned
- **THEN** the folder is walked once without a "Folder refreshed" message, and a start of one of its files, the remembered one too, plays it
- **TEST** `meditate-core/src/local_folder.rs::a_folder_scanned_by_the_last_release_is_walked_once`

#### Scenario: A refresh the app was closed in goes on at the next start
- **WHEN** the app is closed during a refresh (its walk or its length reads), or the refresh couldn't reach the folder, and the app is started again
- **THEN** the folder is walked once more without a "Folder refreshed" message, the files appear, and only files that can't be read are reported; after a refresh that ended, nothing is walked at start, so a file that couldn't be read waits for a tapped refresh
- **TEST** `meditate-core/src/local_folder.rs::a_refresh_the_app_was_closed_in_goes_on_at_the_next_start`

### Requirement: The phone's Guided rows show their text in full
The Android Guided Setup's current-file row and the empty Starred Files row SHALL wrap their text and grow with it instead of cutting it.

#### Scenario: No file starred, at phone width
- **WHEN** Guided has no starred file on a 360 px phone, in English and in German
- **THEN** the hint "Tap Open File then Import File, or star a file in Manage Imports" shows in full on two or more lines, and the row is at least as tall as before
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`

#### Scenario: A long file name
- **WHEN** the current guided file has a name longer than the row
- **THEN** the name wraps and shows in full, the row grows, nothing ends in "…"
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`

### Requirement: The phone's file rows grow with a wrapping name
The Android Starred Files rows and the Local Folder page's folder and file rows SHALL grow with their wrapping text instead of cutting it at 64 px.

#### Scenario: A long starred file name in Russian
- **WHEN** a starred file has a name that wraps to three lines at 360 px
- **THEN** its row grows and every line shows; a row whose text fits stays 64 px
- **TEST** `meditate-android/src/app.rs::long_names_wrap_and_rows_grow`

#### Scenario: A long Local Folder entry in Russian
- **WHEN** a Local Folder file or the folder line wraps to three lines at 360 px
- **THEN** its row grows and every line shows; a row whose text fits stays 64 px
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`

### Requirement: The phone's Manage Imports subtitle shows in full
The Android Manage Imports list SHALL wrap a file's subtitle (where it comes from, its length, how often it was played) instead of letting it push the row's buttons out.

#### Scenario: A long subtitle in Russian
- **WHEN** the phone is in Russian and a file's subtitle in Manage Imports is wider than its row at 360 px
- **THEN** the subtitle wraps onto more lines; the preview, rename and delete buttons stay in view
- **TEST** `meditate-android/src/app.rs::long_names_wrap_and_rows_grow`

### Requirement: An unreadable subfolder keeps its files
A local folder scan that can't read one of its subfolders SHALL keep that subfolder's files as they were, not missing, and a refresh the user tapped SHALL say at its end how many folders couldn't be read, on both apps.

#### Scenario: A subfolder loses its access
- **WHEN** a folder with "Sleep/Body scan.ogg" (starred) and "Walking.ogg" is scanned again and "Sleep" can't be read
- **THEN** "Body scan.ogg" stays in both views and in Starred Files as found, "Walking.ogg" is read as usual
- **TEST** `meditate-core/src/db/local_guided_files.rs::an_unreadable_subfolder_keeps_its_files`

#### Scenario: The walk reports the subfolder it skipped
- **WHEN** a folder on disk has a subfolder without read permission
- **THEN** the walk returns the other files and names the skipped subfolder
- **TEST** `meditate-core/src/db/local_guided_files.rs::the_walk_names_a_subfolder_it_cannot_read`

#### Scenario: The end of the scan counts folders and files
- **WHEN** a tapped refresh ends with one folder unread; with two folders unread; with two files and one folder unread; and a walk the app started itself ends with one folder unread
- **THEN** it reports one folder; two folders; two files and one folder, and no "Folder refreshed"; the app's own walk keeps the files and says nothing
- **TEST** `meditate-core/src/local_folder.rs::a_scan_with_unread_folders_counts_them`

#### Scenario: The messages in both apps
- **WHEN** the scan reports one folder, three folders, and two files with one folder
- **THEN** Linux shows "1 folder couldn't be read", "3 folders couldn't be read", "2 files and 1 folder couldn't be read"
- **TEST** `meditate-gtk/src/local_folder.rs::the_scan_messages_count_folders_and_files`

#### Scenario: The same messages on the phone in every language
- **WHEN** the phone shows one of the nine languages and the scan reports folders, or files and folders
- **THEN** the message is in that language
- **TEST** `meditate-android/src/app.rs::the_scan_messages_are_translated`

#### Scenario: A folder the phone can't list
- **WHEN** on the phone a Local Folder's subfolder query throws (provider error, lost grant)
- **THEN** the scan names that subfolder instead of dropping it, and the app reads it as one it couldn't read
- **TEST** `meditate-android/src/app.rs::a_scan_drop_names_the_folders_it_skipped`

### Requirement: A picked file whose name can't be read still imports
A guided or bell file pick whose provider can't tell the file's name SHALL import it under the generic name, or say why it couldn't be copied.

#### Scenario: An offline cloud file without a name
- **WHEN** the user picks a file and the provider fails the name query
- **THEN** the import goes on under "Audio file", or, when the copy fails too, its error shows as for any failed copy
- **MANUAL** on the phone with a cloud provider offline; the provider exists only on a device

### Requirement: A Local Folder file that can't be read says why
On the phone, when a tapped Local Folder file can't be read from the database, the app SHALL show "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate.", select nothing, and leave a running folder refresh as it is.

#### Scenario: The database is locked during a refresh
- **WHEN** the user taps a Local Folder file while a refresh runs and the read fails
- **THEN** "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." shows, not "Couldn't save. Try again in a moment; if it keeps failing, free up storage.", and the refresh still ends with its own message
- **TEST** `meditate-android/src/app.rs::a_local_file_read_that_fails_says_so`

#### Scenario: A row gone since the list was drawn
- **WHEN** the user taps a Local Folder file whose row a refresh has just removed
- **THEN** "File not found in the local folder. Refresh to look for it again." shows and nothing is selected
- **TEST** `meditate-android/src/app.rs::a_failed_read_says_so_and_changes_nothing`

### Requirement: The name dialog's import says why it can't start
On the phone, when the name dialog's import can't start because the picked file, the app or its folder is missing, the app SHALL show "Couldn't import this file. Check that it is a sessions export from Meditate, Insight Timer or Meditation Assistant." and keep the picked file for another try.

#### Scenario: The app folder is missing
- **WHEN** the user confirms a name for a picked guided file and the app's folder can't be found
- **THEN** "Couldn't import this file. Check that it is a sessions export from Meditate, Insight Timer or Meditation Assistant." shows and confirming again tries again
- **TEST** `meditate-android/src/app.rs::the_name_dialog_import_says_why_it_cannot_start`

### Requirement: A file the scan can't look at keeps its place
A local folder scan that finds a guided audio file but can't look at it SHALL keep that file as it was, not missing, and a refresh the user tapped SHALL count it among the files that couldn't be read, on both apps; a link whose target is gone SHALL still count as gone.

#### Scenario: A file that can't be looked at, and a link to a deleted file
- **WHEN** a scanned folder holds "Sleep/Body scan.ogg", which can't be looked at (a link to itself), and "Old.ogg", a link to a deleted file
- **THEN** the walk names "Sleep/Body scan.ogg" as one it couldn't look at and leaves "Old.ogg" out
- **TEST** `meditate-core/src/db/local_guided_files.rs::the_walk_names_a_file_it_cannot_look_at`

#### Scenario: The file stays in the lists
- **WHEN** a folder with "Body scan.ogg" (starred) and "Body scan.ogg.bak.ogg" is scanned again and the walk couldn't look at "Body scan.ogg" and doesn't find the other
- **THEN** "Body scan.ogg" stays found with its length, and "Body scan.ogg.bak.ogg" is missing
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_file_the_walk_cannot_look_at_keeps_its_place`

#### Scenario: A tapped refresh counts it
- **WHEN** a tapped refresh ends after the walk couldn't look at "Body scan.ogg" and "cover.jpg" and couldn't read one folder
- **THEN** it reports one file and one folder, and no "Folder refreshed"
- **TEST** `meditate-core/src/local_folder.rs::a_file_the_walk_cannot_look_at_is_counted`

#### Scenario: A phone row without a document id
- **WHEN** on the phone the folder's provider lists a file by name but without a document id
- **THEN** the scan names that file instead of dropping it, and the app reads it as one it couldn't look at
- **TEST** `meditate-android/src/app.rs::a_scan_drop_names_a_file_without_a_document`

### Requirement: Deleting a guided file stops its preview
On Linux, deleting a guided file that is previewing SHALL stop the preview first and turn its button back to Play, as the phone does.

#### Scenario: Linux, delete the file that plays
- **WHEN** guided file "a" previews in Manage Imports and the user confirms deleting "a"
- **THEN** the preview stops before the delete and "a"'s button shows Play; with "b" previewing instead, "b" keeps playing
- **TEST** `meditate-gtk/src/guided.rs::deleting_a_previewing_guided_file_stops_it`
- **TEST** `meditate-gtk/src/guided.rs::a_guided_preview_stops_before_its_delete`

### Requirement: A guided session can be set longer than its file
Guided Setup SHALL offer a Duration that starts at the chosen file's length, never goes below it, and ends the session at the set length, in silence after the track.

#### Scenario: Duration starts at the file's length and can't go below it
- **WHEN** a 15:00 file is chosen, then Duration is set to 10 min, then to 25 min
- **THEN** Duration shows 15:00, then stays at 15:00, then shows 25:00
- **TEST** `meditate-core/src/guided.rs::the_guided_duration_starts_at_the_file_and_never_goes_below`

#### Scenario: Every choice starts at the file's length, a rename or import keeps the set one
- **WHEN** Duration is set to 25 min for a 15:00 file, which is renamed, chosen again (as the widget does), deleted and brought back with Undo, then another file is chosen, and an opened file set longer is imported
- **THEN** after the rename Duration is still 25:00; chosen again, after Undo and for the other file it is the file's length; the imported file keeps its Duration
- **TEST** `meditate-core/src/guided.rs::another_file_starts_at_its_own_length_and_a_rename_keeps_it`

#### Scenario: A longer session runs on in silence after its track
- **WHEN** a 15:00 file plays in a 25 min session and the track ends at 15:00
- **THEN** the session keeps running with no end bell and no Completed, and at 25:00 the end bell rings and the session saves 25 min
- **TEST** `meditate-core/src/session/mod.rs::a_longer_guided_session_runs_on_past_its_track`

#### Scenario: At the file's length the track's end still ends the session
- **WHEN** Duration equals the file's length and the track ends a little before it
- **THEN** the session ends with the track, as before
- **TEST** `meditate-core/src/session/mod.rs::guided_track_ending_first_also_stops_it_before_the_end_bell`

#### Scenario: Stopwatch in Guided sums up like in Timer
- **WHEN** Auto-Finish is on in Guided, then Stopwatch goes on
- **THEN** the Session row reads "Auto-Finish", then "Stopwatch"
- **TEST** `meditate-core/src/preset_config.rs::the_guided_summary_follows_its_stopwatch`

#### Scenario: The Linux Duration row starts a longer guided session
- **WHEN** on Linux Guided has no file, then a file is chosen and Duration is set shorter, then longer, then Stopwatch goes on and off again
- **THEN** the row is greyed out without a file; it and the hero show the file's length, then the set length; with Stopwatch the Duration, End Bell and Auto-Finish rows grey out; Start counts down from the set length
- **TEST** `meditate-gtk/src/timer/mod.rs::a_longer_guided_duration_shows_and_starts`

#### Scenario: Pause and Resume in the silence don't replay the track
- **WHEN** a longer guided session is paused after its track ended and resumed
- **THEN** it goes on in silence; the track doesn't start again
- **MANUAL** on the phone (Linux: `a_track_ending_before_a_longer_duration_lets_go_of_its_player`): the phone's player can't run on the host

#### Scenario: Stopwatch in Guided runs on until stopped
- **WHEN** a 15:00 file plays with Stopwatch Mode on, the track ends, and the user stops at 32:00
- **THEN** the time counts up past 15:00 with no end bell and no Auto-Finish, and the session saves 32 min
- **TEST** `meditate-core/src/session/mod.rs::a_guided_stopwatch_runs_on_until_stopped`

### Requirement: Copies of picked files don't pile up on the phone
The phone SHALL keep, per folder, only the latest accepted pick's copy and copies changed within 10 minutes of now, and after a restart only the latter or a folder's copies whose pick still waits.

#### Scenario: Copies of earlier picks are gone after a restart
- **WHEN** copies of picked files of several types, older than 10 minutes, lie in app storage and the app starts
- **THEN** they are deleted
- **AND** imported guided files and bell sounds stay
- **TEST** `meditate-android/src/app.rs::picked_copies_go_at_startup`

#### Scenario: A pick that finished while the app was closed keeps its copy
- **WHEN** Android closed the app during a pick, the pick's copy was written, and the app starts again
- **THEN** that folder's copy stays and the pick is taken as usual
- **TEST** `meditate-android/src/app.rs::a_waiting_pick_keeps_its_copy_at_startup`

#### Scenario: A new pick drops older copies
- **WHEN** an MP3 was opened more than 10 minutes ago and an OGG is opened now
- **THEN** the MP3's copy goes and the OGG is the selection
- **AND** a copy an earlier pick is still writing (its screen was left with Back) stays
- **TEST** `meditate-android/src/app.rs::a_new_pick_drops_the_older_copies`

#### Scenario: A copy still being written at the start stays
- **WHEN** Android closed the app during a pick and the app's screen starts while the picked file is still being copied
- **THEN** that copy stays, and the pick is taken once it is done
- **TEST** `meditate-android/src/app.rs::a_fresh_copy_stays_at_startup`

#### Scenario: A refused pick of the same type keeps the selection
- **WHEN** an MP3 is selected and the next picked MP3 has no audio or can't be copied
- **THEN** the first MP3 stays selected, its copy is unchanged and still plays
- **AND** the refused file leaves no copy
- **TEST** `meditate-android/src/app.rs::drop_files_take_one_path_and_report_failures`

#### Scenario: Another type's copy goes only with an accepted pick
- **WHEN** an MP3 is selected and the next picked file is refused
- **THEN** the MP3's copy stays
- **TEST** `meditate-android/src/app.rs::only_an_accepted_pick_drops_older_copies`

#### Scenario: A screen rebuild keeps the copy in use
- **WHEN** the app's screen is rebuilt while an opened file is selected
- **THEN** its copy stays and it still plays
- **TEST** `meditate-android/src/app.rs::startup_clears_what_interrupted_imports_left`
