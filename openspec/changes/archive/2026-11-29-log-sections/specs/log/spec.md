## MODIFIED Requirements

### Requirement: The day caption counts what the cards show
The caption above a day SHALL equal the sum of the minutes its cards show, also after a delete.

#### Scenario: Deleting a session with odd seconds
- **WHEN** a day holds a 10:20 and a 5:00 session (caption "15m") and the 10:20 one is deleted
- **THEN** the caption reads "5m"
- **TEST** `meditate-core/src/format.rs::a_log_day_totals_what_its_cards_show`
- **TEST** `meditate-core/src/format.rs::a_hidden_session_leaves_its_log_day`

### Requirement: A delete waiting for Undo survives a Log rebuild
A session deleted within the Undo time SHALL stay hidden when the Log rebuilds, leave its day's caption at once, come back on Undo, and be counted once when the delete goes through.

#### Scenario: A sync or another save rebuilds the Log during Undo
- **WHEN** session A is deleted and the Log rebuilds before the toast times out
- **THEN** A stays hidden, Undo brings it back, and without Undo the caption and Load more drop it once
- **TEST** `meditate-core/src/format.rs::a_hidden_session_leaves_its_log_day`
- **TEST** `meditate-gtk/src/log/mod.rs::the_log_captions_come_from_core_days`

#### Scenario: The caption during the Undo time
- **WHEN** a day holds a 10 min and a 5 min session, the 10 min one is deleted, and on another day the only session is deleted
- **THEN** until the toast ends the first day reads "1 session · 5m" and the other day shows no header (with nothing left to show, the empty state); Undo brings both back, in both apps
- **TEST** `meditate-core/src/format.rs::a_hidden_session_leaves_its_log_day`
- **TEST** `meditate-android/src/app.rs::log_hides_a_session_waiting_for_undo`
- **TEST** `meditate-gtk/src/log/mod.rs::the_log_captions_come_from_core_days`

#### Scenario: Every loaded card deleted, older sessions left
- **WHEN** the Log has loaded its first 15 sessions, more are older, and all 15 are deleted
- **THEN** the list stays with Load more, during the Undo time and after it, and "No sessions" shows only when none is left, in both apps
- **TEST** `meditate-gtk/src/log/mod.rs::the_log_captions_come_from_core_days`
- **TEST** `meditate-android/src/app.rs::the_log_keeps_load_more_while_older_sessions_remain`

#### Scenario: Seen on the laptop
- **WHEN** the maintainer deletes a session and saves another edit within 5 s
- **THEN** the deleted card stays away, the toast says "1 session deleted", and the caption is right afterwards
- **MANUAL** timing between a toast and a rebuild on a real screen

## ADDED Requirements

### Requirement: The Log reads the names of deleted guided files only where a session needs them
The guided-name lookup SHALL hold the last name of a file no longer in the library only when a session played it.

#### Scenario: Two deleted library files, one of them played
- **WHEN** two library files are renamed and deleted, and a session played only the first
- **THEN** the lookup holds the first file's last name and nothing for the second
- **TEST** `meditate-core/src/db/guided_files.rs::guided_file_names_keep_a_deleted_files_last_name`
