## MODIFIED Requirements
### Requirement: A failed sync names its reason in the user's language
After a failed sync the status SHALL name a short reason in the app's language (no connection, login refused, a server error with its status, a redirect, an unreadable reply, a local database error, a file that couldn't be saved on this device, an unreadable password) and SHALL show no reason line for an error stored before reasons existed.

#### Scenario: The connection fails
- **WHEN** a sync fails because the server can't be reached
- **THEN** the status shows the failure with the network-error reason, and the last success time stays
- **TEST** `meditate-core/src/sync/runner.rs::a_network_failure_records_its_reason`

#### Scenario: The server answers with an error status
- **WHEN** a sync fails with status 503, 404, 409 or 429, a redirect, an unreadable reply, a 401, a local database error, a local file error or an unreadable keyring
- **THEN** the status shows the matching reason, with the status number for every server error, and a redirect as a redirect
- **TEST** `meditate-core/src/sync/runner.rs::each_failure_records_its_reason`

#### Scenario: An error stored by the previous release
- **WHEN** the database holds a failed sync recorded by 26.11.0, which stored no reason
- **THEN** the status shows the failure with no reason line, and the next failure stores its reason
- **TEST** `meditate-core/src/sync/indicator.rs::an_error_from_before_reasons_shows_no_reason`

#### Scenario: The disk is full while an audio file downloads
- **WHEN** a pulled guided file can't be written on this device
- **THEN** the sync fails with "A file couldn't be saved on this device", and this device's new sessions are still uploaded
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_file_that_cant_be_saved_names_this_device_and_still_pushes`

#### Scenario: The folder is there but the file can't be written
- **WHEN** a pulled guided file's folder exists but the file can't be written in it
- **THEN** the sync fails with "A file couldn't be saved on this device"
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_pulled_file_that_cant_be_written_names_this_device`

#### Scenario: The disk is full and the upload fails too
- **WHEN** a pulled guided file can't be written, and the upload that still runs answers 503
- **THEN** the sync fails with "A file couldn't be saved on this device", not the server error
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_file_that_cant_be_saved_is_named_over_a_failed_upload`

#### Scenario: The new reason in every Linux language
- **WHEN** the Linux app runs in any of the nine languages
- **THEN** the local-file reason is translated
- **TEST** `meditate-gtk/src/i18n.rs::every_language_translates_every_text`

#### Scenario: The new reason in every Android language
- **WHEN** the phone runs in any of the nine languages
- **THEN** the local-file reason is translated
- **TEST** `meditate-android/src/app.rs::the_local_file_reason_is_translated`

### Requirement: Sync Now says when it can't prepare
When the user taps Sync Now and releasing the parked uploads fails, both apps SHALL show "Save failed" and still start the sync.

#### Scenario: The database is locked
- **WHEN** Sync Now is tapped and the write fails
- **THEN** "Save failed" shows
- **MANUAL** on the laptop: hard to force; checked in review that the result goes through `write_ok` (GTK views can't run in host tests)

#### Scenario: The phone can't release
- **WHEN** Sync Now is tapped on the phone and the release fails or the database can't be reached
- **THEN** "Save failed" shows and the sync still starts
- **TEST** `meditate-android/src/app.rs::refused_uploads_show_by_name_and_retry_sends_them_again`

## RENAMED Requirements
- FROM: `### Requirement: Linux, Sync Now says when it can't prepare`
- TO: `### Requirement: Sync Now says when it can't prepare`

## ADDED Requirements
### Requirement: A rate limit is waited out on every request
When the server answers 429, the sync SHALL wait (its Retry-After, else 1, 2, 4 up to 30 seconds) and send the same request again, at most eight times, SHALL fail at once when Retry-After is over 30 seconds, and SHALL try a delete once.

#### Scenario: A folder listing is rate limited
- **WHEN** the server answers the listing with 429 and "Retry-After: 0", then with the listing
- **THEN** the listing succeeds after two requests
- **TEST** `meditate-core/src/sync/webdav.rs::a_rate_limit_is_waited_out_on_a_listing`

