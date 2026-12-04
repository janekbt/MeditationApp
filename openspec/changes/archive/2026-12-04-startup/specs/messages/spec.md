## ADDED Requirements

### Requirement: The database opens the same way in both apps
Both apps SHALL open the database through one startup sequence, so seeding, crash rescue and leftover cleanup happen in the same order with the same outcome.

#### Scenario: A first start on an empty folder
- **WHEN** either app starts with no database yet
- **THEN** it has the default labels, presets, vibration patterns, box-breath phases and bundled bells
- **TEST** `meditate-core/src/startup.rs::a_first_start_seeds_everything`

#### Scenario: A database from a newer version
- **WHEN** either app starts on a database a newer version wrote
- **THEN** the open is refused with the reason "newer than this app", and nothing is written to the file
- **TEST** `meditate-core/src/startup.rs::a_newer_database_is_refused_untouched`

### Requirement: A failed seed opens the app and says so
When a default can't be created at startup, the app SHALL open with the user's data and show "Some defaults couldn't be created. Meditate tries again at the next start."

#### Scenario: The labels can't be created, the rest can
- **WHEN** creating the default labels fails at startup
- **THEN** the database opens, the other defaults exist, and the notice is returned
- **AND** at the next start without the failure, the labels are created
- **TEST** `meditate-core/src/startup.rs::a_failed_seed_opens_and_is_tried_again`

#### Scenario: The notice on screen
- **WHEN** either app starts with a failed seed
- **THEN** a toast (Linux) or snackbar (phone) shows the sentence in full for 8 s
- **MANUAL** Linux and emulator, a scratch database with a trigger that blocks label inserts: the message shows in full, in German too (layout).

### Requirement: A damaged database file is reported at every start
Each start SHALL check the database file beside the running app, and on damage SHALL show a dialog "Database damaged" advising an export, with Export and Close.

#### Scenario: A file with a damaged page
- **WHEN** the check runs on a file with a damaged page, and on a healthy one
- **THEN** it reports damage for the first and none for the second
- **TEST** `meditate-core/src/startup.rs::the_file_check_finds_a_damaged_page`

#### Scenario: The dialog
- **WHEN** either app starts on a damaged file
- **THEN** the window appears first, then the dialog; Export opens the backup export; Close leaves the app usable; the next start shows it again
- **MANUAL** Linux and emulator with a copied database damaged in one page (needs a damaged file and the UI).

#### Scenario: Another dialog is open when the check finds damage
- **WHEN** the phone shows a dialog (a name, a time) when the check ends, or the screen is rebuilt while it runs
- **THEN** that dialog stays; the damage dialog opens once it is closed, on the rebuilt screen too
- **MANUAL** emulator with a damaged copy (needs the device UI and timing).

### Requirement: Android shows why the database won't open
When the database can't be opened, the phone app SHALL show a full page with the reason, like the Linux error window, and a Quit button.

#### Scenario: A database from a newer version on the phone
- **WHEN** the phone app starts on a database a newer version wrote
- **THEN** the page "Database is newer than this app" with both version numbers shows, and Quit closes the app
- **MANUAL** emulator, `user_version` raised with run-as sqlite3 (needs the device UI).

#### Scenario: A file that isn't a database on the phone
- **WHEN** the phone app starts on a file that can't be opened for another reason
- **THEN** the page "Couldn't open database" points at Diagnostics, whose button opens the log with the cause; Back returns to the page
- **MANUAL** emulator, random bytes as the database (needs the device UI).
