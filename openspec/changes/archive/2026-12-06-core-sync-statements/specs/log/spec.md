## ADDED Requirements

### Requirement: A cleared guided file name stays cleared
An edit that clears a session's guided file name SHALL clear it on every device running this release or later unless a device on 26.11.0 or 26.11.1 edits the session afterwards (it sends the old name again); only an edit that carries no name at all keeps the stored one.

#### Scenario: An edit clears the file name and syncs
- **WHEN** a session played from a local folder file "Body Scan" is edited to have no file name and the edit syncs to a second device on this release
- **THEN** neither device names a file on the session's card
- **TEST** `meditate-core/src/db/sessions.rs::a_cleared_file_name_stays_cleared_on_every_device`

#### Scenario: An app from before file names edits a session whose name was cleared
- **WHEN** the name was cleared and a device on a release from before file names (26.10.1) then edits the note
- **THEN** the session still names no file
- **TEST** `meditate-core/src/db/sessions.rs::an_older_apps_edit_after_a_clear_keeps_it_cleared`
