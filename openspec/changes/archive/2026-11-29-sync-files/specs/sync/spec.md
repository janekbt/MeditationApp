## MODIFIED Requirements
### Requirement: An audio file over the size limit on the server is not saved
A pulled custom audio file over its size limit (10 MB for a bell sound, 100 MB for a guided file) SHALL NOT be saved on the device, SHALL be listed in the sync status as too large to download, and SHALL NOT be requested again until Sync Now on that list.

#### Scenario: A sound 1 byte over the limit
- **WHEN** this device has a custom sound's row, and the server holds its file at 10 MB + 1 byte, put there outside the app
- **THEN** no file is saved, the sync succeeds, the status lists the sound as too large to download, and the next sync doesn't request it
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_sound_over_the_limit_is_listed_and_not_requested_again`

#### Scenario: A smaller file after Sync Now
- **WHEN** a sound is listed as too large to download, the server's file is replaced by a smaller one, and the user taps Sync Now on the list
- **THEN** that sync saves the sound and the list is gone
- **TEST** `meditate-core/src/sync/orchestrator.rs::sync_now_fetches_a_file_that_is_small_enough_now`

#### Scenario: A guided file over the limit, with no size announced
- **WHEN** the server streams a guided file of 100 MB + 1 byte without saying its size
- **THEN** the download stops at the limit, no file and no part of it is left on the device, the sync succeeds, and the file is listed as too large to download
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_guided_file_over_the_limit_is_cut_off_and_listed`

#### Scenario: A body over the limit without a size
- **WHEN** the server sends a body over the limit in chunks, without announcing its size
- **THEN** reading stops past the limit, nothing past it is written, and the download fails as too large
- **TEST** `meditate-core/src/sync/webdav.rs::a_chunked_body_over_the_cap_is_cut_off`

#### Scenario: The server announces a size over the limit
- **WHEN** the server's reply says the file is bigger than the limit
- **THEN** the body is not read at all
- **TEST** `meditate-core/src/sync/webdav.rs::a_body_announced_over_the_cap_is_not_read`

## ADDED Requirements
### Requirement: Audio files stream between the disk and the server
An audio upload SHALL be sent from the file and a download SHALL be written to the disk as it arrives, so a file never has to fit in memory, and a rate-limited upload SHALL be sent again whole.

#### Scenario: A download is written to the disk
- **WHEN** a guided file of over 10 MB is downloaded
- **THEN** the file on the device has exactly the server's bytes
- **TEST** `meditate-core/src/sync/webdav.rs::get_to_writes_a_body_over_ten_megabytes`

#### Scenario: An upload is sent from the file
- **WHEN** a guided file is uploaded
- **THEN** the server receives exactly the file's bytes with their length
- **TEST** `meditate-core/src/sync/webdav.rs::put_file_sends_the_file`

#### Scenario: The upload is rate limited first
- **WHEN** the server answers the upload with 429 once, then takes it
- **THEN** the second try sends the whole file from its start
- **TEST** `meditate-core/src/sync/webdav.rs::a_rate_limited_file_upload_is_sent_again_whole`

#### Scenario: A large guided file on the phone
- **WHEN** the phone uploads and then, after it is deleted locally, downloads a guided file of about 90 MB
- **THEN** both work and the app is not closed for memory
- **MANUAL** the maintainer checks it on the Fairphone; memory use on the phone can't run on the host

### Requirement: One audio file that fails to download doesn't stop the sync
A server error on one audio download SHALL count against that file as on uploads (parked at once for a lasting refusal, else when it fails again in a later sync, then listed) while the other files download and this device's changes upload; a file missing on the server, or one this device can't save, SHALL be parked and listed when it fails in a second sync; a lost connection SHALL end the downloads but still upload this device's changes; a refused login or a redirect SHALL stop the sync at once.

#### Scenario: One sound answers 500
- **WHEN** a sound's download answers 500, a guided file waits behind it, and this device has a new session
- **THEN** the guided file is saved, the session is uploaded, the sync fails with "Server error (500)", and the next sync downloads the sound
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_server_error_on_one_download_lets_the_rest_sync`

#### Scenario: A sound answers 500 in two syncs
- **WHEN** a sound's download answers 500 in two syncs
- **THEN** the second sync succeeds, the status lists the sound as refused by the server (500), and later syncs don't request it until Sync Now
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_server_error_on_a_download_in_two_syncs_parks_the_file`

