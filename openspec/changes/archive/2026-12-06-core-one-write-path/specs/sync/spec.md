## ADDED Requirements

### Requirement: A save that changes nothing doesn't wait for a sync
A save that changes nothing SHALL finish without waiting for another connection's write, so it never fails with "Save failed" while a sync writes.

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
