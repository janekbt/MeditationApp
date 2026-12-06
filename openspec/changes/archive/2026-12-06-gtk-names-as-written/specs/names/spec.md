## ADDED Requirements
### Requirement: A name shows as written on Linux
Every Linux row that shows a name the user chose SHALL show it exactly as written, "&" and "<" included.

#### Scenario: Choosers with "&" and "<" in names
- **WHEN** a guided file, sound, label, vibration pattern and preset are named with "&" or "<", and a preset and an interval bell use such a label and sound
- **THEN** each chooser row shows the name, the preset row also its label name, and the interval bell row its sound name
- **TEST** `meditate-gtk/src/main.rs::every_chooser_shows_names_as_written`

#### Scenario: A bell's sound and pattern rows
- **WHEN** a bell's sound is "Rain & Thunder" and its pattern "Pulse <2>"
- **THEN** the bell's Sound and Pattern rows, in Setup and in Edit Bell, show both names
- **TEST** `meditate-gtk/src/timer/bell_rows.rs::bell_rows_show_names_as_written`

#### Scenario: Setup's Label row and starred presets
- **WHEN** the mode's label is "Work & Study" and a starred preset "Calm & Quiet" uses it
- **THEN** Setup's Label row shows "Work & Study", and the preset's row "Calm & Quiet" with "Work & Study" under it
- **TEST** `meditate-gtk/src/timer/imp.rs::each_mode_shows_its_own_setup`

#### Scenario: The Log dialog's Label row
- **WHEN** the label "Work & Study" is picked in the Log's Add Session dialog
- **THEN** the chooser closes inside the dialog and its Label row shows "Work & Study"
- **TEST** `meditate-gtk/src/log/mod.rs::the_log_dialog_shows_a_label_as_written`

#### Scenario: Stats' label totals
- **WHEN** sessions carry the label "Work & Study"
- **THEN** its row in Stats' label totals shows "Work & Study"
- **TEST** `meditate-gtk/src/stats/imp.rs::label_totals_show_names_as_written`
