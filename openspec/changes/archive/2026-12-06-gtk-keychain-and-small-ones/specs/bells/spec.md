## ADDED Requirements
### Requirement: A bell file without an extension is converted on Linux too
The Linux app SHALL store a bell sound file without an extension converted to OGG, as the phone does.

#### Scenario: An m4a bell named without an extension
- **WHEN** the user imports an AAC file named "bowl" as a bell sound
- **THEN** it is stored as `<uuid>.ogg` with type `audio/ogg` in the sounds folder
- **TEST** `meditate-gtk/src/sounds.rs::a_bell_file_without_an_extension_is_converted`
