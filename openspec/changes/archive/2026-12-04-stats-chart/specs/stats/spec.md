## ADDED Requirements

### Requirement: The phone's chart redraws without reading the database again
The Android Stats chart SHALL switch between Bars and Line and follow a size change from the data it shows, reading the database only for a new period or a Stats refresh, and SHALL change the heatmap's cells in place on a refresh.

#### Scenario: Bars and Line switched
- **WHEN** the user switches the chart between Bars and Line
- **THEN** the other renderer shows the same data and nothing is read from the database
- **TEST** `meditate-android/src/app.rs::the_chart_redraws_from_what_it_shows`

#### Scenario: The phone is rotated on Stats
- **WHEN** the plot's width changes
- **THEN** the line and area stretch to the new width without Rust building them again
- **TEST** `meditate-android/src/app.rs::chart_paths_fill_a_fixed_viewbox`
- **TEST** `meditate-android/src/app.rs::the_chart_redraws_from_what_it_shows`

#### Scenario: Stats refreshed
- **WHEN** Stats refreshes (a session saved, a sync, the midnight tick)
- **THEN** the 91 heatmap cells are changed in place in one flat list, not rebuilt
- **TEST** `meditate-android/src/app.rs::the_heatmap_is_one_list_changed_in_place`
