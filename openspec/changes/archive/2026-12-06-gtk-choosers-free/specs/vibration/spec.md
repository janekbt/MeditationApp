## ADDED Requirements

### Requirement: Deleting a pattern stops its preview
On Linux, deleting a vibration pattern that is previewing SHALL stop the preview first and turn its button back to Play.

#### Scenario: Delete the pattern that vibrates
- **WHEN** pattern "a" previews in the pattern chooser and the user confirms deleting "a"
- **THEN** the vibration is cancelled before the delete and "a"'s button shows Play; with "b" previewing instead, "b" keeps going
- **TEST** `meditate-gtk/src/vibrations.rs::deleting_a_previewing_pattern_stops_it`
- **TEST** `meditate-gtk/src/vibrations.rs::a_pattern_preview_stops_before_its_delete`

#### Scenario: On the device
- **WHEN** a 10 s pattern previews on the Librem 5 and the user deletes it
- **THEN** the vibration stops at once
- **MANUAL** on the Librem 5: vibration can't run on the host
