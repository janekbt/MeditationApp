# Backup and import

## Purpose
Backups export every session to a CSV file the user picks and import
such files again, so practice history survives a new device, a wipe
or another app.

## Requirements

### Requirement: An export never destroys the old backup
Exporting over an existing backup SHALL leave the old file whole until the new one is completely written.

#### Scenario: The export fails halfway
- **WHEN** a backup file exists and an export over it fails after it started writing
- **THEN** the old backup is unchanged and no temporary file is left
- **TEST** `meditate-core/src/data_io.rs::a_failed_export_keeps_the_old_backup`

#### Scenario: The export succeeds
- **WHEN** an export replaces an existing backup
- **THEN** the file holds the new rows and no temporary file is left
- **TEST** `meditate-core/src/data_io.rs::an_export_replaces_the_backup_and_leaves_no_temp_file`

### Requirement: A Meditation Assistant export imports
Both apps SHALL import the sessions of a Meditation Assistant CSV export, with its UTC start shown in local time, its length and its message as the note.

#### Scenario: The export from the issue
- **WHEN** the three-line export attached to issue #16 is read
- **THEN** it gives three sessions of 4, 7 and 5 minutes, starting at 21:11, 20:09 and 18:36 UTC on 2026-10-30, the last with the note "That's a column for notes", none with a label
- **TEST** `meditate-core/src/data_io.rs::a_meditation_assistant_export_reads_its_sessions`

#### Scenario: A line whose length or start can't be read
- **WHEN** an export has a line with the length "abc" and one with the start "yesterday"
- **THEN** both are reported by their line number as unreadable duration and start, and the other lines still import
- **TEST** `meditate-core/src/data_io.rs::a_meditation_assistant_line_that_cant_be_read_is_reported`

#### Scenario: A session under a minute
- **WHEN** an export has a line with the length "00:00"
- **THEN** it imports as a 1-minute session
- **TEST** `meditate-core/src/data_io.rs::a_meditation_assistant_session_under_a_minute_imports_as_one`

#### Scenario: The same export imported twice
- **WHEN** an export is imported and then imported again
- **THEN** the second import adds no session
- **TEST** `meditate-core/src/data_io.rs::a_meditation_assistant_export_imported_twice_adds_nothing`

#### Scenario: The Android pick reaches the right reader
- **WHEN** a file picked from the Meditation Assistant row lands
- **THEN** it is read as a Meditation Assistant export, a Meditate pick as a backup, an Insight Timer pick as an Insight Timer export
- **TEST** `meditate-android/src/app.rs::each_picked_csv_kind_reads_with_its_own_format`

#### Scenario: The row in both apps
- **WHEN** the user taps "Import from Meditation Assistant" in the Migrate group and picks the export
- **THEN** a toast says how many sessions were imported and they show in the Log at their local times
- **AND** on the phone in German the row's label shows in full, wrapped if needed
- **MANUAL** On the FP5 and on Linux with the issue's file: the file dialog, the Log and text at phone width can only be checked by a person.

### Requirement: A character that can't be read never loses a session
Every import SHALL keep a line whose characters are not valid text, with each bad character replaced by "�", and fail only for a file that cannot be read at all.

#### Scenario: A bad character in a note or a label, in each format
- **WHEN** a Meditate backup, an Insight Timer export and a Meditation Assistant export each hold three lines, the second with a byte that is not valid UTF-8 in its note or its activity
- **THEN** each reads all three sessions without asking, and the note or label shows "�" where the bad byte was
- **TEST** `meditate-core/src/data_io.rs::a_character_that_cant_be_decoded_keeps_its_session`

#### Scenario: A file that can't be read
- **WHEN** the picked path can be opened but not read (a folder)
- **THEN** each of the three readers fails with a file error and returns
- **TEST** `meditate-core/src/data_io.rs::a_file_that_cant_be_read_fails_the_import`

### Requirement: An unreadable line is named by its own line
The import question SHALL name each unreadable line by the line it starts on in the file.

#### Scenario: After blank lines and a note over two lines
- **WHEN** a backup has a bad duration on line 2, a note over lines 3 and 4, a blank line 5, a bad duration on line 6, two blank lines and a bad start time on line 9
- **THEN** the unreadable lines are 2, 6 and 9
- **TEST** `meditate-core/src/data_io.rs::an_unreadable_line_keeps_its_number_after_blank_lines_and_long_notes`

### Requirement: A database failure is reported as one
An import or export that fails in the database SHALL be reported as a database error, never as a CSV error.

#### Scenario: A decode error from the database
- **WHEN** the database reports that stored data could not be decoded
- **THEN** the import and export error is a database error
- **TEST** `meditate-core/src/data_io.rs::a_database_decode_error_is_a_database_error`

### Requirement: The import question says the same in both apps
Before importing a file with unreadable lines, both apps SHALL name the first unreadable line and what in it can't be read, then how many more lines can't be read if any, then that nothing can be imported if no line can.

#### Scenario: Three unreadable lines and nothing to import
- **WHEN** line 3's start time and two more lines can't be read, and no line can
- **THEN** the question says line 3's start time can't be read, 2 more lines can't be read either, and nothing in the file can be imported, in that order
- **TEST** `meditate-core/src/data_io.rs::the_import_question_lists_its_sentences_in_order`

### Requirement: Linux export, import and Delete All keep the window drawing
On Linux, CSV export, both imports and Delete All SHALL run without blocking the window, with the window drawn but taking no clicks while a file is read or the database written, refusing to close while it writes, and SHALL report as before.

#### Scenario: A second click while a job runs
- **WHEN** Delete All (or an import, or Export) writes, and the user clicks anything in the window or tries to close it
- **THEN** nothing reacts until the job has ended; then the window works again
- **TEST** `meditate-gtk/src/preferences.rs::the_data_buttons_wait_for_a_running_job`

#### Scenario: A long import on the Librem 5
- **WHEN** a CSV of several thousand sessions is imported on the Librem 5
- **THEN** the window keeps drawing (grey, never "not responding") until "Imported N sessions" shows
- **MANUAL** on the Librem 5: the hitch only shows on its eMMC

#### Scenario: Closing the window while an import writes
- **WHEN** Delete All (or an import) writes and the window's close is pressed
- **THEN** the window stays (grey) until the job has ended and shows its message; a close after that closes it
- **TEST** `meditate-gtk/src/preferences.rs::the_data_buttons_wait_for_a_running_job`

### Requirement: Both apps suggest the same export file name
Both apps SHALL suggest `meditate-backup-` followed by the local date and time of the export, as `YYYY-MM-DD_HHMMSS`, and `.csv` as the export file's name.

#### Scenario: An export at 14:20:30 on 7 December 2026
- **WHEN** an export starts at 2026-12-07 14:20:30 local time
- **THEN** the suggested name is `meditate-backup-2026-12-07_142030.csv`
- **TEST** `meditate-core/src/data_io.rs::the_export_file_is_named_after_its_moment`

#### Scenario: Android takes the name from core
- **WHEN** an export is started on Android
- **THEN** the file picker offers the core name
- **TEST** `meditate-android/src/app.rs::the_export_takes_its_name_from_core`

#### Scenario: Linux takes the name from core
- **WHEN** an export is started on Linux
- **THEN** the save dialog offers the core name
- **TEST** `meditate-gtk/src/preferences.rs::the_export_takes_its_name_from_core`
