## MODIFIED Requirements
### Requirement: A session keeps what it started with
On both apps, a session SHALL save the mode, guided file, title and Local Folder play fixed at its Start, whatever the Setup page selects later, and only a Guided session carries a guided file.

#### Scenario: The Guided selection changes before Save
- **WHEN** a Guided session starts with file A, and the Guided selection becomes file B (a sync re-selects) before Save
- **THEN** the saved session names file A and its title, and counts A's Local Folder play
- **TEST** `meditate-android/src/app.rs::a_session_keeps_the_file_it_started_with`

#### Scenario: Only Guided carries a file
- **WHEN** a Timer or Box Breath session starts while a guided file is selected on the Guided tab
- **THEN** its record carries no guided file, on both apps
- **TEST** `meditate-core/src/session/started.rs::only_guided_carries_a_guided_file`

#### Scenario: The save and the crash backup come from the same Start
- **WHEN** a Guided session with file A starts at 08:00 and runs 7 minutes, on either app
- **THEN** the crash backup and the saved session both say 08:00, Guided, file A and its title; the backup 7 minutes so far, the saved session its final length
- **TEST** `meditate-core/src/session/started.rs::the_save_and_the_backup_come_from_the_start`

## ADDED Requirements
### Requirement: Save ends a session by its state
Both apps SHALL end a session on Save as core decides: in overtime with the planned length, after an end with the length already ended at, otherwise stopped with the meditation time so far.

#### Scenario: Save in each state
- **WHEN** Save is pressed on a 20-minute countdown running 7 minutes, paused at 7 minutes, 3 minutes into overtime, and already ended at 12 minutes
- **THEN** the lengths are 7, 7, 20 and 12 minutes, and the ended one rings nothing again
- **TEST** `meditate-core/src/session/mod.rs::save_ends_a_session_by_its_state`

### Requirement: A crash backup that fails is tried again
Both apps SHALL try a failed crash backup write or a failed Discard's clear again every 5 seconds until it lands, without a message, clearing before writing, and SHALL drop a pending write once its session is saved or discarded.

#### Scenario: A write fails once
- **WHEN** the backup write at Start, a heartbeat or the session's end fails because the database is busy, and it is free again 5 seconds later
- **THEN** the backup holds the session's time from then on, and nothing is said
- **TEST** `meditate-core/src/session/backup.rs::a_failed_write_is_tried_again_until_it_lands`

#### Scenario: A Discard's clear fails, then a new session starts
- **WHEN** clearing a discarded session's backup fails, and a new session starts before a retry landed
- **THEN** the discarded session is cleared first and never saved into the Log; the new session's backup is written
- **TEST** `meditate-core/src/session/backup.rs::a_failed_clear_goes_before_the_next_session`

#### Scenario: Saved before the retry
- **WHEN** a session's backup write failed and the session is then saved or discarded
- **THEN** no retry writes its backup back, so it is never saved a second time
- **TEST** `meditate-core/src/session/backup.rs::a_saved_session_is_not_written_back`

#### Scenario: Saved, then undone, before the retry
- **WHEN** the end's backup failed, Auto-Finish saved the session, and the user tapped Undo before the retry came due
- **THEN** the session stays gone: no retry writes its backup, and the next launch recovers nothing
- **TEST** `meditate-core/src/session/backup.rs::an_undone_save_is_not_brought_back`

#### Scenario: Retries wait their turn
- **WHEN** a write failed 2 seconds ago, then 5 seconds ago
- **THEN** nothing is tried at 2 seconds; at 5 seconds it is tried once
- **TEST** `meditate-core/src/session/backup.rs::a_retry_waits_five_seconds`

#### Scenario: On the laptop and the phone
- **WHEN** a second connection holds the database locked (`sqlite3` with `BEGIN EXCLUSIVE`) while a session runs, then the session is discarded with the lock held, and the lock is let go
- **THEN** no message shows; after the lock goes, the backup holds the time, and after the Discard it is gone
- **MANUAL** a real lock from a second process takes the busy timeout per attempt, too slow for the suite: checked on the laptop with a one-off widget test (2026-12-06: kept, landed after 5.7 s with 120 s, the Discard's clear landed after the lock went); the emulator image has no sqlite3, and the phone runs the same core

### Requirement: Closing the window never loses or doubles a session
On Linux, a window closed while Save writes SHALL close once Save is done, and stay open with the session when Save fails; a close otherwise keeps the backup of a running or ended session current.

#### Scenario: Save, then close at once
- **WHEN** Save is tapped and the window is closed while its write is in flight
- **THEN** the window closes when the write landed, the backup stays cleared and the next start saves nothing again; when the write fails, the window stays with "Couldn't save session" and the session to save
- **TEST** `meditate-gtk/src/timer/imp.rs::save_then_close_at_once`

#### Scenario: Close during or after a session
- **WHEN** the window is closed during a running session, or on an ended one whose backup failed
- **THEN** the backup keeps its time, so the next launch recovers it
- **TEST** `meditate-gtk/src/timer/imp.rs::closing_the_window_keeps_the_backup_current`

### Requirement: The running page's buttons rest while Save writes
On Linux, the running page's buttons, Discard among them, SHALL be greyed out while Save writes the session, so a session shown as discarded is never saved into the Log.

#### Scenario: Save waits on a busy database
- **WHEN** Save is tapped and its write waits on a busy database
- **THEN** Discard and the other buttons are greyed out; when the write lands the page closes, when it fails they answer again and the session is there to save or discard
- **TEST** `meditate-gtk/src/timer/imp.rs::save_then_close_at_once`
