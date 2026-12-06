## ADDED Requirements

### Requirement: Deleting a guided file stops its preview
On Linux, deleting a guided file that is previewing SHALL stop the preview first and turn its button back to Play, as the phone does.

#### Scenario: Linux, delete the file that plays
- **WHEN** guided file "a" previews in Manage Imports and the user confirms deleting "a"
- **THEN** the preview stops before the delete and "a"'s button shows Play; with "b" previewing instead, "b" keeps playing
- **TEST** `meditate-gtk/src/guided.rs::deleting_a_previewing_guided_file_stops_it`
- **TEST** `meditate-gtk/src/guided.rs::a_guided_preview_stops_before_its_delete`
