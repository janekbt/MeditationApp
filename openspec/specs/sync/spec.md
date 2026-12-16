# Sync

## Purpose
Sync keeps sessions, labels, presets and the other synced items the
same on every device of a user, through their own WebDAV server; each
device writes its changes under its own device id.

## Requirements

### Requirement: A phone transfer leaves the device id behind
Moving to a new phone with Android's phone-to-phone transfer SHALL NOT copy the app's data, so the new phone gets its own device id.

#### Scenario: The old phone keeps syncing after a transfer
- **WHEN** the user transfers their apps to a new phone and keeps using the old one
- **THEN** the new phone starts without Meditate's data and the two phones sync under different device ids
- **TEST** `meditate-android/src/app.rs::a_phone_transfer_takes_no_app_data`

### Requirement: "Push My Data" after a wiped server restores every session
After the user answers the wiped-server question with "Push My Data", the next sync SHALL upload every session, custom sound and guided file again, also those uploaded before.

#### Scenario: Sessions synced before the server was wiped
- **WHEN** a device synced a session, a custom sound and a guided file, the server folder is emptied and the user picks "Push My Data"
- **THEN** the next sync succeeds and a new device gets the session, the sound and the guided file
- **TEST** `meditate-core/src/sync/orchestrator.rs::push_local_recovery_reuploads_every_old_session`

#### Scenario: Every event is waiting for upload again
- **WHEN** all events were uploaded and the recovery runs
- **THEN** every event is waiting for upload
- **TEST** `meditate-core/src/sync/settings.rs::prepare_push_local_recovery_flags_all_events_unsynced`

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

### Requirement: Sync works against a server that refuses to create a folder twice
Sync SHALL succeed against a server that refuses to create an existing folder, refuses a file in a missing folder and reports a missing folder as not found, as Nextcloud does.

#### Scenario: Two syncs, each with a new custom sound and guided file
- **WHEN** a device syncs twice against such a server, adding a custom sound and a guided file before each sync
- **THEN** both syncs succeed and a new device pulls all four files
- **TEST** `meditate-core/src/sync/orchestrator.rs::two_syncs_with_audio_files_work_against_a_strict_server`

### Requirement: The sync settings say which address and password to enter
Both apps SHALL label the address field "WebDAV URL" and say where Nextcloud shows that address and where to create an app password.

#### Scenario: A Linux user opens the Nextcloud settings
- **WHEN** Preferences is opened on Linux in German and its Nextcloud Sync page opened
- **THEN** the Nextcloud Sync page names the WebDAV address under Files settings and the app password under Personal settings, Security, in German, and the first field reads "WebDAV-URL"
- **MANUAL** Janek on the laptop: the preferences dialog only renders in a running app

#### Scenario: An Android user opens the Nextcloud settings on a narrow phone
- **WHEN** Preferences is opened on the phone in German
- **THEN** the same sentence and label show in German, wrapped in full with nothing cut off and no box characters
- **MANUAL** Janek on the FP5: layout at phone width only shows on the device

#### Scenario: The new texts in every Linux language
- **WHEN** a Linux catalog lacks the label or the sentence
- **THEN** the check names the language and the text
- **TEST** `meditate-gtk/src/i18n.rs::every_language_translates_every_text`

#### Scenario: The new texts in every Android language
- **WHEN** an Android catalog lacks the label or the sentence, or leaves one empty
- **THEN** the check names the language and the text
- **TEST** `meditate-android/src/app.rs::nextcloud_help_is_translated`

### Requirement: A server that goes silent mid-request cannot hold a sync
When the server stops sending in the middle of an answer, the request SHALL end with a network error once one read has waited the read limit, on a fresh connection and on one reused from an earlier request of the same sync.

#### Scenario: The server sends the headers and then nothing
- **WHEN** a request's answer headers arrive and the body never does
- **THEN** the request ends with a network error after the read limit
- **TEST** `meditate-core/src/sync/webdav.rs::a_server_silent_after_the_headers_ends_the_request`

