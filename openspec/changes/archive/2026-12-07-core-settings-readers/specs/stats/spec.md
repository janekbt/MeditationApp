## ADDED Requirements

### Requirement: The daily goal stays within a day
Both apps SHALL keep the daily goal between 1 and 1440 minutes, whatever is saved or arrives from another device.

#### Scenario: A goal over a day from another device
- **WHEN** the stored daily goal is 5000 minutes (an older version or a peer)
- **THEN** it reads as 1440 minutes, and saving 2000 stores 1440
- **TEST** `meditate-core/src/goal.rs::a_goal_over_a_day_reads_and_saves_as_a_full_day`
