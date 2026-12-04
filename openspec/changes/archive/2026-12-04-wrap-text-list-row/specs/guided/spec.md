## ADDED Requirements
### Requirement: The phone's Manage Imports subtitle shows in full
The Android Manage Imports list SHALL wrap a file's subtitle (where it comes from, its length, how often it was played) instead of letting it push the row's buttons out.

#### Scenario: A long subtitle in Russian
- **WHEN** the phone is in Russian and a file's subtitle in Manage Imports is wider than its row at 360 px
- **THEN** the subtitle wraps onto more lines; the preview, rename and delete buttons stay in view
- **TEST** `meditate-android/src/app.rs::long_names_wrap_and_rows_grow`
