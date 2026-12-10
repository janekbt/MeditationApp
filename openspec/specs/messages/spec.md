# Messages

## Purpose
How each app tells the user what happened: where a message appears, that it shows in full, and how it names the item it is about.

## Requirements

### Requirement: Linux messages show in full on the page in view
Every message of the Linux app SHALL wrap instead of being cut, and SHALL appear on the page or dialog the user is looking at.

#### Scenario: A long failure message on a narrow window
- **WHEN** saving a session fails while the window is 360, 600 or 1000 px wide
- **THEN** "Couldn't save the session. Try saving again in a moment; if it keeps failing, free up storage." shows in full inside its bar, on as many lines as it needs, in English and every translation, also with Large Text
- **TEST** `meditate-gtk/src/i18n.rs::a_long_message_stays_inside_its_bar`

#### Scenario: A long name with no spaces, next to Undo
- **WHEN** the user deletes a pattern named "Testmusteraaaaaaaaaaaaaaaaaaaaaaaaaa" on a phone-wide window
- **THEN** the name breaks onto the next lines inside the message, the page keeps its width, and the Undo button shows in full, also with Large Text
- **TEST** `meditate-gtk/src/i18n.rs::a_long_message_stays_inside_its_bar`

#### Scenario: An import error while the sound chooser covers the main page
- **WHEN** the user picks a file larger than 10 MB in the bell sound chooser
- **THEN** "This sound is larger than 10 MB. Pick a shorter sound." shows on the chooser page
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

### Requirement: Every failure says what to do
Every failure message in both apps SHALL say, after what went wrong, the step that most likely fixes it (try again, free up storage, restart, check a setting, update Meditate).

#### Scenario: A save fails on Linux
- **WHEN** a write fails on Linux, without a name clash
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows on the page in view
- **TEST** `meditate-gtk/src/labels.rs::a_failed_keep_both_says_so`

#### Scenario: A delete fails on Linux
- **WHEN** a delete fails on Linux
- **THEN** "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows and nothing is gone
- **TEST** `meditate-gtk/src/guided.rs::a_failed_delete_keeps_the_audio_file`

#### Scenario: A read fails on either app
- **WHEN** reading the database fails while a page fills
- **THEN** "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." shows
- **TEST** `meditate-gtk/src/log/mod.rs::a_failed_log_read_keeps_the_rows_and_says_so`

#### Scenario: Android words its failures the same way
- **WHEN** a save, a delete or a read fails on Android
- **THEN** the same three texts show in the snackbar
- **TEST** `meditate-android/src/app.rs::the_failure_messages_say_what_to_do`

#### Scenario: A preset from a newer version is tapped
- **WHEN** a preset synced from a newer Meditate can't be read
- **THEN** "This preset was made by a newer Meditate. Update Meditate to use it." shows and nothing is applied
- **TEST** `meditate-gtk/src/timer/imp.rs::an_unreadable_preset_says_so`

#### Scenario: A sync fails for a reason the user can fix
- **WHEN** a sync or a connection test fails because the server refused the login
- **THEN** the reason reads "The server refused the login. Check the username and app password in Preferences."; every other reason names its own step the same way
- **TEST** `meditate-gtk/src/window/imp.rs::the_status_says_what_happened`

#### Scenario: The new texts in every language
- **WHEN** either app shows one of the nine languages
- **THEN** every new failure text is in that language
- **TEST** `meditate-gtk/src/i18n.rs::every_language_translates_every_text`

#### Scenario: The new Android texts in every language
- **WHEN** the phone shows one of the nine languages
- **THEN** every new failure text is in that language
- **TEST** `meditate-android/src/app.rs::the_failure_messages_say_what_to_do`

### Requirement: A rare failure changes nothing on screen
When a database read or write fails, each app SHALL leave on screen what was there: rows stay, a switch springs back, a window, page or chooser stays as it was.

#### Scenario: The Log can't be read
- **WHEN** the Log re-reads and the read fails
- **THEN** its rows stay as they were and the read message shows; on a first load the page stays empty and does not say "No sessions yet"
- **TEST** `meditate-gtk/src/log/mod.rs::a_failed_log_read_keeps_the_rows_and_says_so`

#### Scenario: The Android Log or a list can't be read
- **WHEN** the Log, the labels, the guided or local files re-read on Android and the read fails
- **THEN** what was shown stays and the read message shows
- **TEST** `meditate-android/src/app.rs::a_failed_read_keeps_what_is_shown`

