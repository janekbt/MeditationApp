# Stats

## Purpose
Stats sums up the user's practice: today's goal progress, the streak,
the heatmap and the charts, counted by calendar day in local time.

## Requirements

### Requirement: Stats follows the calendar day while the app stays open
Stats SHALL show the new day as today within a few seconds of midnight, or of waking the device after midnight, without the user leaving the page.

#### Scenario: The day changes while the app stays open
- **WHEN** the app was opened yesterday and the clock passes midnight
- **THEN** the shared day watch reports a new day once, and not again on the same day
- **TEST** `meditate-core/src/time.rs::a_new_day_is_reported_once`

#### Scenario: The laptop wakes up the next morning on the Stats page
- **WHEN** the laptop was suspended overnight with Stats on screen and wakes up
- **THEN** the window poll asks the day watch and reloads Stats and the Log on a new day
- **TEST** `meditate-gtk/src/window/imp.rs::the_window_poll_reloads_both_pages_on_a_new_day`

#### Scenario: The phone comes back to the app the next morning
- **WHEN** the app stayed in memory overnight on Stats and is opened again
- **THEN** the tick loop asks the day watch and reloads Stats and the Log on a new day
- **TEST** `meditate-android/src/app.rs::the_tick_loop_reloads_both_pages_on_a_new_day`

#### Scenario: Seen on both devices
- **WHEN** the maintainer leaves both apps open on Stats over midnight (or sets the clock forward)
- **THEN** "today" and the heatmap's today move to the new day within a few seconds
- **MANUAL** needs a real clock change and a screen

### Requirement: A daily goal that fails to save says so
A failed save of the daily goal SHALL show "Couldn't save. Try again in a moment; if it keeps failing, free up storage." in both apps; on the phone the shown goal springs back to the stored one.

#### Scenario: Goal changed during a sync
- **WHEN** the user changes the daily goal and the write fails
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows
- **TEST** `meditate-gtk/src/db/mod.rs::no_write_result_is_dropped`

#### Scenario: Goal changed on the phone
- **WHEN** the user changes the daily goal on the phone and the write fails or the database can't be reached
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." shows and Preferences shows the stored goal again; when the goal can't be read either, "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." says so and the shown goal stays
- **TEST** `meditate-android/src/app.rs::a_failed_goal_save_says_so`

### Requirement: Minutes on Stats round to the nearest minute, like the Log
Every Stats figure that turns seconds into minutes SHALL round to the nearest minute, as the Log does.

#### Scenario: A 19:30 session against a 20 min goal
- **WHEN** today has one session of 19 min 30 s and the daily goal is 20 min
- **THEN** the goal ring reads 20 min and shows the goal as reached
- **TEST** `meditate-core/src/goal.rs::a_session_of_19_min_30_reaches_a_20_min_goal`

#### Scenario: A 40 second day in the heatmap
- **WHEN** a past day holds only a 40 s session and the goal is 20 min
- **THEN** its heatmap cell is coloured at the lowest level, not left empty
- **TEST** `meditate-core/src/contrib.rs::a_40_second_day_colours_its_heatmap_cell`

#### Scenario: Short totals in tiles, rows and on the chart axis
- **WHEN** a total of 40 s, 29 s, 0 s or 59 min 30 s is shown
- **THEN** 40 s reads 1m, 29 s reads 0m in a tile, a row and on the axis alike, 0 s reads as the dash, and 59 min 30 s reads 1h
- **TEST** `meditate-core/src/format.rs::stats_totals_round_to_the_nearest_minute`

#### Scenario: A screen reader on a heatmap day
- **WHEN** a screen reader reads a past heatmap day on the laptop, with no practice, 12 min, or past the goal
- **THEN** it reads the date and the day's minutes ("0 minutes", "12 minutes", "goal exceeded, 30 minutes"), never "no sessions"
- **TEST** `meditate-gtk/src/stats/imp.rs::a_heatmap_day_reads_its_minutes_even_at_zero`

### Requirement: The week card compares like with like
The week card SHALL compare the same days of both weeks and count today only once today has practice.

