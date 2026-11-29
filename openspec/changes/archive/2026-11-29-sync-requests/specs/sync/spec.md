## ADDED Requirements

### Requirement: Resetting for a new server or "Push My Data" is all or nothing
When the account changes or the user picks "Push My Data", the device SHALL forget what it knows of the server and queue its whole history in one step, so a reset cut short leaves the device as it was.

#### Scenario: "Push My Data" is cut short
- **WHEN** "Push My Data" fails after it started forgetting the server's batches
- **THEN** nothing is forgotten and no event is queued, the status still offers the recovery, and trying again uploads every session
- **TEST** `meditate-core/src/sync/settings.rs::a_push_local_cut_short_changes_nothing`

#### Scenario: The app says that "Push My Data" or "Wipe Local" couldn't start
- **WHEN** preparing "Push My Data" or "Wipe Local" fails, or the database can't be reached
- **THEN** both apps show "Save failed" and start no sync
- **MANUAL** hard to force on a device (a full disk); checked in review that both apps' failure arms show the notice (GTK views and the Android glue can't run in host tests)

#### Scenario: The reset for a new account is cut short
- **WHEN** the first sync for a new account fails in the middle of its reset
- **THEN** nothing is forgotten, and the next sync for that account does the whole reset
- **TEST** `meditate-core/src/sync/settings.rs::a_reset_for_a_new_account_cut_short_changes_nothing`

### Requirement: The same server written another way is the same account
A sync SHALL treat an address that differs only in trailing slashes or in the case of its scheme and host as the account it already tracks.

#### Scenario: The address is saved again with a trailing slash
- **WHEN** the user saves `https://Cloud.example.org/remote.php/dav/files/u` again as `https://cloud.example.org/remote.php/dav/files/u/`
- **THEN** the next sync uploads nothing again
- **TEST** `meditate-core/src/sync/settings.rs::the_same_server_written_another_way_is_the_same_account`

#### Scenario: Another folder on the same server
- **WHEN** the path changes in its case or names another folder
- **THEN** it is another account and everything goes up again
- **TEST** `meditate-core/src/sync/settings.rs::a_path_written_another_way_is_another_account`

### Requirement: A pulled event is not uploaded again
A device SHALL upload only the events it made itself or flagged again with "Push My Data", never the ones it pulled.

#### Scenario: A new device joins a server with history
- **WHEN** a new device pulls the other device's sessions and then syncs again
- **THEN** it uploads no batch of its own
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_pulled_event_is_not_uploaded_again`

#### Scenario: An upload whose local record failed
- **WHEN** this device's batch reached the server but marking its events as uploaded failed, and the next sync pulls that batch
- **THEN** the events count as on the server and no second batch goes up
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_batch_this_device_sent_but_did_not_record_is_not_sent_again`

#### Scenario: "Push My Data" after pulling
- **WHEN** the server is wiped and the user picks "Push My Data" on a device that pulled its sessions from another device
- **THEN** every session, pulled ones included, goes up again
- **TEST** `meditate-core/src/sync/orchestrator.rs::push_local_after_pulling_uploads_the_pulled_sessions_too`

### Requirement: A sync starts while the app writes
A sync SHALL wait out a write the app holds while it opens its own connection, instead of failing to start.

#### Scenario: The app holds a write when the sync starts
- **WHEN** a sync starts while the app's own connection holds a write
- **THEN** the sync waits for it and succeeds instead of failing to open the database
- **TEST** `meditate-core/src/sync/runner.rs::a_sync_starts_while_the_app_holds_a_write`

### Requirement: A sync with nothing new asks the server only what it must
A sync SHALL list the events folder once and send no folder, file or delete request when neither side has anything new.

#### Scenario: Nothing changed on either side
- **WHEN** a device syncs twice with nothing new in between
- **THEN** the second sync sends one listing of the events folder and nothing else
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_sync_with_nothing_new_lists_once_and_sends_nothing`

#### Scenario: A batch this build can't read
- **WHEN** every pull fails on a batch this build can't read
- **THEN** the sync still uploads this device's sessions without creating the folders again
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_failed_pull_still_knows_the_folder_is_there`

#### Scenario: The server's folder is missing
- **WHEN** the events folder is missing on the server
- **THEN** the sync creates the folders and uploads, as on a first sync
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_missing_events_folder_is_created_before_the_upload`

#### Scenario: Compaction after a sync
- **WHEN** a sync passes the compaction threshold
- **THEN** compaction swallows the batches of that sync's listing and its own upload without listing the folder again
- **TEST** `meditate-core/src/sync/orchestrator.rs::compaction_uses_the_listing_of_its_sync`
