## ADDED Requirements

### Requirement: The phone's Log builds only the rows on screen
The Android Log SHALL show its day headers, cards and Load more as one row list that builds only the rows on screen, change rows in place on a render, and read its label and guided-file names when the Log reloads, not on every render.

#### Scenario: Load more after scrolling
- **WHEN** 15 sessions are shown and the user taps Load more
- **THEN** the next rows are added after the loaded ones and the rows already there stay as they were
- **TEST** `meditate-android/src/app.rs::put_rows_changes_a_list_in_place`
- **TEST** `meditate-android/src/app.rs::the_log_is_one_virtualized_row_list`

#### Scenario: A delete and its Undo
- **WHEN** a card is deleted and then brought back with Undo
- **THEN** the card leaves and returns without the Log reading labels or guided names again
- **TEST** `meditate-android/src/app.rs::the_log_reads_its_names_on_reload_only`

#### Scenario: A label or guided file renamed while the Log is loaded
- **WHEN** a label or a guided file is renamed here or by a sync
- **THEN** every card shows the new name: a label change reloads the Log, a guided change re-reads the names
- **TEST** `meditate-android/src/app.rs::the_log_reads_its_names_on_reload_only`

#### Scenario: The names cannot be read on a reload
- **WHEN** the Log reloads and reading the label or guided names fails
- **THEN** the cards keep the names the last read gave and the failure is logged (no message yet: #545)
- **TEST** `meditate-android/src/app.rs::log_names_keep_the_last_on_a_failed_read`
- **TEST** `meditate-android/src/app.rs::the_log_reads_its_names_on_reload_only`