#### Scenario: The rename after an upload is rate limited
- **WHEN** the upload went through and the rename answers 429 once
- **THEN** the rename is sent again and succeeds, without a second upload
- **TEST** `meditate-core/src/sync/webdav.rs::a_rate_limit_is_waited_out_on_a_rename`

#### Scenario: The server keeps rate limiting
- **WHEN** every answer is 429 with "Retry-After: 0"
- **THEN** the request fails as rate limited after eight tries
- **TEST** `meditate-core/src/sync/webdav.rs::a_rate_limit_that_never_ends_fails_after_eight_tries`

#### Scenario: The server sends no Retry-After
- **WHEN** the server keeps answering 429 without Retry-After
- **THEN** the waits are 1, 2, 4, 8, 16, 30 and 30 seconds, then the request fails
- **TEST** `meditate-core/src/sync/webdav.rs::the_waits_without_retry_after_double_up_to_thirty_seconds`

#### Scenario: The server asks for more than 30 seconds
- **WHEN** the answer is 429 with "Retry-After: 31"
- **THEN** the request fails at once, after one try
- **TEST** `meditate-core/src/sync/webdav.rs::a_rate_limit_over_thirty_seconds_fails_at_once`

#### Scenario: A cleanup delete is rate limited
- **WHEN** a delete answers 429
- **THEN** it is tried once, so compaction isn't held for minutes per old batch
- **TEST** `meditate-core/src/sync/webdav.rs::a_rate_limited_delete_tries_once`

### Requirement: Compaction finishes its deletes before it compacts again
When the server holds more old batches than the threshold, a sync SHALL first delete the batches an earlier compaction already merged, SHALL stop deleting at the first rate limit and leave the rest for the next sync, and SHALL merge again only when the batches not merged yet pass the threshold.

#### Scenario: Compaction meets a rate limit
- **WHEN** compaction's first delete answers 429
- **THEN** no further delete is sent, the sync succeeds, and the old batches wait for the next sync
- **TEST** `meditate-core/src/sync/orchestrator.rs::compaction_stops_deleting_at_a_rate_limit`

#### Scenario: The next sync after compaction met a rate limit
- **WHEN** the deletes of a compaction were cut short by a 429, and the next sync can delete
- **THEN** it deletes the old batches and uploads no second copy of the whole log
- **TEST** `meditate-core/src/sync/orchestrator.rs::compaction_finishes_its_deletes_before_compacting_again`

#### Scenario: An audio upload fails in a sync that compacts
- **WHEN** more batches than the threshold are on the server and a sound's upload answers 503
- **THEN** the sync fails with "Server error (503)" and the batches are merged all the same
- **TEST** `meditate-core/src/sync/orchestrator.rs::compaction_runs_when_an_audio_upload_fails`

#### Scenario: The leftovers meet a rate limit
- **WHEN** an earlier compaction's leftovers are still on the server, new batches pass the threshold, and the first leftover delete answers 429
- **THEN** the sync sends no further delete and no second copy of the whole log
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_rate_limit_on_the_leftovers_stops_the_round`

#### Scenario: A batch that can never be deleted
- **WHEN** one batch an earlier compaction merged always answers 403 to its delete, and new batches pass the threshold
- **THEN** compaction merges the new batches; only that one old batch stays
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_batch_that_cant_be_deleted_doesnt_stop_compaction`

### Requirement: A brief network failure is tried again
When a sync fails because the server can't be reached, both apps SHALL try it again after 5 and after 10 seconds within the same sync and SHALL record only the last outcome; other failures SHALL NOT be tried again.

#### Scenario: The Wi-Fi wakes up after the first try
- **WHEN** the first try can't reach the server and the second works
- **THEN** the sync succeeds and the status shows no failure
- **TEST** `meditate-core/src/sync/runner.rs::a_network_failure_is_tried_again`

#### Scenario: The first try pulled, then lost the network
- **WHEN** the first try pulls a label from the other device, its upload loses the connection, and the second try works
- **THEN** the label's screens refresh after the first try, before the retry's wait
- **TEST** `meditate-core/src/sync/runner.rs::a_retry_keeps_what_the_first_try_pulled`