#### Scenario: The first morning of the week, nothing yet today
- **WHEN** it is the first day of the week, today has no session, and the same day last week had 30 min
- **THEN** no week card shows
- **TEST** `meditate-core/src/insights.rs::the_week_card_waits_on_the_first_morning_of_the_week`

#### Scenario: Midweek, nothing yet today
- **WHEN** it is the third day of the week and today has no session
- **THEN** the card compares the first two days of this week with the first two of last week
- **TEST** `meditate-core/src/date_math.rs::week_over_week_leaves_out_today_until_it_has_practice`

#### Scenario: Midweek after a session today
- **WHEN** it is the third day of the week and today has a session
- **THEN** the card compares the first three days of both weeks, today included
- **TEST** `meditate-core/src/date_math.rs::week_over_week_counts_today_once_it_has_practice`

### Requirement: The year chart shows twelve calendar months
The year chart SHALL show one bar per calendar month, from the same month last year plus one through the current month, in both apps.

#### Scenario: Seen on 2026-10-09
- **WHEN** the year chart is shown on 2026-10-09
- **THEN** it has 12 bars, November 2025 to October 2026, each the sum of its month, empty months as zero
- **TEST** `meditate-core/src/date_math.rs::the_year_chart_has_twelve_calendar_months`

#### Scenario: The shorter periods are unchanged
- **WHEN** the week chart is shown
- **THEN** it has 7 daily bars ending today, empty days as zero
- **TEST** `meditate-core/src/date_math.rs::the_week_chart_has_seven_days_ending_today`

#### Scenario: Seen on both devices
- **WHEN** the maintainer opens the year chart in both apps
- **THEN** both show 12 bars with one letter per month, in Chinese the month's number, and no repeated month
- **MANUAL** the bars and their labels are drawn by each app

### Requirement: The best streak counts no future days
The best streak SHALL count only days up to today.

#### Scenario: A session dated tomorrow after a 5-day run
- **WHEN** the last 5 days through today each have a session and one more is dated tomorrow
- **THEN** the best streak is 5
- **TEST** `meditate-core/src/db/sessions.rs::best_streak_ignores_days_after_today`

### Requirement: The best streak tile says it is the best streak
The Stats tile with the best streak SHALL be captioned "Best streak", in full in every language at phone width.

#### Scenario: The tile in every language
- **WHEN** the maintainer opens Stats on a 360 px wide phone in each of the ten languages, and on the laptop
- **THEN** the tile reads "Best streak" or its translation in full, on one or two lines
- **MANUAL** a layout check by eye; the caption wraps instead of clipping

### Requirement: The longest session names its year when it is from an earlier year
The longest-session insight SHALL show the year of its date when the session is from an earlier calendar year, and no year otherwise.

#### Scenario: A longest session from last year
- **WHEN** the longest session started on 3 March 2025 and today is 22 October 2026, or it started on 3 March 2026
- **THEN** the first date carries its year and the second does not
- **TEST** `meditate-core/src/format.rs::the_longest_session_names_its_year_only_from_an_earlier_year`

#### Scenario: Seen in both apps
- **WHEN** the maintainer's longest session is from an earlier year
- **THEN** the insight on Linux and on the phone shows the date with its year
- **MANUAL** the insight text is rendered by each app

### Requirement: The daily goal can be as small as one minute
Both apps SHALL accept any whole daily goal from 1 to 1440 minutes.

#### Scenario: A one-minute goal is saved and read back
- **WHEN** the daily goal is set to 1 minute
- **THEN** it is allowed, kept after a restart, and reached by a one-minute session
- **TEST** `meditate-core/src/goal.rs::a_one_minute_goal_is_allowed_and_kept`

#### Scenario: Setting one minute on the laptop
- **WHEN** the goal in Preferences is lowered with the minus button on Linux
- **THEN** it counts down by 1 to 1 and stops there; the Stats ring reads against 1 min
- **MANUAL** Janek on the laptop: the spin row only works in a running app

