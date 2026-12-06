## ADDED Requirements
### Requirement: Only saving the password may switch to the app's own key file when the keyring won't open
When the keyring can't be opened at all, the Linux app SHALL move to its own key file only to save a password, never to read one.

#### Scenario: The keyring can't be opened while a password is read
- **WHEN** the keyring can't be opened (a cancelled unlock prompt) while the app reads the sync password
- **THEN** the read fails, no key file of the app's own is created, and the next launch still reads the keyring
- **TEST** `meditate-gtk/src/keychain.rs::only_a_store_may_fall_back_to_the_own_key_file`

### Requirement: A restarted keyring is reached again without a second prompt
When a call on the keyring connection the Linux app kept fails, the app SHALL try it once more on a fresh connection, unless the user dismissed the unlock prompt or the keyring stayed locked.

#### Scenario: The user dismisses the unlock prompt
- **WHEN** the keyring asks to be unlocked during a sync or Save and the user dismisses the prompt
- **THEN** the call fails without a second prompt
- **TEST** `meditate-gtk/src/keychain.rs::a_kept_connection_is_retried_unless_the_user_answered`

#### Scenario: The keyring daemon restarted while the app ran
- **WHEN** the app has synced once, the keyring daemon restarts, and the user taps Sync Now
- **THEN** the sync reads the password and succeeds
- **MANUAL** on a desktop: `systemctl --user restart gnome-keyring-daemon`, then Sync Now; a host test has no keyring daemon to restart

### Requirement: Sync settings wait for the keyring as a data job
Saving or testing the Sync settings on Linux SHALL wait for the keyring off the main thread, the window drawn but taking no clicks, and refusing to close while a Save writes.

#### Scenario: The keyring asks to be unlocked on Save
- **WHEN** the keyring is locked and the user taps Save in Sync settings
- **THEN** the window keeps drawing and takes no clicks while the unlock prompt is open, closing it or Ctrl+Q does nothing, and after unlocking the settings are saved, "Sync settings saved" shows and a sync starts
- **MANUAL** on a desktop with a locked GNOME keyring: the unlock prompt is the system's, no host test can answer it

### Requirement: A damaged line doesn't stop the diagnostics log trim
At start the diagnostics log SHALL keep its last 2000 lines byte for byte, also when a line in it is not valid text, and end in a newline.

#### Scenario: A line cut in the middle of a character
- **WHEN** the log holds a line with a cut multi-byte character, and more than 2000 lines in all
- **THEN** after the next start it holds exactly the last 2000 lines, the newest included, the damaged one too when it is among them
- **TEST** `meditate-core/src/diag.rs::a_damaged_line_neither_stops_the_trim_nor_drops_newer_lines`

#### Scenario: A short log whose last line was cut
- **WHEN** a log of fewer than 2000 lines ends in a line a kill cut short
- **THEN** after the next start that line ends in a newline, so the next line starts on its own
- **TEST** `meditate-core/src/diag.rs::a_short_log_cut_mid_line_gets_its_newline`

### Requirement: A damaged line doesn't blank the Troubleshooting log
Both apps SHALL show the diagnostics log with a damaged line replaced, not an empty page.

#### Scenario: A line cut in the middle of a character
- **WHEN** the log holds a line with a cut multi-byte character and the user opens the Troubleshooting log
- **THEN** every other line shows, and the damaged one with a replacement mark
- **TEST** `meditate-core/src/diag.rs::a_damaged_line_still_shows_the_rest_of_the_log`
