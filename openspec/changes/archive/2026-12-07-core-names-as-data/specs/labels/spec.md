## REMOVED Requirements
### Requirement: Same names settle the same way on every device
**Reason**: same names from a sync now stay as they are; nothing is suffixed.
**Migration**: "Labels of the same name from two devices both stay" below; the upgrade scenario replaces the healing of old pairs.

## ADDED Requirements
### Requirement: Labels of the same name from two devices both stay
When two devices create labels with the same name before they sync, every device SHALL keep both under that name, each with its own sessions.

#### Scenario: Two devices create "Walking" before their first sync
- **WHEN** a laptop and a phone each create "Walking", save a session with it, and then both sync
- **THEN** both devices show two labels "Walking", and each session keeps the label it was saved with
- **TEST** `meditate-core/src/db/events.rs::same_names_from_two_devices_all_stay`

#### Scenario: A database from the last release with a conflict name
- **WHEN** the app updates over a database from 26.11.1 that shows "Walking" and "Walking (conflict-...)", each with sessions
- **THEN** both labels show as "Walking", and every session keeps its label
- **TEST** `meditate-core/src/db/mod.rs::a_release_database_loses_its_conflict_names_and_keeps_its_sessions`

#### Scenario: An import names a label that two labels share
- **WHEN** two labels "Walking" exist and a backup is imported whose sessions use a label "walking" that matches neither by id
- **THEN** its sessions join the same one of the two on every device
- **TEST** `meditate-core/src/db/labels.rs::an_import_picks_the_same_of_two_same_named_labels`

#### Scenario: A backup's two labels of one name in either order
- **WHEN** this device has one of two labels "Walking" and a backup holding both is imported, the other one's sessions first
- **THEN** each session keeps its own label, and the other "Walking" is created
- **TEST** `meditate-core/src/db/labels.rs::an_import_keeps_a_files_same_named_labels_apart_in_any_order`

#### Scenario: A backup's pair beside a label of that name here
- **WHEN** this device has its own "Walking" and a backup holding two other labels "Walking" is imported
- **THEN** the backup's label with the smaller id joins the one here, and the other comes back on its own
- **TEST** `meditate-core/src/db/labels.rs::an_import_keeps_a_files_pair_apart_beside_a_local_namesake`

#### Scenario: A file label without an id
- **WHEN** a file names "Walking" once with the id of the "Walking" here and once without an id
- **THEN** both rows' sessions join that label
- **TEST** `meditate-core/src/db/labels.rs::an_import_without_an_id_joins_the_files_namesake`

#### Scenario: A file label without an id comes first
- **WHEN** a backup names "walking" without an id on its first row and "Walking" with an id later, and is restored on a fresh device
- **THEN** both rows' sessions land on one label that keeps the file's id
- **TEST** `meditate-core/src/db/labels.rs::an_import_without_an_id_first_still_keeps_the_files_id`

#### Scenario: An import after a label was renamed here
- **WHEN** a backup's "Walking" was deleted here and its "Walk" was renamed to "Walking", and the backup is imported
- **THEN** the sessions of the backup's "Walking" join the renamed label, with no new label
- **TEST** `meditate-core/src/db/labels.rs::an_import_joins_a_label_renamed_to_its_name`

#### Scenario: A backup from 26.11 with a conflict name
- **WHEN** a backup made by 26.11 holds "Walking" and "Walking (conflict-...)", each with sessions, and is restored on a fresh device
- **THEN** both come back as "Walking", each with its own sessions, and the other devices receive the plain name
- **TEST** `meditate-core/src/db/labels.rs::a_backups_conflict_name_comes_back_plain`

#### Scenario: A backup with two labels of one name
- **WHEN** a backup holding two labels "Walking", each with sessions, is restored on a fresh device
- **THEN** both labels come back, each with its own sessions
- **TEST** `meditate-core/src/data_io.rs::a_backup_with_two_same_named_labels_restores_both`

## MODIFIED Requirements
### Requirement: Both apps offer to merge a duplicate label
After a sync that leaves two labels with the same name, each app SHALL ask once whether to merge the duplicate into the other label or keep both.

#### Scenario: The desktop app asks after a sync
- **WHEN** a sync on the desktop leaves two labels "Walking" and no other dialog is open
- **THEN** it asks "Duplicate Label", "Two labels are named 'Walking'. One was created independently on another device." with the count of sessions to move, Merge, Keep Both, and closing to decide later
- **TEST** `meditate-gtk/src/labels.rs::a_sync_asks_about_a_duplicate_label_like_the_phone`

#### Scenario: Every device calls the same label the duplicate
- **WHEN** two labels share a name, in other letter case too
- **THEN** the one created with the larger id is the duplicate and is merged into the other, on every device
- **TEST** `meditate-core/src/db/labels.rs::the_duplicate_of_a_same_named_pair_is_the_same_on_every_device`

#### Scenario: Three labels with one name
- **WHEN** three labels are named "Walking"
- **THEN** the app asks about two duplicates, one after the other, each to be merged into the same third label
- **TEST** `meditate-core/src/db/labels.rs::three_same_named_labels_give_two_questions`

#### Scenario: Keep Both is not asked again
- **WHEN** the user answered Keep Both
- **THEN** that pair is not asked about again on this device
- **TEST** `meditate-core/src/db/labels.rs::dismissed_conflict_stops_appearing`

#### Scenario: A pair kept before the update
- **WHEN** the user answered Keep Both before the update, while the duplicate still carried "(conflict-...)"
- **THEN** that pair is not asked about after the update
- **TEST** `meditate-core/src/db/mod.rs::a_release_database_loses_its_conflict_names_and_keeps_its_sessions`

#### Scenario: Names that differ beyond letter case of A to Z
- **WHEN** one device holds labels "Übung" and "übung", which naming allows
- **THEN** no Duplicate Label question appears
- **TEST** `meditate-core/src/db/labels.rs::names_that_differ_beyond_ascii_case_are_no_conflict`

### Requirement: A merge leaves nothing on the merged-away label
Merging a label into another SHALL move its sessions, every mode's default label, every preset that uses it and any open selection to the kept label.

#### Scenario: A mode's default label is merged away
- **WHEN** the Timer's default label is merged into another
- **THEN** the Timer's default becomes the kept label, and new sessions save with it
- **TEST** `meditate-core/src/db/labels.rs::a_merge_moves_a_modes_default_label_to_the_kept_one`

#### Scenario: The phone merges while the session editor has it selected
- **WHEN** the phone merges a label that Setup, the session editor or a Log filter is using
- **THEN** they switch to the kept label, and Save works
- **TEST** `meditate-android/src/app.rs::a_merge_cleans_up_like_a_delete`

#### Scenario: A preset uses the merged-away label
- **WHEN** a preset pinned to the duplicate of two labels "Walk" exists and the duplicate is merged into the other, then the preset is applied and a session saved
- **THEN** the session is saved with the kept "Walk", on this device and on a device that syncs after the merge
- **TEST** `meditate-core/src/db/labels.rs::a_merge_moves_presets_to_the_kept_label`
