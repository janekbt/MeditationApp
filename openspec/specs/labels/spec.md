# Labels

## Purpose
Labels name the kind of practice a session was. The user creates,
renames, merges and deletes them in a chooser; they sync between
devices and show on sessions in the Log, in Log filters and in Stats.

## Requirements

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

### Requirement: A deleted label never blocks saving a session
Saving a session whose selected label was deleted meanwhile SHALL save it without a label.

#### Scenario: The label is deleted while a session runs or is edited
- **WHEN** a session's label is deleted, here or by a sync, while that session runs with it as the Setup label or the Log editor has it selected, and the user saves
- **THEN** the session is saved without a label, with no error
- **TEST** `meditate-core/src/db/sessions.rs::a_session_on_a_deleted_label_saves_without_it`

#### Scenario: The desktop shows the deleted label as gone
- **WHEN** the user comes back from the chooser after deleting the selected label
- **THEN** the label row shows "(none, pick one)" instead of the old name
- **TEST** `meditate-gtk/src/labels.rs::label_rows_reread_their_label_when_shown_again`

### Requirement: A label renamed elsewhere while deleted here keeps its sessions
When a delete on one device and a later rename on another meet, the label SHALL come back with all its sessions.

#### Scenario: Laptop deletes, phone renames later
- **WHEN** the laptop deletes "Yoga" and the phone, after it, renames "Yoga", and both sync
- **THEN** both devices have the renamed label, and its sessions still carry it
- **TEST** `meditate-core/src/db/labels.rs::a_label_renamed_elsewhere_while_deleted_here_keeps_its_sessions`

### Requirement: Renaming to the same name changes nothing
Confirming a rename without changing the name SHALL write nothing and send nothing to other devices.

#### Scenario: Enter on the unchanged name
- **WHEN** the phone renamed "Yoga" to "Zen" and the laptop, before syncing, confirms its rename dialog on "Yoga" unchanged
- **THEN** after both sync, both show "Zen"
- **TEST** `meditate-core/src/db/labels.rs::renaming_a_label_to_its_own_name_writes_nothing`

### Requirement: Label changes show everywhere at once
Creating, renaming or deleting a label SHALL update the Log, its filters and Stats right away, without waiting for a sync.

#### Scenario: Rename on the desktop without sync set up
- **WHEN** the user renames "Yoga" to "Zen" on the desktop with no sync configured
- **THEN** the Log chips, the Log filter and Stats show "Zen" the next time they are shown
- **MANUAL** on the laptop with sync off: rename a label in the chooser, open the Log and Stats (GTK views can't run in host tests; the text test that stood here only counted calls in the source)

### Requirement: A label delete that fails says so
A failed label delete on the laptop SHALL show "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." and leave the label in place.

#### Scenario: Delete during a sync
- **WHEN** the user confirms deleting a label and the write fails
- **THEN** "Couldn't delete. Try again in a moment; if it keeps failing, free up storage." shows and the label is still listed
- **TEST** `meditate-gtk/src/db/mod.rs::no_write_result_is_dropped`

### Requirement: A renamed label shows its new name on the phone's chips and widget
After a label is renamed, merged or deleted on the phone, the preset chips and the home-screen widget SHALL show the current label names.

#### Scenario: "Yoga" renamed to "Zen"
- **WHEN** a preset uses label "Yoga" and the user renames the label to "Zen"
- **THEN** the preset chip and the widget subtitle read "Zen"
- **TEST** `meditate-android/src/app.rs::label_and_sound_renames_reach_widget_and_bell_list`

### Requirement: A "Keep both" that fails says so
When "Keep both" on a duplicate label can't be saved, each app SHALL show "Couldn't save. Try again in a moment; if it keeps failing, free up storage." and close the dialog; the duplicate is asked about again at the next check, not at once.

#### Scenario: The database is locked
- **WHEN** the user taps Keep both and the write fails, or the database can't be reached
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows and the same dialog does not open again right away
- **TEST** `meditate-android/src/app.rs::a_failed_keep_both_says_so`

#### Scenario: The laptop during a locked sync
- **WHEN** the user clicks Keep Both on the laptop and the write fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows and the same dialog does not open again right away
- **TEST** `meditate-gtk/src/labels.rs::a_failed_keep_both_says_so`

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

### Requirement: The delete dialog names the presets that lose the label
The "Delete Label?" dialog SHALL say in one sentence how many sessions lose the label and, only when there are any, how many presets with the label switched on lose it too, in both apps.

#### Scenario: A label used by sessions and presets
- **WHEN** "Walking" tags 12 sessions and 3 presets with the label on use it, and the user deletes it
- **THEN** the dialog reads "12 sessions and 3 presets will lose the label."
- **TEST** `meditate-gtk/src/labels.rs::the_delete_body_names_presets_only_when_there_are_some`

#### Scenario: Which presets count
- **WHEN** one preset uses "Walking" with the label on, one with the label switched off, and one older preset has the label on with none picked
- **THEN** "Walking" counts one preset, and the mode's default label counts the older one
- **TEST** `meditate-core/src/labels.rs::a_label_delete_counts_the_presets_that_lose_it`

#### Scenario: No preset uses the label
- **WHEN** "Walking" tags 12 sessions and no preset with the label on uses it
- **THEN** the dialog reads "12 sessions will lose the label." with no presets part
- **TEST** `meditate-gtk/src/labels.rs::the_delete_body_names_presets_only_when_there_are_some`

#### Scenario: No session uses the label, but presets do
- **WHEN** "Walking" tags no session and 3 presets with the label on use it
- **THEN** the dialog reads "3 presets will lose the label."
- **TEST** `meditate-gtk/src/labels.rs::the_delete_body_names_presets_only_when_there_are_some`

#### Scenario: The same on the phone
- **WHEN** the phone shows the dialog for the label above
- **THEN** it builds the same sentence from the same counts
- **TEST** `meditate-android/src/app.rs::the_delete_body_names_presets_only_when_there_are_some`

#### Scenario: The counts can't be read
- **WHEN** reading the counts fails as the dialog opens
- **THEN** no dialog opens and the app says the data can't be read, instead of showing 0
- **TEST** `meditate-gtk/src/labels.rs::an_unreadable_delete_count_opens_no_dialog`
