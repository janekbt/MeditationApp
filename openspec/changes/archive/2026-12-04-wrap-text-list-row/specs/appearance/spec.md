## ADDED Requirements
### Requirement: The phone's list rows grow with their text
An Android list row of 64 px that holds wrapping text SHALL grow with it, so a name or translation that wraps never gets cut by its row. The fixed 64 px rows whose texts don't wrap (Cues, the pattern editor's Name, the sound Test, the accent swatches) keep their height.

#### Scenario: A row whose text wraps
- **WHEN** a list row's name, subtitle or title wraps to more lines at 360 px (a switch row, a preset, a starred file, an interval bell, a Local Folder entry)
- **THEN** the row grows to show every line with 8 px above and below; a row whose text fits stays 64 px
- **TEST** `meditate-android/src/app.rs::every_growing_row_is_a_list_row`
