## ADDED Requirements
### Requirement: The phone's preset subtitle shows in full
The Android Setup preset list SHALL wrap a preset's subtitle (timing, label, bells) instead of cutting it.

#### Scenario: A long label in Russian
- **WHEN** the phone is in Russian and a preset's subtitle, with a long label name, is wider than its row at 360 px
- **THEN** the subtitle wraps onto more lines instead of being cut
- **TEST** `meditate-android/src/app.rs::the_guided_rows_and_log_headers_wrap`
