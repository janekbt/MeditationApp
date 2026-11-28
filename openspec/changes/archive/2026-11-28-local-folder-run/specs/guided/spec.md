## ADDED Requirements

### Requirement: A local file gone since the scan says so when it should play
When a Local Folder file can't be found where the last scan saw it at the start of a session, the app SHALL say the file was not found in the local folder and SHALL offer a Refresh button that refreshes the folder; it SHALL NOT look for the file anywhere else.

#### Scenario: The phone starts a file deleted since the scan
- **WHEN** a Local Folder file is deleted outside the app after the scan and its session is started on the phone
- **THEN** no session starts, and the snackbar says the file was not found in the local folder, not that playback failed
- **TEST** `meditate-android/src/app.rs::a_file_gone_at_the_start_says_it_is_missing`

#### Scenario: Linux starts a file deleted since the scan
- **WHEN** the same happens on Linux
- **THEN** no session starts, and the toast says the file was not found in the local folder instead of "Couldn't start playback"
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

## MODIFIED Requirements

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
- **WHEN** a file's read failed, and a walk the user didn't tap runs later, then the user taps refresh
- **THEN** the untapped walk doesn't read it again, and the tapped refresh does
- **TEST** `meditate-core/src/local_folder.rs::a_failed_file_is_read_again_only_on_a_tapped_refresh`
