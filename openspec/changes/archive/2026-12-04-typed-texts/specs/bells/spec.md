## ADDED Requirements
### Requirement: An interval bell's title is one sentence translators can reorder
A recurring bell's title with a jitter, a step or both SHALL be one translated sentence per case, reading in English "Every 120 s ±1 min, +5 s" (Android: "+/-"), in all nine languages of both apps.

#### Scenario: A bell with jitter and step in English
- **WHEN** a recurring bell rings every 120 s with 1 min jitter and a 5 s step
- **THEN** its title on Linux reads "Every 120 s ±1 min, +5 s"
- **TEST** `meditate-gtk/src/bells.rs::bell_title_names_time_jitter_and_step_with_their_units`

#### Scenario: The sentences are translated on Linux
- **WHEN** the Linux app runs in any of the nine languages
- **THEN** the three title sentences are translated in it
- **TEST** `meditate-gtk/src/i18n.rs::every_language_translates_every_text`

#### Scenario: The sentences are translated on the phone
- **WHEN** the phone runs in any of the nine languages
- **THEN** the three title sentences are translated in it
- **TEST** `meditate-android/src/app.rs::ui_text_is_translated_whole`
