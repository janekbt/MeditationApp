## MODIFIED Requirements

### Requirement: The label filter shows the label it filters by
The label filter SHALL show the label the Log is filtered by, with its current name, and picking an entry SHALL filter by exactly the label it names, in both apps.

#### Scenario: Coming back to the Log tab while filtered
- **WHEN** the Log is filtered to "Morning" and the user leaves and re-enters the tab
- **THEN** the filter shows "Morning", and picking "All labels" shows all sessions
- **TEST** `meditate-core/src/db/sessions.rs::the_log_filter_maps_dropdown_rows_to_labels`
- **TEST** `meditate-gtk/src/log/mod.rs::the_filter_shows_and_maps_the_labels_it_was_built_from`

#### Scenario: A label was renamed after the Log loaded
- **WHEN** "Zen" was renamed "Afternoon" and the user opens the filter and picks "Morning"
- **THEN** the list shows "Afternoon" (the rename marked the Log, which re-read the labels) and the Log filters by Morning
- **TEST** `meditate-gtk/src/log/mod.rs::the_filter_shows_and_maps_the_labels_it_was_built_from`

#### Scenario: A label arrives by sync while the phone's filter is open
- **WHEN** the filter sheet shows "Morning", "Zen", a sync adds "Alpha" (sorted first) and the user picks "Zen"
- **THEN** the Log filters by Zen, the label the picked row showed
- **TEST** `meditate-android/src/app.rs::the_filter_maps_a_pick_through_the_labels_it_shows`

#### Scenario: The filtered label was deleted
- **WHEN** the Log is filtered by a label that is deleted (here or on another device)
- **THEN** the next time the Log or the filter is built the filter is cleared and all sessions show, in both apps; a filter open on the laptop during the sync shows the new list
- **TEST** `meditate-core/src/db/sessions.rs::the_log_filter_maps_dropdown_rows_to_labels`
- **TEST** `meditate-gtk/src/log/mod.rs::a_deleted_filter_label_clears_the_filter`
- **TEST** `meditate-android/src/app.rs::label_changes_reach_the_edit_rows`
- **TEST** `meditate-android/src/app.rs::the_filter_maps_a_pick_through_the_labels_it_shows`

#### Scenario: The labels cannot be read
- **WHEN** the Log is filtered to "Zen" and reading the labels fails
- **THEN** the filter stays on Zen in both apps and the failure is logged (no message yet: #545)
- **TEST** `meditate-gtk/src/log/mod.rs::a_deleted_filter_label_clears_the_filter`
- **TEST** `meditate-android/src/app.rs::the_filter_maps_a_pick_through_the_labels_it_shows`

#### Scenario: Picking the label already filtered
- **WHEN** the Log is filtered to "Zen" and the user picks "Zen" again
- **THEN** the Log does not reload, in both apps; the phone's sheet closes, the laptop's popover stays open (as before)
- **TEST** `meditate-core/src/db/sessions.rs::the_log_filter_maps_dropdown_rows_to_labels`
- **TEST** `meditate-gtk/src/log/mod.rs::the_filter_shows_and_maps_the_labels_it_was_built_from`
- **TEST** `meditate-android/src/app.rs::the_filter_maps_a_pick_through_the_labels_it_shows`
