## ADDED Requirements

### Requirement: Both apps suggest the same export file name
Both apps SHALL suggest `meditate-backup-` followed by the local date and time of the export, as `YYYY-MM-DD_HHMMSS`, and `.csv` as the export file's name.

#### Scenario: An export at 14:20:30 on 7 December 2026
- **WHEN** an export starts at 2026-12-07 14:20:30 local time
- **THEN** the suggested name is `meditate-backup-2026-12-07_142030.csv`
- **TEST** `meditate-core/src/data_io.rs::the_export_file_is_named_after_its_moment`

#### Scenario: Android takes the name from core
- **WHEN** an export is started on Android
- **THEN** the file picker offers the core name
- **TEST** `meditate-android/src/app.rs::the_export_takes_its_name_from_core`

#### Scenario: Linux takes the name from core
- **WHEN** an export is started on Linux
- **THEN** the save dialog offers the core name
- **TEST** `meditate-gtk/src/preferences.rs::the_export_takes_its_name_from_core`