#### Scenario: The account is removed while the retry waits
- **WHEN** the first try can't reach the server and the user removes the account before the retry
- **THEN** no retry is sent and the status stays hidden
- **TEST** `meditate-core/src/sync/runner.rs::a_retry_stops_when_the_account_is_gone`

#### Scenario: The password is wrong
- **WHEN** the server answers 401
- **THEN** the sync fails after one try
- **TEST** `meditate-core/src/sync/runner.rs::a_lasting_failure_is_not_tried_again`

### Requirement: Only a lasting refusal parks an audio file at once
An audio upload SHALL be parked as "not uploaded" at once when the server refuses it for good (507, or a 4xx other than 400, 404, 408, 409, 423 and 429) or it is over the size sync carries; any other server error SHALL let the other files upload, fail the sync with its status, and park the file when it fails again in a later sync; retries and follow-up passes inside one sync SHALL neither send it again nor count; Sync Now SHALL release only the parked files the status lists.

#### Scenario: Which answers are lasting
- **WHEN** an upload answers 403, 413, 415, 507, 400, 404, 408, 409, 423, 500, 503 or 504
- **THEN** the first four park the file at once, the others don't
- **TEST** `meditate-core/src/sync/uploads.rs::which_answers_park_at_once`

#### Scenario: The server is in maintenance
- **WHEN** a bell sound's upload answers 503, and a guided file waits behind it
- **THEN** the guided file goes up, the sync fails with "Server error (503)", the sound is not parked, and the next sync uploads it
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_temporary_server_error_on_an_upload_is_tried_next_sync`

#### Scenario: A proxy answers 504 to one big file every time
- **WHEN** a bell sound's upload answers 504 in two syncs, however far apart
- **THEN** the second sync succeeds, the status lists the sound as not uploaded, and later syncs don't send it until Sync Now on that list
- **TEST** `meditate-core/src/sync/runner.rs::a_server_error_in_two_syncs_parks_the_file`

#### Scenario: A network failure between two 504s
- **WHEN** a sound failed once with 504, and the next sync loses the connection while uploading it
- **THEN** it still counts as failed once, so a 504 in the sync after parks it
- **TEST** `meditate-core/src/sync/runner.rs::a_network_failure_does_not_count_against_a_file`

#### Scenario: The network retry a few seconds later
- **WHEN** a sound answers 503 and a guided file then loses the connection, so the sync is tried again twice
- **THEN** the sound is sent once in that sync, is not parked, and the sync fails with "Server error (503)"
- **TEST** `meditate-core/src/sync/runner.rs::a_retry_neither_resends_nor_parks_a_failed_file`

#### Scenario: A save during the sync starts a follow-up pass
- **WHEN** a sound answers 503, and a save during that sync makes it run a second pass
- **THEN** the second pass doesn't send the sound, the sound is not parked, and the sync fails with "Server error (503)"
- **TEST** `meditate-core/src/sync/runner.rs::a_follow_up_pass_is_the_same_sync`

#### Scenario: The first pass stops before it reaches the server
- **WHEN** a sound answered 503 in one sync, the next sync's first pass can't read the password, and a save during it starts a follow-up pass
- **THEN** the follow-up belongs to the new sync: it sends the sound, and a second 503 parks it
- **TEST** `meditate-core/src/sync/runner.rs::a_first_pass_that_stops_early_still_starts_a_sync`

#### Scenario: The first pass can't open the database
- **WHEN** the first pass of a sync can't open the database, and a follow-up pass then can
- **THEN** the follow-up starts the new sync
- **TEST** `meditate-core/src/sync/runner.rs::a_pass_that_cant_open_the_database_starts_no_sync`

#### Scenario: A refused login or a redirect on an upload
- **WHEN** a sound's upload answers 401 or a redirect
- **THEN** the sync fails, and the sound is not marked as failed
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_refused_login_or_a_redirect_on_an_upload_counts_against_no_file`

