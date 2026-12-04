## ADDED Requirements
### Requirement: A long word breaks instead of pushing a row's buttons out
Every wrapping text on the phone SHALL break a word wider than its space, except side-by-side buttons and the Stats tiles, which share a row with equal neighbours, show only translated words or numbers and keep their words whole.

#### Scenario: A name without spaces
- **WHEN** a file, folder, preset, label, sound or pattern name, a subtitle or a Log card line holds a word wider than its row at 360 px
- **THEN** the word breaks onto more lines and the row's buttons (the star, a switch, the trash) stay in view
- **TEST** `meditate-android/src/app.rs::every_wrapping_text_can_break_a_word`

#### Scenario: Stats tiles and side-by-side buttons in a long language
- **WHEN** the three Stats tiles or two buttons side by side together need a little more than the row at 360 px
- **THEN** the longer one wraps at a space; the short ones ("Sitzungen", "Speichern") stay whole
- **TEST** `meditate-android/src/app.rs::every_wrapping_text_can_break_a_word`
