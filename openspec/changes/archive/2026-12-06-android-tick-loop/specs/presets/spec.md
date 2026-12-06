## ADDED Requirements

### Requirement: A widget tap that can't start says why
On the phone, a widget tap on a preset that can't start SHALL bring the app forward as it was, with any page or dialog left open, and say why: "This preset no longer exists" for one deleted on another device, "This preset can't be read" for one that can't be applied.

#### Scenario: The preset was deleted on the other device
- **WHEN** the user taps a widget row whose preset was deleted by a sync since the widget was drawn
- **THEN** the app opens as the user left it, with a dialog being filled in still open, "This preset no longer exists" shows and nothing starts
- **TEST** `meditate-android/src/app.rs::a_widget_tap_that_cannot_start_says_why`

#### Scenario: The preset can't be applied
- **WHEN** the tapped preset's settings can't be read, or the link names a Guided preset
- **THEN** "This preset can't be read" shows and nothing starts
- **TEST** `meditate-android/src/app.rs::a_widget_tap_that_cannot_start_says_why`

#### Scenario: The new text in every language
- **WHEN** the phone shows one of the nine languages
- **THEN** "This preset no longer exists" is in that language
- **TEST** `meditate-android/src/app.rs::the_widget_messages_are_translated`
