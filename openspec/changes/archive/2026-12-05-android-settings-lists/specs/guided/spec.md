## ADDED Requirements

### Requirement: A Local Folder file that can't be read says why
On the phone, when a tapped Local Folder file can't be read from the database, the app SHALL show "Database unavailable", select nothing, and leave a running folder refresh as it is.

#### Scenario: The database is locked during a refresh
- **WHEN** the user taps a Local Folder file while a refresh runs and the read fails
- **THEN** "Database unavailable" shows, not "Save failed", and the refresh still ends with its own message
- **TEST** `meditate-android/src/app.rs::a_local_file_read_that_fails_says_so`

#### Scenario: A row gone since the list was drawn
- **WHEN** the user taps a Local Folder file whose row a refresh has just removed
- **THEN** "File not found in the local folder" shows and nothing is selected
- **TEST** `meditate-android/src/app.rs::a_failed_read_says_so_and_changes_nothing`

### Requirement: The name dialog's import says why it can't start
On the phone, when the name dialog's import can't start because the picked file, the app or its folder is missing, the app SHALL show "Import failed, see Diagnostics" and keep the picked file for another try.

#### Scenario: The app folder is missing
- **WHEN** the user confirms a name for a picked guided file and the app's folder can't be found
- **THEN** "Import failed, see Diagnostics" shows and confirming again tries again
- **TEST** `meditate-android/src/app.rs::the_name_dialog_import_says_why_it_cannot_start`
