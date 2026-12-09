## MODIFIED Requirements

### Requirement: A failed sync names its reason in the user's language
After a failed sync the status SHALL name a short reason in the app's language (no connection, login refused, a server error with its status, a redirect, an unreadable reply, a local database error, a file that couldn't be saved on this device, an unreadable password, no keyring on Linux) and SHALL show no reason line for an error stored before reasons existed.

#### Scenario: The connection fails
- **WHEN** a sync fails because the server can't be reached
- **THEN** the status shows the failure with the network-error reason, and the last success time stays
- **TEST** `meditate-core/src/sync/runner.rs::a_network_failure_records_its_reason`

#### Scenario: The server answers with an error status
- **WHEN** a sync fails with status 503, 404, 409 or 429, a redirect, an unreadable reply, a 401, a local database error, a local file error, an unreadable keyring or no keyring at all
- **THEN** the status shows the matching reason, with the status number for every server error, and a redirect as a redirect
- **TEST** `meditate-core/src/sync/runner.rs::each_failure_records_its_reason`

#### Scenario: An error stored by the previous release
- **WHEN** the database holds a failed sync recorded by 26.11.0, which stored no reason
- **THEN** the status shows the failure with no reason line, and the next failure stores its reason
- **TEST** `meditate-core/src/sync/indicator.rs::an_error_from_before_reasons_shows_no_reason`

#### Scenario: The disk is full while an audio file downloads
- **WHEN** a pulled guided file can't be written on this device
- **THEN** the sync fails with "A synced file couldn't be saved on this device. Free up storage, then sync again.", and this device's new sessions are still uploaded
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_file_that_cant_be_saved_names_this_device_and_still_pushes`

#### Scenario: The folder is there but the file can't be written
- **WHEN** a pulled guided file's folder exists but the file can't be written in it
- **THEN** the sync fails with "A synced file couldn't be saved on this device. Free up storage, then sync again."
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_pulled_file_that_cant_be_written_names_this_device`

#### Scenario: The disk is full and the upload fails too
- **WHEN** a pulled guided file can't be written, and the upload that still runs answers 503
- **THEN** the sync fails with "A synced file couldn't be saved on this device. Free up storage, then sync again.", not the server error
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_file_that_cant_be_saved_is_named_over_a_failed_upload`

#### Scenario: No keyring on Linux
- **WHEN** a sync on Linux fails because there is no usable keyring
- **THEN** the status reads "No keyring found to keep the password safe. Install a keyring service, then try again.", or the secret portal text in Flatpak
- **TEST** `meditate-gtk/src/window/imp.rs::the_status_says_what_happened`

#### Scenario: The new reason in every Linux language
- **WHEN** the Linux app runs in any of the nine languages
- **THEN** the local-file and no-keyring reasons are translated
- **TEST** `meditate-gtk/src/i18n.rs::every_language_translates_every_text`

#### Scenario: The new reason in every Android language
- **WHEN** the phone runs in any of the nine languages
- **THEN** the local-file reason is translated
- **TEST** `meditate-android/src/app.rs::the_local_file_reason_is_translated`

## REMOVED Requirements

### Requirement: Only saving the password may switch to the app's own key file when the keyring won't open
Reason: the Linux app has no key file of its own any more (#387); see "The Linux app keeps the sync password only in the keyring".

## ADDED Requirements

### Requirement: The Linux app keeps the sync password only in the keyring
The Linux app SHALL store and read the sync password only in the system keyring: the Secret Service outside Flatpak, only the secret portal inside it. It SHALL refuse with a message that says how to fix it when that keyring is not usable.

#### Scenario: The portal hands out an empty key (Phosh), or there is none
- **WHEN** the app runs in Flatpak and the desktop has no secret portal, or it returns a key shorter than 4 bytes
- **THEN** opening the keyring fails as "no keyring", and no file holding the password or a key is written; any other portal failure says to try again
- **TEST** `meditate-gtk/src/keychain.rs::an_empty_portal_key_is_no_keyring`

#### Scenario: Save with no keyring
- **WHEN** there is no usable keyring and the user taps Save, or Test with the password field empty
- **THEN** a toast reads "No keyring found to keep the password safe. Install a keyring service, then try again.", in Flatpak "No secret portal found to keep the password safe. Your desktop needs one for Meditate to sync.", and nothing is saved
- **TEST** `meditate-gtk/src/preferences.rs::no_keyring_says_how_to_fix_it`

#### Scenario: The old key files of an older release
- **WHEN** the app's data folder still holds the key file and keyring file of an older release, and the app first uses the keyring
- **THEN** both files are deleted unread, so the password is only looked for in the keyring; with a usable keyring the next sync asks the user to enter it there
- **TEST** `meditate-gtk/src/keychain.rs::the_old_key_files_are_deleted_unread`
