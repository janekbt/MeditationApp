## ADDED Requirements
### Requirement: A bell's Sound and Pattern rows open on a click, with no warning
On the laptop, a click on a bell's Sound or Pattern row SHALL open its chooser, and showing a bell block SHALL leave no libadwaita warning about a row placed outside a list (GNOME 51), in light and dark style alike.

#### Scenario: Setup's bells on GNOME 51 (laptop)
- **WHEN** the Bells page shows a bell block and the user clicks its Sound row
- **THEN** the sound chooser opens, and each Sound, Volume and Pattern row sits in a list of its own, on the card's colour
- **TEST** `meditate-gtk/src/timer/bell_rows.rs::a_bells_rows_sit_in_lists_inside_their_revealers`
