## MODIFIED Requirements

### Requirement: A Log delete that fails brings the session back
When deleting sessions fails after the Undo time, the Log SHALL show "Delete failed" and keep every one of them, in the Log and in Stats; the deletes waiting together land in one write, all or none.

#### Scenario: The delete fails on the laptop
- **WHEN** the user deletes a session, the Undo time runs out and the write fails
- **THEN** "Delete failed" shows and the Log reloads with the session in it
- **TEST** `meditate-gtk/src/log/mod.rs::a_failed_delete_brings_the_card_back`

#### Scenario: The delete fails on the phone
- **WHEN** the user deletes a session, the Undo message goes away and the write fails
- **THEN** the row stays in the Log and "Delete failed" shows after the Undo message is gone
- **TEST** `meditate-android/src/app.rs::a_failed_log_delete_keeps_its_row`

#### Scenario: Three deletes wait together
- **WHEN** three sessions are deleted within the Undo time and the write of the second fails
- **THEN** none of the three is deleted and no tombstone is written; without a failure all three go with one tombstone each, and an id no longer there is skipped
- **TEST** `meditate-core/src/db/sessions.rs::pending_log_deletes_land_in_one_write`

## ADDED Requirements

### Requirement: Saving a session keeps the Log's loaded pages
Saving the Log's edit or add dialog SHALL keep as many sessions loaded as before (at least a page), in both apps, unless a label changed in the dialog's chooser (then the Log reloads); on the laptop only the cards of changed sessions are built again, and a failed save says "Save failed" in the dialog, which stays open.

#### Scenario: An edit after two Load mores
- **WHEN** 45 sessions are loaded and one note is edited and saved
- **THEN** 45 sessions stay loaded with Load more as before, and on the laptop the other 44 cards are the same widgets
- **TEST** `meditate-gtk/src/log/mod.rs::a_save_keeps_the_loaded_log`
- **TEST** `meditate-android/src/app.rs::saving_or_undoing_a_session_refreshes_the_streak`

#### Scenario: An edit with every session loaded
- **WHEN** all 16 sessions are loaded (Load more hidden) and one is edited and saved, or a Log of exactly 15 sessions opens
- **THEN** Load more stays hidden; it shows only while older sessions remain, in both apps
- **TEST** `meditate-core/src/db/sessions.rs::load_more_shows_only_while_older_sessions_remain`
- **TEST** `meditate-android/src/app.rs::the_log_keeps_load_more_while_older_sessions_remain`
- **TEST** `meditate-gtk/src/log/mod.rs::a_save_keeps_the_loaded_log`

#### Scenario: The re-read after a save fails on the laptop
- **WHEN** the save lands but reading the Log back fails
- **THEN** the dirty mark stays, so the Log reads again when the dialog closes (a failed read is an empty page, as before: #545)
- **TEST** `meditate-gtk/src/log/mod.rs::a_save_keeps_the_loaded_log`

#### Scenario: A label renamed in the dialog's chooser
- **WHEN** a label is renamed in the chooser and the dialog is saved and closed
- **THEN** the Log reloads, so every card shows the new name
- **TEST** `meditate-gtk/src/log/mod.rs::a_save_keeps_the_loaded_log`

#### Scenario: The save fails on the laptop
- **WHEN** the write of the dialog fails
- **THEN** "Save failed" shows in the dialog and it stays open with the edits
- **TEST** `meditate-gtk/src/application.rs::log_edit_keeps_failed_saves_and_long_sessions`

#### Scenario: Seen on the laptop and the phone
- **WHEN** the maintainer loads two more pages, scrolls down and edits a note
- **THEN** the list keeps its pages and stays near where it was
- **MANUAL** scroll position on a real screen
