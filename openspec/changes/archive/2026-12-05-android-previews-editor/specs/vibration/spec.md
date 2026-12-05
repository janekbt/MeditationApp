## ADDED Requirements
### Requirement: One pattern preview at a time on the phone
On the phone, starting a pattern preview in the pattern chooser or the vibration editor SHALL stop the other one's preview and show Play on its button.

#### Scenario: The editor previews while a chooser row plays
- **WHEN** a pattern previews in the pattern chooser, the user opens the vibration editor and taps its Preview
- **THEN** only the editor's pattern vibrates, and the chooser's row shows Play again at once
- **TEST** `meditate-android/src/app.rs::previews_on_one_output_stop_each_other`