#### Scenario: Sync Now while the status shows a server error
- **WHEN** a file is parked for 413, the last sync failed with 503, and the user taps Sync Now; later a sync succeeds and the user taps Sync Now on the list
- **THEN** the first tap leaves the file parked (the red status didn't list it); the second releases it, and a deleted file's row stays for Undo
- **TEST** `meditate-core/src/sync/indicator.rs::sync_now_releases_only_the_parked_files_it_shows`

#### Scenario: Sync Now tapped while a sync runs
- **WHEN** a sound is parked, a sync starts, and the user taps Sync Now while it uploads a guided file the server refuses for good
- **THEN** after that sync the sound is no longer parked, and the guided file is
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_release_during_a_sync_is_kept`

#### Scenario: The server refuses the file type
- **WHEN** a guided file's upload answers 415
- **THEN** the sync succeeds and the file shows as not uploaded
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_lasting_refusal_parks_the_upload`

#### Scenario: The rate limit outlasts its waits on an upload
- **WHEN** a sound's upload keeps answering 429
- **THEN** the sync fails with "Server error (429)" and the sound is not marked as failed
- **TEST** `meditate-core/src/sync/orchestrator.rs::an_endless_rate_limit_stops_the_sync_without_marking_the_file`

#### Scenario: A file parked by the last release
- **WHEN** the database from 26.11.1 lists a guided file as refused for 413, and the new release opens it
- **THEN** the status still lists it as too large for the server, and syncs don't send it until Sync Now
- **TEST** `meditate-core/src/sync/uploads.rs::a_list_from_the_last_release_stays_parked`

#### Scenario: The last release uploaded a file parked here
- **WHEN** this release parked a file, 26.11.1 ran meanwhile and uploaded it, and this release opens the database again
- **THEN** the file no longer shows as not uploaded
- **TEST** `meditate-core/src/sync/uploads.rs::a_file_an_older_release_uploaded_is_no_longer_parked`

#### Scenario: "Push My Data" after a wiped server
- **WHEN** a file is parked and the user picks "Push My Data" after the server was wiped
- **THEN** the next sync sends the file too
- **TEST** `meditate-core/src/sync/settings.rs::prepare_push_local_recovery_releases_parked_files`

#### Scenario: "Wipe Local" after a wiped server
- **WHEN** a file is parked and the user picks "Wipe Local" to match the server
- **THEN** no file shows as not uploaded afterwards
- **TEST** `meditate-core/src/sync/settings.rs::prepare_wipe_local_recovery_forgets_failed_uploads`

#### Scenario: Another server is saved
- **WHEN** a file is parked and the user saves a different server
- **THEN** the first sync with the new server sends the file
- **TEST** `meditate-core/src/sync/settings.rs::a_new_account_starts_with_no_parked_files`

### Requirement: A folder that already exists is fine, other statuses keep their number
Creating a folder that exists (405, or 409 from servers that send it) SHALL count as success, folder paths SHALL end in a slash, and every other error status SHALL keep its number in the sync status.

#### Scenario: Statuses keep their number
- **WHEN** a request answers 405, 409 or 412
- **THEN** the error carries that status
- **TEST** `meditate-core/src/sync/webdav.rs::every_status_keeps_its_number`

#### Scenario: The folder exists
- **WHEN** creating the app's folders answers 405 or 409
- **THEN** they count as there, and the sync goes on
- **TEST** `meditate-core/src/sync/orchestrator.rs::an_existing_folder_is_fine`

#### Scenario: An nginx WebDAV server
- **WHEN** the app creates a folder
- **THEN** the folder path is sent with a trailing slash, which nginx needs
- **TEST** `meditate-core/src/sync/webdav.rs::mkcol_sends_a_folder_path`

### Requirement: The connection test names the same reasons as the sync status
The Test button SHALL show the reason the sync status would show for the same answer, and "Not a WebDAV folder" for a 404, in both apps.

#### Scenario: Each answer
- **WHEN** the test's listing works, answers 401, 404 or 503, can't connect or is redirected
- **THEN** the result is OK, login refused, not a WebDAV folder, "Server error (503)", no connection and a redirect
- **TEST** `meditate-core/src/sync/credentials.rs::the_connection_test_names_the_sync_reasons`

#### Scenario: The toast on both apps
- **WHEN** the user taps Test with a wrong password, on the phone and on Linux
- **THEN** the toast reads like the status ("Authentication failed" on Linux), in full at phone width
- **MANUAL** the maintainer checks it on the Fairphone and the laptop; toasts can't run on the host
