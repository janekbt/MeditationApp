## ADDED Requirements
### Requirement: The phone's Log day headers show in full
The Android Log's day header SHALL wrap its date and its caption instead of cutting them, and grow with them.

#### Scenario: A long date and caption
- **WHEN** a day header's date and "N sessions · time" together are wider than the phone
- **THEN** both show in full, wrapping onto more lines
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`

### Requirement: The phone's Log cards grow with a wrapping name
An Android Log card SHALL take its height from its content at its own width, so a wrapping file or label name never pushes the note out of the card.

#### Scenario: A guided card with a three-line file name
- **WHEN** a guided session's file name wraps to three lines on its card at 360 px
- **THEN** the card takes its height from its content at its width, so it grows and its note stays inside it
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`
