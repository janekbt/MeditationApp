## ADDED Requirements

### Requirement: A preset's minutes and bells stay with their numbers
A preset row's subtitle SHALL keep each number on one line with the unit after it ("10 Min.", "3 Glocken"), in both apps; label and breath names stay as written.

#### Scenario: A 10-minute preset (laptop)
- **WHEN** a Timer preset of 10 minutes is shown
- **THEN** its subtitle reads "10 min" with a space that never breaks
- **TEST** `meditate-gtk/src/preset_subtitle.rs::a_preset_keeps_its_minutes_together`

#### Scenario: The same on the phone
- **WHEN** the phone shows a preset with minutes, a label and bells
- **THEN** minutes and bells keep their numbers, the label name is as the user wrote it
- **TEST** `meditate-android/src/app.rs::preset_subtitles_keep_numbers_with_their_units`
