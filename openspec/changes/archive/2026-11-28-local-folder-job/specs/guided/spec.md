## ADDED Requirements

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
- **THEN** "Save failed" shows, no length is read and the folder is not called unreachable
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
- **WHEN** a file's read failed, and the page is opened again later, then the user taps refresh
- **THEN** opening the page doesn't read it again, and the tapped refresh does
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
- **THEN** "Couldn't start playback" or "This file took too long to open" shows and no session starts
- **TEST** `meditate-android/src/app.rs::a_track_that_cant_open_starts_no_session`

#### Scenario: The setup changes, the app leaves the screen or a call comes while the file opens
- **WHEN** the user changes the mode, picks another file, plays a preview or leaves the app, or a call takes the audio, while Start shows "Opening file"
- **THEN** the open is cancelled and no session starts; for the call, "Couldn't start playback" shows, as when Android refuses the audio at the tap
- **TEST** `meditate-android/src/app.rs::changing_the_setup_while_opening_cancels_it`

#### Scenario: A file from a cloud folder
- **WHEN** a Local Folder on Nextcloud or Drive holds a file not yet on the phone and the user taps Start
- **THEN** the app doesn't freeze, and the session starts once the file has arrived
- **MANUAL** on the phone with a cloud document provider; the emulator has none signed in

## MODIFIED Requirements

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

### Requirement: The local folder refresh shows that it runs and when it is done
The Local Folder refresh button SHALL spin while the folder or new file lengths are being read. At the end of a scan whose reads failed for some files, it SHALL say how many couldn't be read, and after a tapped refresh that read them all, that the folder was refreshed.

#### Scenario: A tapped refresh says so once when it ends
- **WHEN** the user taps refresh and the folder and all new lengths have been read
- **THEN** one "Folder refreshed" message shows; none while it runs and none for a refresh the page started itself
- **TEST** `meditate-core/src/local_folder.rs::a_tapped_refresh_reports_once_when_done`

#### Scenario: A scan with files that can't be read
- **WHEN** a scan, tapped or started by the page, ends and two of its files couldn't be read
- **THEN** one "2 files couldn't be read" message shows, and no "Folder refreshed"
- **TEST** `meditate-core/src/local_folder.rs::a_scan_with_unreadable_files_counts_them`

#### Scenario: A tapped refresh of an unreachable folder shows no success
- **WHEN** the user taps refresh and the folder can't be read
- **THEN** the "can't be reached" banner shows and no "Folder refreshed" message
- **TEST** `meditate-core/src/local_folder.rs::an_unreachable_folder_reports_no_refresh`

#### Scenario: A tapped refresh whose result could not be saved shows no success
- **WHEN** the user taps refresh and saving the scan or a length fails, or the length reading can't start
- **THEN** "Save failed" or "Couldn't read audio file" shows and no "Folder refreshed" message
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

### Requirement: A starred guided file starts from the widget
The phone's home-screen widget SHALL list the starred guided files after the Timer presets and before the Box Breath presets, in the Starred Files order with the second line Starred Files shows, and a tap on one SHALL open Guided and start that file.

#### Scenario: Files between the Timer and Box Breath presets
- **WHEN** Timer and Box Breath presets and two files are starred
- **THEN** the widget shows the Timer presets, then the two files in their Starred Files order, then the Box Breath presets
- **TEST** `meditate-android/src/widget.rs::the_widget_lists_files_between_timer_and_box_breath`

#### Scenario: Tapping a starred file in the widget
- **WHEN** the user taps a starred file in the widget while no session runs
- **THEN** the app opens in Guided with that file chosen and its session starts
- **MANUAL** tap a widget file row on the phone; the widget host can't run on the laptop

#### Scenario: A tap while a session runs
- **WHEN** a session runs or waits to be saved and the user taps a file in the widget
- **THEN** the app shows that session and starts nothing
- **MANUAL** on the phone, during a Timer session tap a widget file row

#### Scenario: The tapped file is gone
- **WHEN** the tapped file was deleted, or the local file is not found
- **THEN** the app opens in Guided, says "File not found" and starts nothing
- **MANUAL** on the phone: star a local file, rename it on the phone's storage, refresh the folder, tap its widget row

### Requirement: Guided audio that fails mid-session pauses it
In both apps, a playback error of the guided track during a session SHALL pause the session and say "Guided audio stopped playing".

#### Scenario: The track fails
- **WHEN** the guided track's player reports an error while the session runs
- **THEN** the playback's error callback runs, and the session's callback drops the player, then pauses and shows the notice, so Resume runs on without sound
- **TEST** `meditate-gtk/src/guided.rs::a_guided_playback_error_reaches_the_session`
- **TEST** `meditate-gtk/src/timer/imp.rs::a_failed_guided_track_pauses_and_says_so`

#### Scenario: The track fails on the phone
- **WHEN** the guided track's player on the phone reports an error while the session runs
- **THEN** the session pauses and "Guided audio stopped playing" shows; no end bell rings
- **TEST** `meditate-android/src/app.rs::a_track_error_pauses_the_session_and_says_so`

#### Scenario: The output device goes away
- **WHEN** a guided session plays over USB or Bluetooth headphones and they are unplugged or switched off
- **THEN** either the audio moves to the speakers, or the session pauses with the notice
- **MANUAL** on Linux with removable headphones: device loss can't be made on the host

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