#### Scenario: A list or chooser can't be read
- **WHEN** the sounds, patterns, presets, labels or guided files list fills and the read fails
- **THEN** the rows shown before stay (none on a first fill, and no "nothing here" row) and the read message shows
- **TEST** `meditate-gtk/src/db/mod.rs::a_failed_list_read_keeps_the_rows`

#### Scenario: An Android chooser can't be read
- **WHEN** a sound or pattern chooser opens and its read fails
- **THEN** it does not open, the read message shows, and no rows of an earlier chooser appear
- **TEST** `meditate-android/src/app.rs::a_failed_read_keeps_what_is_shown`

#### Scenario: A pattern changes on another device while its chooser is open
- **WHEN** a sync changes the pattern of the bell whose pattern chooser is open
- **THEN** the tick moves to the stored pattern
- **TEST** `meditate-android/src/app.rs::the_pattern_chooser_ticks_the_stored_pattern`

#### Scenario: A bell's switch can't be saved
- **WHEN** a bell is switched on or off on Linux and the save fails
- **THEN** the switch springs back and the save message shows
- **TEST** `meditate-gtk/src/bells.rs::a_bells_switch_springs_back_when_its_save_fails`

#### Scenario: The label switch can't be saved
- **WHEN** the label switch on the Linux Session page is flipped and the save fails
- **THEN** the message shows on the Session page itself
- **TEST** `meditate-gtk/src/timer/imp.rs::a_failed_label_switch_save_shows_on_the_session_page`

#### Scenario: The window is closed right after a delete that fails
- **WHEN** a session is deleted on Linux and the window is closed within the Undo time while the delete fails
- **THEN** the window stays open with the delete message and the session is back in the Log; closing again closes and keeps it
- **TEST** `meditate-gtk/src/window/imp.rs::a_failed_delete_keeps_the_window_open`

#### Scenario: Save can't read the session's label
- **WHEN** the label switch is on and reading the label fails at Save, in either app
- **THEN** Save fails like any failed Save: the session stays on screen to save again, the save message shows, nothing lands in the Log
- **TEST** `meditate-core/src/session/started.rs::a_save_whose_label_cant_be_read_fails`

#### Scenario: Android Save can't read the session's label
- **WHEN** the label switch is on and reading the label fails at Save on Android
- **THEN** the session stays on the Done screen to save again and the save message shows
- **TEST** `meditate-android/src/app.rs::a_save_whose_label_cant_be_read_fails`

### Requirement: A Linux pattern preview that plays nothing says so
On Linux, previewing a vibration pattern that plays nothing SHALL keep the button on Play and say why, as the phone does.

#### Scenario: A pattern previewed on a computer without vibration
- **WHEN** a pattern row's or the editor's Preview is pressed and nothing can play
- **THEN** the button stays on Play and "This device can't vibrate, so nothing plays" shows
- **TEST** `meditate-gtk/src/vibrations.rs::a_preview_that_plays_nothing_says_so`

### Requirement: The database-open window says what to do
When the Linux app can't open its database, its window SHALL say what to do and offer Diagnostics and Quit; Android's failure screen SHALL say the same.

#### Scenario: The database can't be opened
- **WHEN** the database fails to open for a reason other than its version
- **THEN** the window says to check free storage and restart, and to report it with the diagnostics if it still fails; it has Diagnostics and Quit, no Open Data Folder; Diagnostics shows the diagnostics log
- **TEST** `meditate-gtk/src/application.rs::the_database_open_window_says_what_to_do`

#### Scenario: The database is from a newer version
- **WHEN** the database was written by a newer Meditate
- **THEN** the text says to install the newest Meditate and that the data stays as it is; it no longer suggests moving the file aside
- **TEST** `meditate-gtk/src/application.rs::the_database_open_window_says_what_to_do`

### Requirement: The bundled patterns seed beside a pattern of the same name
The bundled vibration patterns SHALL be created at first start even when the user already has a pattern with one of their names, and that pattern SHALL stay.

#### Scenario: An upgrade with a user's own "Pulse"
- **WHEN** a database that has a user pattern called "pulse" seeds the bundled patterns
- **THEN** the seed succeeds once, the other four bundled patterns exist, the user's "pulse" is unchanged, and the next start doesn't seed again
- **TEST** `meditate-core/src/db/seeds.rs::bundled_patterns_seed_beside_a_users_pattern_of_the_same_name`
