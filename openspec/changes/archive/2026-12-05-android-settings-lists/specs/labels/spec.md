## ADDED Requirements

### Requirement: A "Keep both" that fails says so
When "Keep both" on a duplicate label can't be saved, each app SHALL show "Save failed" and close the dialog; the duplicate is asked about again at the next check, not at once.

#### Scenario: The database is locked
- **WHEN** the user taps Keep both and the write fails, or the database can't be reached
- **THEN** "Save failed" shows and the same dialog does not open again right away
- **TEST** `meditate-android/src/app.rs::a_failed_keep_both_says_so`

#### Scenario: The laptop during a locked sync
- **WHEN** the user clicks Keep Both on the laptop and the write fails
- **THEN** "Save failed" shows and the same dialog does not open again right away
- **TEST** `meditate-gtk/src/labels.rs::a_failed_keep_both_says_so`
