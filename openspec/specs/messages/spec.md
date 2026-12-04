# Messages

## Purpose
How each app tells the user what happened: where a message appears, that it shows in full, and how it names the item it is about.

## Requirements

### Requirement: Linux messages show in full on the page in view
Every message of the Linux app SHALL wrap instead of being cut, and SHALL appear on the page or dialog the user is looking at.

#### Scenario: A long failure message on a narrow window
- **WHEN** saving a session fails while the window is narrow
- **THEN** "Couldn't save session: storage error" shows in full, on as many lines as it needs
- **TEST** `meditate-gtk/src/db/mod.rs::every_toast_goes_through_the_shared_path`

#### Scenario: A long name with no spaces, next to Undo
- **WHEN** the user deletes a pattern named "Testmusteraaaaaaaaaaaaaaaaaaaaaaaaaa" on a phone-wide window
- **THEN** the name breaks onto the next lines inside the message, the page keeps its width, and the Undo button shows in full
- **TEST** `meditate-gtk/src/db/mod.rs::every_toast_goes_through_the_shared_path`

#### Scenario: An import error while the sound chooser covers the main page
- **WHEN** the user picks a file larger than 10 MB in the bell sound chooser
- **THEN** "File is larger than 10 MB" shows on the chooser page
- **MANUAL** On the laptop, open Bells, then a sound, then Import, and pick a large file: the message appears on the chooser. The overlay a toast lands on is only visible in a running window.

#### Scenario: A message with no page of its own while a pushed page is open
- **WHEN** the user taps Refresh on the Local Folder page
- **THEN** "Folder refreshed" shows on the Local Folder page
- **MANUAL** On the laptop, open Guided, then Local Folder, and tap Refresh: the message appears on that page. Only a running window has a page in view.

#### Scenario: A message from Preferences
- **WHEN** saving the sync settings fails while Preferences is open
- **THEN** the message shows inside Preferences
- **MANUAL** On the laptop, open Preferences, then Sync, and save with an empty password: "Enter a password" appears inside the dialog.

### Requirement: Linux confirm dialogs always open
A Linux confirm or name dialog SHALL open whenever its button is pressed.

#### Scenario: Deleting a bell from its edit page
- **WHEN** the user taps Delete Bell on a bell's edit page
- **THEN** the same "Delete Bell?" dialog opens as from the list row
- **TEST** `meditate-gtk/src/db/mod.rs::dialogs_open_on_their_anchor`

### Requirement: Messages name an item in full, in one translatable sentence
A Linux message about a named item SHALL quote the whole name inside one sentence that translators can reorder.

#### Scenario: Deleting a guided file with a long name
- **WHEN** the user deletes "Body scan with long pauses, morning"
- **THEN** the message reads "'Body scan with long pauses, morning' deleted", with no "…"
- **TEST** `meditate-gtk/src/db/mod.rs::no_message_cuts_or_glues_a_name`

#### Scenario: Updating a vibration pattern
- **WHEN** the user renames the pattern "Pulse" to "Wave" and saves
- **THEN** the message reads "'Wave' updated", in the user's language
- **MANUAL** On the laptop in German, open Vibration, rename a pattern and save: the message quotes the new name inside the German sentence. Which name the toast gets is only visible in a running window.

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