#### Scenario: The server goes silent on a reused connection
- **WHEN** a first request is answered in full and the second one on the same connection gets only its headers
- **THEN** the second request ends with a network error after the read limit
- **TEST** `meditate-core/src/sync/webdav.rs::a_server_silent_on_a_reused_connection_ends_the_request`

### Requirement: Server text stays out of the sync status
When the server answers with an error status, a redirect or a listing that is not WebDAV XML, the sync status SHALL name only the status, that it redirected or the parser's complaint, with at most a short cleaned excerpt of the page in the log.

#### Scenario: The server answers 500 with an error page
- **WHEN** a request gets a 500 whose page names the server's host
- **THEN** the sync error reads "server returned 500" without the page or the host
- **TEST** `meditate-core/src/sync/webdav.rs::a_server_error_shows_only_its_status`

#### Scenario: The server redirects elsewhere
- **WHEN** a request gets a redirect to an address with a user name and host
- **THEN** the sync error says the server redirected, without the address
- **TEST** `meditate-core/src/sync/webdav.rs::a_redirect_error_hides_its_target`

#### Scenario: The folder listing comes back as a web page
- **WHEN** the server answers the folder listing with success but a page instead of WebDAV XML (a proxy's login page naming the host)
- **THEN** the sync error names the parser's complaint only, without the page or the host
- **TEST** `meditate-core/src/sync/webdav.rs::a_listing_that_is_a_web_page_shows_no_page_text`

#### Scenario: The folder listing is a well-formed XHTML page
- **WHEN** the listing comes back as a page that is valid XML but not a WebDAV multistatus
- **THEN** the sync fails with a malformed response instead of reading an empty folder
- **TEST** `meditate-core/src/sync/webdav.rs::a_listing_that_is_an_xhtml_page_is_malformed`

#### Scenario: The error page is long or holds control characters
- **WHEN** the error page is longer than 512 characters or holds line breaks and escape characters
- **THEN** the logged excerpt is at most 512 characters with no control characters
- **TEST** `meditate-core/src/sync/webdav.rs::the_logged_error_excerpt_is_short_and_clean`

### Requirement: A leftover upload is not reported as unreadable
When the events folder on the server holds a `.tmp` file left by an interrupted upload, a pull SHALL skip it without reporting it, and still report any other file it cannot read.

#### Scenario: A leftover upload next to a stray file
- **WHEN** the events folder lists a batch, a stray file and a leftover `.json.tmp`
- **THEN** only the stray file is reported as unreadable
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_leftover_upload_is_not_reported_as_unreadable`

### Requirement: Tapping the sync symbol shows the sync status
Clicking or tapping the sync symbol SHALL show the current sync state, the reason or the files concerned and the next step as buttons, on Linux and Android, except after a wiped server, where it opens the recovery dialog as before.

#### Scenario: Tapping after a good sync
- **WHEN** the last sync succeeded and the user taps the sync symbol
- **THEN** the status says when it last synced and offers Preferences and Sync Now
- **TEST** `meditate-core/src/sync/indicator.rs::a_good_sync_offers_preferences_and_sync_now`

#### Scenario: Tapping while a sync runs
- **WHEN** a sync is running and the user taps the sync symbol
- **THEN** the status says it is syncing and offers only Preferences
- **TEST** `meditate-core/src/sync/indicator.rs::a_running_sync_offers_no_second_sync`

#### Scenario: Tapping after files were not uploaded
- **WHEN** the server refused an audio file and the user taps the sync symbol
- **THEN** the status names each file with its reason and offers Preferences and Sync Now
- **TEST** `meditate-core/src/sync/indicator.rs::refused_uploads_show_by_name_until_retried`

#### Scenario: Tapping without a saved password
- **WHEN** no password is saved and the user taps the sync symbol
- **THEN** the status says so and offers only Enter Password, which opens the sync settings
- **TEST** `meditate-core/src/sync/indicator.rs::a_missing_password_offers_only_enter_password`

#### Scenario: Tapping after the server was wiped
- **WHEN** the last sync found the server wiped and the user taps the sync symbol
- **THEN** the recovery dialog opens instead of the status
- **TEST** `meditate-core/src/sync/indicator.rs::action_for_data_lost_error_opens_recovery`

#### Scenario: Tapping on a phone and on Linux
- **WHEN** the user taps the symbol in each state on the phone, and clicks it on Linux
- **THEN** a dialog (phone) or a popover (Linux) shows the whole text without cutting it off, in German and in Russian at phone width, and its buttons do what they say
- **MANUAL** the maintainer checks it on the Fairphone and the laptop; layout and taps can't run on the host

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

### Requirement: A save that changes nothing sends nothing
Saving a preset, interval bell, Box Breath phase, vibration pattern, guided file, bell sound or session with the values it already has SHALL write nothing and send nothing to other devices, so it cannot undo an edit another device made.

#### Scenario: The laptop overrides a preset with the same settings after the phone renamed it
- **WHEN** the phone renames a preset and, before syncing, the laptop saves that preset's unchanged settings over it, then both sync
- **THEN** both show the phone's new name
- **TEST** `meditate-core/src/db/presets.rs::an_unchanged_override_keeps_a_peers_rename`

#### Scenario: Starring a preset that is already starred
- **WHEN** a starred preset is starred again
- **THEN** nothing is sent
- **TEST** `meditate-core/src/db/presets.rs::starring_a_starred_preset_sends_nothing`

#### Scenario: A Box Breath phase written with its own values
- **WHEN** the phone changes the inhale sound and, before syncing, the laptop writes the inhale phase with its old values, then both sync
- **THEN** both keep the phone's sound
- **TEST** `meditate-core/src/db/box_breath_phases.rs::an_unchanged_phase_write_keeps_a_peers_edit`

#### Scenario: An interval bell saved or switched without a change
- **WHEN** an interval bell is saved with the values it has, or switched on while on
- **THEN** nothing is sent
- **TEST** `meditate-core/src/db/interval_bells.rs::an_unchanged_bell_write_sends_nothing`

#### Scenario: A vibration pattern saved without a change
- **WHEN** the phone edits a pattern and, before syncing, the laptop saves its old version without changing it, then both sync
- **THEN** both show the phone's version
- **TEST** `meditate-core/src/db/vibration_patterns.rs::an_unchanged_pattern_save_keeps_a_peers_edit`

#### Scenario: A guided file starred again
- **WHEN** a starred guided file is starred again
- **THEN** nothing is sent
- **TEST** `meditate-core/src/db/guided_files.rs::starring_a_starred_guided_file_sends_nothing`

#### Scenario: A session edited without a change
- **WHEN** a Log entry is saved with the values it has
- **THEN** nothing is sent
- **TEST** `meditate-core/src/db/sessions.rs::an_unchanged_session_edit_sends_nothing`

### Requirement: What one device saves, every device stores the same
Every item saved on one device SHALL be stored on another device, after a sync, with exactly the same values.

#### Scenario: Each kind of item read on a fresh device
- **WHEN** one device creates, renames, stars and edits a preset, an interval bell, a Box Breath phase, a vibration pattern, a guided file, a bell sound and a session, and a fresh device pulls the events
- **THEN** every row on the fresh device equals the row on the first one
- **TEST** `meditate-core/src/db/events.rs::every_local_write_is_stored_as_a_peer_stores_it`

### Requirement: A peer's lengths are clamped
A length or bell time from another device that is negative, too large or not a whole number SHALL be stored as the nearest value a local save would store, for sessions, guided files, vibration patterns and interval bells.

#### Scenario: A damaged session length arrives
- **WHEN** a peer sends a session of 4294967896 seconds, one of 600.0 seconds and one of -5 seconds
- **THEN** they are stored as 4294967295, 600 and 0 seconds
- **TEST** `meditate-core/src/db/sessions.rs::a_peers_damaged_length_is_clamped`

#### Scenario: A damaged guided file length arrives
- **WHEN** a peer sends guided files of 4294967896 and 600.0 seconds
- **THEN** they are stored as 4294967295 and 600 seconds
- **TEST** `meditate-core/src/db/guided_files.rs::a_peers_damaged_file_length_is_clamped`

#### Scenario: A damaged pattern length arrives
- **WHEN** a peer sends a vibration pattern of 1200.0 ms
- **THEN** it is stored as 1200 ms
- **TEST** `meditate-core/src/db/vibration_patterns.rs::a_peers_damaged_pattern_length_is_clamped`

#### Scenario: Damaged bell times arrive
- **WHEN** a peer sends an interval bell of 90.0 seconds with a step of 4294967896 seconds
- **THEN** it rings every 90 seconds, its step stored as 4294967295
- **TEST** `meditate-core/src/db/interval_bells.rs::a_peers_damaged_bell_times_are_clamped`

### Requirement: A sync refreshes only the screens its changes touch
After a sync, each app SHALL re-read only the screens showing what that sync brought from other devices, and nothing when it brought nothing, also when it failed.

#### Scenario: A delete on Log page 3 while a sync only uploads
- **WHEN** the Log is scrolled to its third page, a session is deleted, and the sync that follows only uploads
- **THEN** the Log keeps its pages and position, and no other screen reloads
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_sync_that_only_uploads_refreshes_nothing`

#### Scenario: Offline, every save starts a sync that cannot reach the server
- **WHEN** the device is offline and a session is deleted on Log page 3
- **THEN** the failed syncs reload no screen
- **TEST** `meditate-core/src/sync/runner.rs::an_attempt_that_fails_before_the_server_refreshes_nothing`

#### Scenario: A session from the other device arrives
- **WHEN** a sync brings a session saved on the other device
- **THEN** the Log and Stats with the streak are re-read, Setup and the guided list are not
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_pulled_session_refreshes_the_log_and_stats`

#### Scenario: A setting from the other device arrives
- **WHEN** a sync brings the changed daily goal, and later another changed setting such as the starting bell
- **THEN** the goal re-reads Setup and Stats, the other setting only Setup; the Log is not re-read
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_pulled_setting_refreshes_setup_and_stats`

#### Scenario: An audio file downloads
- **WHEN** a sync downloads a bell sound's audio, and later a guided file's
- **THEN** the bell sound re-reads Setup, the guided file Setup and the guided list
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_downloaded_audio_file_refreshes_the_guided_list_and_setup`

#### Scenario: The upload fails after the download worked
- **WHEN** a sync brings a session and then fails to upload
- **THEN** the Log and Stats still show the new session
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_failed_upload_still_reports_what_the_download_applied`

#### Scenario: Linux, the page that is not shown
- **WHEN** a sync brings a session while the Linux app shows the Timer page, and the user then opens the Log
- **THEN** the Timer streak updates at once and the Log shows the session when opened
- **MANUAL** on the laptop: save a session on the phone, sync, watch the streak, open the Log (GTK views can't run in host tests)

### Requirement: A sync starts only after a write that changed something
Each app SHALL start a sync after a local write that recorded a change for other devices, and SHALL NOT start one after a write that changed nothing.

#### Scenario: A setting saved with the value it already has
- **WHEN** a setting is written with its current value
- **THEN** the write reports no change, so no sync starts and no screen is marked
- **TEST** `meditate-core/src/db/events.rs::a_write_that_changes_nothing_reports_nothing`

#### Scenario: A label renamed
- **WHEN** a label is renamed
- **THEN** the write reports the Log, Stats, Setup and the label lists, so a sync starts and those screens re-read when shown
- **TEST** `meditate-core/src/db/events.rs::a_committed_write_reports_the_screens_it_touches`

#### Scenario: A write that fails
- **WHEN** a write fails and is undone
- **THEN** it reports no change
- **TEST** `meditate-core/src/db/events.rs::an_undone_write_reports_nothing`

#### Scenario: Linux, idle
- **WHEN** the Linux app is open and nothing is written
- **THEN** no timer wakes it to check for changes, and a slider or switch change in Setup updates the active preset mark once
- **MANUAL** on the laptop: change the Timer length to a starred preset's length, its row shows as active; change it back, the mark goes (GTK views can't run in host tests)

### Requirement: Sync Now says when it can't prepare
When the user taps Sync Now and releasing the parked uploads fails, both apps SHALL show "Couldn't save. Try again in a moment; if it keeps failing, free up storage." and still start the sync.

#### Scenario: The database is locked
- **WHEN** Sync Now is tapped and the write fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows
- **MANUAL** on the laptop: hard to force; checked in review that the result goes through `write_ok` (GTK views can't run in host tests)

#### Scenario: The phone can't release
- **WHEN** Sync Now is tapped on the phone and the release fails or the database can't be reached
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows and the sync still starts
- **TEST** `meditate-android/src/app.rs::refused_uploads_show_by_name_and_retry_sends_them_again`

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
The Test button SHALL show the reason the sync status would show for the same answer, and "Not a WebDAV folder. Check the WebDAV URL." for a 404, in both apps.

#### Scenario: Each answer
- **WHEN** the test's listing works, answers 401, 404 or 503, can't connect or is redirected
- **THEN** the result is OK, login refused, not a WebDAV folder, "Server error (503)", no connection and a redirect
- **TEST** `meditate-core/src/sync/credentials.rs::the_connection_test_names_the_sync_reasons`

#### Scenario: The toast on both apps
- **WHEN** the user taps Test with a wrong password, on the phone and on Linux
- **THEN** the toast reads like the status ("The server refused the login. Check the username and app password in Preferences." on Linux), in full at phone width
- **MANUAL** the maintainer checks it on the Fairphone and the laptop; toasts can't run on the host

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
- **THEN** the sync fails with the upload's error ("Server error (507)", or "No connection to the server. Check the internet connection, then sync again.", which is tried again a few seconds later)
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_failed_upload_wins_over_a_failed_download`

#### Scenario: The server never got the peer's file
- **WHEN** a sound's row arrived but its download answers 404 in two syncs (the peer couldn't upload it)
- **THEN** the first sync succeeds as before, the second lists the sound as refused by the server (404), and later syncs don't request it until Sync Now
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_download_missing_on_the_server_in_two_syncs_is_listed`

#### Scenario: A file this device can't save, in two syncs
- **WHEN** a sound can't be saved on this device (a full disk) in two syncs, and a guided file waits behind it
- **THEN** the first sync fails with "A synced file couldn't be saved on this device. Free up storage, then sync again.", also in a follow-up pass of that sync; the second saves the guided file, succeeds, and lists the sound as couldn't be saved on this device
- **TEST** `meditate-core/src/sync/orchestrator.rs::a_file_that_cant_be_saved_in_two_syncs_is_listed`

#### Scenario: A refused login on a download
- **WHEN** a sound's download answers 401
- **THEN** the sync stops with "The server refused the login. Check the username and app password in Preferences." and no later file is requested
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

### Requirement: Resetting for a new server or "Push My Data" is all or nothing
When the account changes or the user picks "Push My Data", the device SHALL forget what it knows of the server and queue its whole history in one step, so a reset cut short leaves the device as it was.

#### Scenario: "Push My Data" is cut short
- **WHEN** "Push My Data" fails after it started forgetting the server's batches
- **THEN** nothing is forgotten and no event is queued, the status still offers the recovery, and trying again uploads every session
- **TEST** `meditate-core/src/sync/settings.rs::a_push_local_cut_short_changes_nothing`

#### Scenario: The app says that "Push My Data" or "Wipe Local" couldn't start
- **WHEN** preparing "Push My Data" or "Wipe Local" fails, or the database can't be reached
- **THEN** both apps show "Couldn't save. Try again in a moment; if it keeps failing, free up storage." and start no sync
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

### Requirement: The sync symbol claims success only after a sync
The sync symbol SHALL show neutral sync arrows while an account is set up but no sync has finished yet, a check only after a sync succeeded, and the warning after a failure, in both apps.

#### Scenario: Right after saving the account
- **WHEN** the user saved a sync account and no sync has finished yet
- **THEN** the sync symbol shows neutral sync arrows, not a check
- **TEST** `meditate-core/src/sync/indicator.rs::the_sync_symbol_claims_success_only_after_a_sync`

#### Scenario: After the first good sync
- **WHEN** the first sync succeeded
- **THEN** the sync symbol shows the check
- **TEST** `meditate-core/src/sync/indicator.rs::the_sync_symbol_claims_success_only_after_a_sync`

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

### Requirement: A save that changes nothing doesn't wait for a sync
A save that changes nothing SHALL finish without waiting for another connection's write, so it never fails with "Couldn't save. Try again in a moment; if it keeps failing, free up storage." while a sync writes.

#### Scenario: Unchanged saves while a sync holds the write
- **WHEN** another connection holds a write and the app saves a setting, a preset, an interval bell, a Box Breath phase, a vibration pattern, a guided file, a bell sound, a label and a Log entry each with the values they have, deletes a label and a preset that are already gone, drops a preset, a starred preset, a guided file and a Starred Files row on the place they have, and saves the Starting bell with its stored values
- **THEN** every one succeeds at once and nothing is sent
- **TEST** `meditate-core/src/db/mod.rs::an_unchanged_save_does_not_wait_for_a_sync`

#### Scenario: A real change still waits its turn
- **WHEN** another connection holds a write and the app saves a changed setting
- **THEN** the save waits for that write, as before
- **TEST** `meditate-core/src/db/mod.rs::a_changed_setting_waits_for_a_sync`

#### Scenario: A sync wrote between the first look and the lock
- **WHEN** a save sees a change without the lock, and under the lock the change is gone (a sync wrote the same values or deleted the item)
- **THEN** nothing is written and nothing is sent
- **TEST** `meditate-core/src/db/mod.rs::a_change_gone_by_the_lock_writes_nothing`

#### Scenario: A sync deletes an item while it is moved
- **WHEN** a sync deletes a preset just as the user drops it on a new place
- **THEN** the drop writes nothing and the app keeps running: the look without the lock reads one commit, so the preset is never found and then missing from its list
- **TEST** `meditate-core/src/db/mod.rs::the_first_look_reads_one_commit`

#### Scenario: A save after a write whose undo failed
- **WHEN** a write failed and its undo failed too, so its value shows but never landed, and the user saves that value again
- **THEN** the save lands instead of being taken as unchanged
- **TEST** `meditate-core/src/db/mod.rs::a_save_after_a_failed_undo_is_not_taken_as_unchanged`

#### Scenario: The app opens while a sync writes
- **WHEN** another connection holds a write and the app opens a database it opened before
- **THEN** the database opens at once
- **TEST** `meditate-core/src/db/mod.rs::opening_during_a_sync_write_does_not_wait`

### Requirement: Same names from a sync stay for every kind
A preset, guided file or vibration pattern from another device whose name is already used here SHALL be stored and shown under its own name, beside the other.

#### Scenario: Two devices create a preset "Calm" before they sync
- **WHEN** two devices each create a preset "Calm", a guided file "Body Scan" and a pattern "Wave" with different settings, and both sync
- **THEN** both devices show two of each under that name, each with its own settings, and no item is renamed
- **TEST** `meditate-core/src/db/events.rs::same_names_from_two_devices_all_stay`

#### Scenario: A device on 26.11 sends a conflict name
- **WHEN** a device still on 26.11 sends a label, preset, guided file or pattern under its stored "Calm (conflict-...)" name
- **THEN** it is stored and shown as "Calm"
- **TEST** `meditate-core/src/db/events.rs::an_old_peers_suffixed_name_is_stored_plain`

#### Scenario: The update finds a conflict name in this device's history
- **WHEN** the app updates over a 26.11.1 database whose suffixed preset was starred there, so its newest event carries "Calm (conflict-...)"
- **THEN** the preset shows as "Calm" after the update
- **TEST** `meditate-core/src/db/mod.rs::a_release_event_with_a_conflict_name_rebuilds_plain`

#### Scenario: A peer renames its item to a name used here
- **WHEN** a peer renames its preset "Evening" to "Calm" while this device has a preset "Calm"
- **THEN** both presets show as "Calm" here after the sync
- **TEST** `meditate-core/src/db/events.rs::a_peers_rename_to_a_used_name_is_stored_as_it_is`

### Requirement: Wipe Local keeps the bundled items whole
Wipe Local SHALL keep the bundled bell sounds and vibration patterns together with their history, so each kept item is what its history says.

#### Scenario: Rebuilding after Wipe Local
- **WHEN** a device with an edited bundled pattern and user items wipes local, and then everything is rebuilt from the history
- **THEN** no item changes
- **TEST** `meditate-core/src/db/events.rs::after_wipe_local_every_row_is_the_rebuild_of_its_events`

#### Scenario: An edit right after Wipe Local
- **WHEN** a bundled pattern was renamed before Wipe Local, and is renamed again right after it
- **THEN** the new name stays on this device and wins on a peer
- **TEST** `meditate-core/src/db/events.rs::an_edit_after_wipe_local_beats_the_kept_history`

#### Scenario: A peer's pattern with a bundled pattern's name after Wipe Local
- **WHEN** a device wipes local and then pulls a peer's own pattern named "Pulse"
- **THEN** both patterns "Pulse" show, and the bundled one is unchanged
- **TEST** `meditate-core/src/db/events.rs::after_wipe_local_a_peers_same_named_pattern_stays_beside_the_bundled_one`

### Requirement: A session finds its label whichever arrives first
A synced session SHALL show its label once both have arrived, in whatever order and in however many syncs they came, also when the label was deleted here and a peer's later rename or a restored backup brought it back.

#### Scenario: The session arrives a sync before its label, on a database from 26.11.1
- **WHEN** a database written by 26.11.1 is opened, a pull brings a session on label "Focus" and a later pull brings "Focus"
- **THEN** the session shows "Focus"
- **TEST** `meditate-core/src/db/mod.rs::a_release_database_links_a_session_to_its_late_label`

#### Scenario: Session and label in one pull, the session rebuilt first
- **WHEN** one pull brings a label and a session on it, and the session's row is rebuilt before the label's
- **THEN** the session shows the label
- **TEST** `meditate-core/src/db/events.rs::a_session_and_its_label_link_in_either_order`

#### Scenario: A peer's rename brings back a label deleted here
- **WHEN** this device deletes "Walk" (its sessions lose it) and a peer renamed "Walk" to "Stroll" later than that delete
- **THEN** after the pull "Stroll" is back and those sessions show "Stroll"
- **TEST** `meditate-core/src/db/labels.rs::a_label_a_peers_rename_brings_back_gets_its_sessions_back`

#### Scenario: A restored backup brings back a label deleted here
- **WHEN** this device deletes "Walk" (its sessions lose it) and a backup holding "Walk" is restored
- **THEN** "Walk" is back and its sessions show it
- **TEST** `meditate-core/src/db/labels.rs::a_label_restored_here_gets_its_sessions_back`

### Requirement: A peer's value this version doesn't know stops the sync
An item from another device with a kind, mode, category, signal or chart value this version doesn't know SHALL stop the sync with the local-database reason, and nothing of that pull SHALL be stored.

#### Scenario: An item of an unknown kind of value arrives
- **WHEN** a peer sends, together with a new label, a bell sound of category "chime", a preset of mode "breathwork", an interval bell of kind "every_breath" or signal "light", or a pattern drawn as "curve"
- **THEN** each such pull fails, and neither the item nor the label is stored
- **TEST** `meditate-core/src/db/events.rs::a_peers_unknown_value_stops_the_pull_and_stores_nothing`

### Requirement: A peer's pattern points stay between off and full
A vibration pattern point from another device below 0 or above 1 SHALL be stored as 0 or 1.

#### Scenario: A damaged pattern arrives
- **WHEN** a peer sends a pattern with the points -0.5, 0.4 and 1e300
- **THEN** it is stored with the points 0, 0.4 and 1, and a later edit here sends those three points
- **TEST** `meditate-core/src/db/vibration_patterns.rs::a_peers_points_out_of_range_are_clamped`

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
