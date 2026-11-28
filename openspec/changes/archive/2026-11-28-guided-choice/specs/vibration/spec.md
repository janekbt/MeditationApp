## ADDED Requirements

### Requirement: A pattern preview stops when its page goes
On Linux, leaving the pattern chooser or the vibration editor (Back, Save, picking a pattern) SHALL stop its preview, as on the phone.

#### Scenario: Leave the chooser or the editor
- **WHEN** a pattern previews in the chooser or the editor (both use the one preview button) and the page is hidden, then hidden again
- **THEN** the pattern stops once and its button shows Play; the second hide stops nothing
- **TEST** `meditate-gtk/src/preview_button.rs::leaving_a_page_stops_its_preview`
- **TEST** `meditate-gtk/src/preview_button.rs::both_pattern_pages_stop_their_preview_when_left`

#### Scenario: On the device
- **WHEN** a 10 s pattern previews and the user taps Back
- **THEN** the vibration stops at once
- **MANUAL** on the Librem 5: vibration can't run on the host
