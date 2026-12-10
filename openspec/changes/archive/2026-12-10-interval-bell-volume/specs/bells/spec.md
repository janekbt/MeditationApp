## ADDED Requirements

### Requirement: Interval bell rows show the volume
Each row in the Interval Bells list SHALL show its bell's volume after the sound name, so bells that differ only in volume can be told apart.

#### Scenario: A bell ringing "My Chime" at 80% (laptop)
- **WHEN** the Interval Bells list shows a bell ringing "My Chime" at 80%
- **THEN** its row reads "My Chime · 80%" under the title
- **TEST** `meditate-gtk/src/bells.rs::bell_pages_reread_names_when_shown`

#### Scenario: The same on the phone
- **WHEN** the Interval Bells list is shown on the phone
- **THEN** each row reads the sound name, " · " and the volume in percent
- **TEST** `meditate-android/src/app.rs::interval_bell_rows_name_their_volume`

### Requirement: A number in an interval bell row stays with what follows it
In the Interval Bells list, a number in a row's title or its volume SHALL stay on one line with the unit after it ("120 Sek.", "120. minucie", "80 %"), in every language of both apps; a language that puts the unit first ("minuto 5") is outside this.

#### Scenario: A German title and volume at phone width
- **WHEN** a row reads "Alle 120 Sek. +/-1 Min., +5 Sek." and "… · 80 %", and the line has to wrap
- **THEN** it wraps between words, never between a number and its unit
- **TEST** `meditate-core/src/format.rs::a_number_keeps_its_unit_on_one_line`

#### Scenario: A title with a jitter and a step (laptop)
- **WHEN** a bell rings every 120 s with 1 min jitter and a 5 s step
- **THEN** its title keeps "120 s", "1 min" and "5 s" each on one line
- **TEST** `meditate-gtk/src/bells.rs::bell_title_names_time_jitter_and_step_with_their_units`

#### Scenario: A sound name with a number keeps its own breaks (laptop)
- **WHEN** the sound "Our Chime 2" rings at 80%
- **THEN** the row reads "Our Chime 2 · 80%", the name as the user wrote it; only the volume is kept together
- **TEST** `meditate-gtk/src/bells.rs::bell_pages_reread_names_when_shown`

#### Scenario: The same on the phone
- **WHEN** the phone shows the Interval Bells list
- **THEN** its titles and lines keep each number with what follows
- **TEST** `meditate-android/src/app.rs::interval_bell_rows_name_their_volume`
