## ADDED Requirements

### Requirement: Every Stats figure counts the same history
The goal, the streaks, the total, the insights, the heatmap and the chart SHALL be read together from one history, so a reload shows one moment of the log everywhere.

#### Scenario: Sessions today, earlier, and one dated tomorrow
- **WHEN** the log holds sessions today, on the two days before, a week earlier, and one dated tomorrow
- **THEN** the goal ring, today's heatmap cell and today's chart bar show the same minutes for today, the streaks count only days up to today, and the total and the session count include every session
- **TEST** `meditate-core/src/insights.rs::the_stats_page_counts_one_history_everywhere`

#### Scenario: A sync writes while Stats reads
- **WHEN** a sync commits a new session while the page is being read
- **THEN** the page shows the log either before or after that session, in every figure
- **TEST** `meditate-core/src/insights.rs::a_sync_writing_mid_read_lands_in_no_figure`

### Requirement: A Stats page that can't be read says so
When the log can't be read, both apps SHALL show "Stats can't be read" and keep what the page showed, instead of zeros.

#### Scenario: The log can't be read
- **WHEN** the sessions can't be read at a Stats reload or a chart period change
- **THEN** the read is an error, not an empty history
- **TEST** `meditate-core/src/insights.rs::an_unreadable_log_is_an_error_not_an_empty_page`

#### Scenario: The laptop's Stats page
- **WHEN** a Stats reload or a period change fails while Stats is on screen
- **THEN** the toast "Stats can't be read" shows, no figure is overwritten, and the period toggle goes back to the period the chart shows
- **TEST** `meditate-gtk/src/stats/imp.rs::a_failed_stats_read_says_so_and_keeps_the_page`

#### Scenario: The phone's Stats page
- **WHEN** a Stats refresh or a period change fails, or the database is not available, while Stats is on screen
- **THEN** the notice "Stats can't be read" shows once, without replacing an Undo offer, no figure is overwritten, and the period toggle goes back
- **TEST** `meditate-android/src/app.rs::a_failed_stats_read_says_so_and_keeps_the_page`

### Requirement: Chart labels show in full
Each label under the chart SHALL reach from its bar to the next labelled bar, so it shows in full at phone width.

#### Scenario: The 4-week chart
- **WHEN** the 4-week chart is shown
- **THEN** it has four labels, at bars 1, 8, 15 and 22, each reaching seven bars
- **TEST** `meditate-core/src/date_math.rs::each_chart_label_reaches_to_the_next_one`

#### Scenario: Seen on the phone
- **WHEN** the maintainer opens the 4-week, 3-month and year charts on a 360 px phone in German and Chinese
- **THEN** every date label shows in full, none ends in "…"
- **MANUAL** text width is only seen on the device

### Requirement: Long Stats values show in full on the phone
The goal line, the tile values and the per-label rows SHALL wrap instead of being cut.

#### Scenario: German at phone width
- **WHEN** the phone is in German with a total over 100 hours, a goal of 2 h 30 min and a long label name
- **THEN** "123 Std 45 Min", the goal line and the label name show in full, wrapping in their tile or row; the three tiles are equally tall
- **MANUAL** a layout check by eye on a 360 px phone, and the tiles on the Librem 5
