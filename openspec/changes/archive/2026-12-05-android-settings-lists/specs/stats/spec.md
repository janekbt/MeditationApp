## MODIFIED Requirements

### Requirement: A daily goal that fails to save says so
A failed save of the daily goal SHALL show "Save failed" in both apps; on the phone the shown goal springs back to the stored one.

#### Scenario: Goal changed during a sync
- **WHEN** the user changes the daily goal and the write fails
- **THEN** "Save failed" shows
- **TEST** `meditate-gtk/src/db/mod.rs::no_write_result_is_dropped`

#### Scenario: Goal changed on the phone
- **WHEN** the user changes the daily goal on the phone and the write fails or the database can't be reached
- **THEN** "Save failed" shows and Preferences shows the stored goal again; when the goal can't be read either, "Database unavailable" says so and the shown goal stays
- **TEST** `meditate-android/src/app.rs::a_failed_goal_save_says_so`
