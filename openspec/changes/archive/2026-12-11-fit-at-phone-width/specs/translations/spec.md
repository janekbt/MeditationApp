## ADDED Requirements
### Requirement: Fixed Linux slots show their whole text at phone width
The Linux mode switch and the editor titles beside Cancel and Save SHALL show their whole text at a 360 px window in each of the nine languages and English.

#### Scenario: The mode switch in Polish, Dutch and German
- **WHEN** the window is 360 px wide and the app is in any of the ten languages
- **THEN** Timer, Guided and Box Breath each show their whole text in equally wide fields, a text that needs it on two lines, the others vertically centred beside it, also with Large Text
- **TEST** `meditate-gtk/src/i18n.rs::the_mode_switch_fits_a_phone_in_every_language`

#### Scenario: Editing a session or a pattern in Russian at phone width
- **WHEN** the window is 360 px wide and the Edit Session, Add Session, Edit pattern or New pattern editor opens, in any of the ten languages
- **THEN** its title shows in full between Cancel and Save, on two lines if it needs them, with no window close button beside Save, also with Large Text
- **TEST** `meditate-gtk/src/i18n.rs::editor_titles_fit_a_phone_in_every_language`
