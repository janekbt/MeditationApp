## ADDED Requirements

### Requirement: The Guided choice follows one rule in both apps
The Guided file on Setup SHALL be built, remembered, restored and followed through rename, delete, Undo and sync by core, in both apps.

#### Scenario: A pick waits for its length
- **WHEN** the pick is a Local Folder file or an Open File pick whose length is not read yet, or a 0 s file whose length is read
- **THEN** `reading_length` is true for the first two and Start and Import File wait; a library file, or a pick with its length (also 0 s), is ready
- **TEST** `meditate-core/src/guided.rs::a_pick_waits_only_for_an_unread_length`

#### Scenario: A Local Folder file that isn't found is not picked
- **WHEN** a Local Folder row is missing or belongs to another folder
- **THEN** a tap doesn't pick it, while an unread file in the current folder is picked and waits for its length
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
On Linux, a file picked with Open File or imported that takes more than 5 s to open SHALL say "This file took too long to open", not "This file has no audio track". (A Local Folder file's length read goes with the Local Folder job in core, P7 part 4.)

#### Scenario: The probe times out
- **WHEN** the probe's wait for the file runs out
- **THEN** the error is a timeout, not `NoAudioTrack`
- **TEST** `meditate-gtk/src/guided.rs::a_probe_that_times_out_says_so`

### Requirement: Guided audio that fails mid-session pauses it
On Linux, a playback error of the guided track during a session SHALL pause the session and say "Guided audio stopped playing".

#### Scenario: The track fails
- **WHEN** the guided track's player reports an error while the session runs
- **THEN** the playback's error callback runs, and the session's callback drops the player, then pauses and shows the notice, so Resume runs on without sound
- **TEST** `meditate-gtk/src/guided.rs::a_guided_playback_error_reaches_the_session`
- **TEST** `meditate-gtk/src/timer/imp.rs::a_failed_guided_track_pauses_and_says_so`

#### Scenario: The output device goes away
- **WHEN** a guided session plays over USB or Bluetooth headphones and they are unplugged or switched off
- **THEN** either the audio moves to the speakers, or the session pauses with the notice
- **MANUAL** on Linux with removable headphones: device loss can't be made on the host

## MODIFIED Requirements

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
