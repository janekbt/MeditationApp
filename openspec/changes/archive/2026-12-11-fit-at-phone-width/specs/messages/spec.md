## MODIFIED Requirements
### Requirement: Linux messages show in full on the page in view
Every message of the Linux app SHALL wrap instead of being cut, and SHALL appear on the page or dialog the user is looking at.

#### Scenario: A long failure message on a narrow window
- **WHEN** saving a session fails while the window is 360, 600 or 1000 px wide
- **THEN** "Couldn't save the session. Try saving again in a moment; if it keeps failing, free up storage." shows in full inside its bar, on as many lines as it needs, in English and every translation, also with Large Text
- **TEST** `meditate-gtk/src/i18n.rs::a_long_message_stays_inside_its_bar`

#### Scenario: A long name with no spaces, next to Undo
- **WHEN** the user deletes a pattern named "Testmusteraaaaaaaaaaaaaaaaaaaaaaaaaa" on a phone-wide window
- **THEN** the name breaks onto the next lines inside the message, the page keeps its width, and the Undo button shows in full, also with Large Text
- **TEST** `meditate-gtk/src/i18n.rs::a_long_message_stays_inside_its_bar`

#### Scenario: An import error while the sound chooser covers the main page
- **WHEN** the user picks a file larger than 10 MB in the bell sound chooser
- **THEN** "This sound is larger than 10 MB. Pick a shorter sound." shows on the chooser page
- **MANUAL** On the laptop, open Bells, then a sound, then Import, and pick a large file: the message appears on the chooser. The overlay a toast lands on is only visible in a running window.

#### Scenario: A message with no page of its own while a pushed page is open
- **WHEN** the user taps Refresh on the Local Folder page
- **THEN** "Folder refreshed" shows on the Local Folder page
- **MANUAL** On the laptop, open Guided, then Local Folder, and tap Refresh: the message appears on that page. Only a running window has a page in view.

#### Scenario: A message from Preferences
- **WHEN** saving the sync settings fails while Preferences is open
- **THEN** the message shows inside Preferences
- **MANUAL** On the laptop, open Preferences, then Sync, and save with an empty password: "Enter a password" appears inside the dialog.
