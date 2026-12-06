## ADDED Requirements

### Requirement: A Log card shows two lines of its note
A Log card on the phone SHALL show at most two lines of its session's note, ending in "…" when the note is longer, as on Linux.

#### Scenario: A long note
- **WHEN** a session's note runs to five lines at the card's width
- **THEN** its card shows the first two lines with "…" at the end of the second
- **TEST** `meditate-android/src/app.rs::a_log_note_shows_two_lines`
