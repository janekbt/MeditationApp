## ADDED Requirements

### Requirement: A session whose settings can't be read doesn't start
When the settings a session starts with (bells, preparation, end bell, cues, Auto-Finish) can't be read, both apps SHALL start nothing and say "Settings can't be read, the session didn't start".

#### Scenario: The settings can't be read at Start
- **WHEN** Start is tapped while the settings can't be read
- **THEN** reading them is an error, not a session without its interval bells
- **TEST** `meditate-core/src/session/settings.rs::unreadable_settings_are_an_error_not_a_session_without_bells`

#### Scenario: Laptop, Start while the settings can't be read
- **WHEN** on the laptop Start is pressed while the settings can't be read
- **THEN** no session runs, the Setup page stays, and "Settings can't be read, the session didn't start" shows
- **TEST** `meditate-gtk/src/timer/imp.rs::a_start_with_unreadable_settings_starts_nothing`

#### Scenario: Phone, Start while the settings can't be read
- **WHEN** on the phone Start is tapped while the settings can't be read
- **THEN** no session runs and "Settings can't be read, the session didn't start" shows
- **TEST** `meditate-android/src/app.rs::a_start_with_unreadable_settings_starts_nothing`
