## ADDED Requirements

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
