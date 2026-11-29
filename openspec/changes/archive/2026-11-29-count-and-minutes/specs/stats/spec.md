## MODIFIED Requirements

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
