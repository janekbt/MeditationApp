## ADDED Requirements
### Requirement: The phone's Guided rows show their text in full
The Android Guided Setup's current-file row and the empty Starred Files row SHALL wrap their text and grow with it instead of cutting it.

#### Scenario: No file starred, at phone width
- **WHEN** Guided has no starred file on a 360 px phone, in English and in German
- **THEN** the hint "Tap Open File then Import File, or star a file in Manage Imports" shows in full on two or more lines, and the row is at least as tall as before
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`

#### Scenario: A long file name
- **WHEN** the current guided file has a name longer than the row
- **THEN** the name wraps and shows in full, the row grows, nothing ends in "…"
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`

### Requirement: The phone's file rows grow with a wrapping name
The Android Starred Files rows and the Local Folder page's folder and file rows SHALL grow with their wrapping text instead of cutting it at 64 px.

#### Scenario: A long starred file name in Russian
- **WHEN** a starred file has a name that wraps to three lines at 360 px
- **THEN** its row grows and every line shows; a row whose text fits stays 64 px
- **TEST** `meditate-android/src/app.rs::long_names_wrap_and_rows_grow`

#### Scenario: A long Local Folder entry in Russian
- **WHEN** a Local Folder file or the folder line wraps to three lines at 360 px
- **THEN** its row grows and every line shows; a row whose text fits stays 64 px
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`