#### Scenario: A file this device had before
- **WHEN** this device downloaded a sound once, its file is gone since (a peer deleted the sound and undid it), and its download now answers 403
- **THEN** the status lists the sound as refused by the server (403), and later syncs don't request it until Sync Now
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_refused_download_of_a_file_known_here_is_listed`

#### Scenario: The server refuses a download for good
- **WHEN** a sound's download answers 403
- **THEN** the sync succeeds and the status lists the sound as refused by the server (403)
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_lasting_refusal_parks_the_download`

#### Scenario: The connection drops during a download
- **WHEN** a sound's download loses the connection (or stays rate limited), a guided file waits behind it, and this device has a new session
- **THEN** the guided file is not requested, the session is uploaded, the sync fails with that error (also when an earlier file answered a server error), and the sound is not counted against
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_lost_connection_on_a_download_still_uploads`

#### Scenario: The upload fails too
- **WHEN** a sound's download answers 500 and the upload of this device's sessions then answers 507, or loses the connection
- **THEN** the sync fails with the upload's error ("Server error (507)", or "Network error", which is tried again a few seconds later)
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_failed_upload_wins_over_a_failed_download`

#### Scenario: The server never got the peer's file
- **WHEN** a sound's row arrived but its download answers 404 in two syncs (the peer couldn't upload it)
- **THEN** the first sync succeeds as before, the second lists the sound as refused by the server (404), and later syncs don't request it until Sync Now
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_download_missing_on_the_server_in_two_syncs_is_listed`

#### Scenario: A file this device can't save, in two syncs
- **WHEN** a sound can't be saved on this device (a full disk) in two syncs, and a guided file waits behind it
- **THEN** the first sync fails with "A file couldn't be saved on this device", also in a follow-up pass of that sync; the second saves the guided file, succeeds, and lists the sound as couldn't be saved on this device
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_file_that_cant_be_saved_in_two_syncs_is_listed`

#### Scenario: A refused login on a download
- **WHEN** a sound's download answers 401
- **THEN** the sync stops with "Authentication failed" and no later file is requested
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_refused_login_on_a_download_stops_the_sync`

#### Scenario: A peer's item with an id too long for a file name
- **WHEN** this device holds a sound (from a hand-made peer) whose id is over 128 bytes, and a guided file waits behind it
- **THEN** the sync succeeds and saves the guided file; the sound gets no file and is listed as unreadable
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_row_with_an_id_too_long_for_a_file_name_is_skipped`

### Requirement: An audio file that can't be read is listed
A local audio file that exists but can't be opened for upload SHALL be listed in the sync status as unreadable on this device, SHALL be parked at once, and the other files SHALL still upload.

#### Scenario: A sound without read permission
- **WHEN** a sound can't be opened for reading, and a guided file waits behind it
- **THEN** the guided file goes up, the sync succeeds, the status lists the sound as unreadable, later syncs don't try it, and after Sync Now it goes up
- **TEST** `meditate-core/src/sync/orchestrator.rs::an_unreadable_file_is_listed_and_the_rest_syncs`

#### Scenario: The list on Linux in every language
- **WHEN** the status lists files too large to download, unreadable, or that couldn't be saved
- **THEN** its heading and lines are translated in all nine languages
- **TEST** `meditate-gtk/src/i18n.rs::every_language_translates_every_text`

#### Scenario: The list on the phone in every language
- **WHEN** the phone's status lists files too large to download, unreadable, or that couldn't be saved
- **THEN** its heading and lines are translated in all nine languages
- **TEST** `meditate-android/src/app.rs::the_file_lines_are_translated`

### Requirement: The diagnostics log stays private when it is trimmed
Trimming the diagnostics log SHALL keep it readable by its owner only, and a trim that fails SHALL leave the old log whole with no temporary file behind.

#### Scenario: A log an older release left readable by all
- **WHEN** the log has mode 0644 and is over its line limit when the app starts
- **THEN** the trimmed log has mode 0600, holds the last lines, and no temporary file is left
- **TEST** `meditate-core/src/diag.rs::trimming_keeps_the_log_private`
