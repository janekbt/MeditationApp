## ADDED Requirements

### Requirement: A guided preview plays like a bell preview
On Linux a guided file's preview SHALL play through the same preview slot as a bell's: after the Bluetooth wake-up lead-in when that is on, and turning the button of the preview it replaces back to Play.

#### Scenario: One preview path for both
- **WHEN** a guided file is previewed
- **THEN** it starts the way a bell preview starts, and the preview it replaces is told it stopped
- **TEST** `meditate-gtk/src/sound.rs::every_preview_plays_through_one_slot`

#### Scenario: On Bluetooth headphones
- **WHEN** the lead-in is on, the output is Bluetooth, and the user previews a guided file after previewing a bell sound
- **THEN** the guided file starts in full after the lead-in, and the bell row's button shows Play
- **MANUAL** on Linux with Bluetooth headphones: audio output can't be checked on the host
