## ADDED Requirements

### Requirement: A recovered session's minutes match its Log card
The "Recovered N min session" notice SHALL count minutes as the Log card does: rounded to the nearest minute, at least 1.

#### Scenario: A 4 min 45 s session recovered after a crash
- **WHEN** the app starts after a crash and recovers a session of 4 min 45 s, or of 20 s
- **THEN** the notice says 5 min, or 1 min, the same as the session's Log card, in both apps
- **TEST** `meditate-core/src/format.rs::log_card_minutes_rounds_to_nearest_and_floors_at_one`