#### Scenario: Setting one minute on the phone
- **WHEN** the Daily Goal dialog on Android is stepped down with − or a 0 is typed
- **THEN** − stops at 1; a typed 0 becomes 1, as Linux's spin row clamps it; Set stores 1
- **MANUAL** Janek on the FP5: the dialog only runs on the device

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
When the log can't be read, both apps SHALL show "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." and keep what the page showed, instead of zeros.

#### Scenario: The log can't be read
- **WHEN** the sessions can't be read at a Stats reload or a chart period change
- **THEN** the read is an error, not an empty history
- **TEST** `meditate-core/src/insights.rs::an_unreadable_log_is_an_error_not_an_empty_page`

#### Scenario: The laptop's Stats page
- **WHEN** a Stats reload or a period change fails while Stats is on screen
- **THEN** the toast "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." shows, no figure is overwritten, and the period toggle goes back to the period the chart shows
- **TEST** `meditate-gtk/src/stats/imp.rs::a_failed_stats_read_says_so_and_keeps_the_page`

#### Scenario: The phone's Stats page
- **WHEN** a Stats refresh or a period change fails, or the database is not available, while Stats is on screen
- **THEN** the notice "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." shows once, without replacing an Undo offer, no figure is overwritten, and the period toggle goes back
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

### Requirement: The streak card says the same in both apps
The streak card SHALL say "new record" for a streak of more than one day that reaches the best streak, "best was N" when the best streak is longer, and "keep going" for a one-day streak, in both apps.

#### Scenario: A five-day streak that is the best
- **WHEN** the current streak is 5 days and the best streak is 5 days
- **THEN** the card says 5 days, new record
- **TEST** `meditate-core/src/insights.rs::the_streak_card_names_record_best_or_keep_going`

#### Scenario: A one-day streak after a longer best
- **WHEN** the current streak is 1 day and the best streak is 7 days
- **THEN** the card says 1 day, best was 7
- **TEST** `meditate-core/src/insights.rs::the_streak_card_names_record_best_or_keep_going`

#### Scenario: The very first day
- **WHEN** the current streak and the best streak are both 1 day
- **THEN** the card says 1 day, keep going
- **TEST** `meditate-core/src/insights.rs::the_streak_card_names_record_best_or_keep_going`

### Requirement: A trend goes up or down the same way in text and arrow
A week or 30-day trend card SHALL count practice that stayed the same or grew as up and less practice as down, for its wording and the phone's arrow alike.

#### Scenario: The same practice as last week
- **WHEN** this week's practice equals last week's
- **THEN** the card says 0% up, with an up arrow on the phone
- **TEST** `meditate-core/src/insights.rs::a_trend_of_zero_counts_as_up`

#### Scenario: Less practice than last week
- **WHEN** this week's practice is 12% below last week's
- **THEN** the card says 12% down, with a down arrow on the phone
- **TEST** `meditate-core/src/insights.rs::a_trend_of_zero_counts_as_up`

### Requirement: Stats tiles group large numbers and show a dash for none
The session count tile SHALL group its digits with the language's separator in both apps, and the session count and best streak tiles SHALL show "–" when there is nothing to count.

#### Scenario: 2875 sessions in German
- **WHEN** the app is in German and 2875 sessions are logged
- **THEN** the sessions tile shows 2.875, on Linux as on the phone
- **TEST** `meditate-core/src/format.rs::digits_group_by_the_given_separator`

#### Scenario: No streak yet
- **WHEN** no session is logged
- **THEN** the best streak and the sessions tiles show "–"
- **TEST** `meditate-core/src/format.rs::an_empty_tile_shows_a_dash`

### Requirement: The daily goal stays within a day
Both apps SHALL keep the daily goal between 1 and 1440 minutes, whatever is saved or arrives from another device.

#### Scenario: A goal over a day from another device
- **WHEN** the stored daily goal is 5000 minutes (an older version or a peer)
- **THEN** it reads as 1440 minutes, and saving 2000 stores 1440
- **TEST** `meditate-core/src/goal.rs::a_goal_over_a_day_reads_and_saves_as_a_full_day`
