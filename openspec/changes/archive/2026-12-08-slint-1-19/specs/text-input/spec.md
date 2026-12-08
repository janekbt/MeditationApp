## ADDED Requirements

### Requirement: The word being typed stays in the text
On Android, a word the keyboard is still composing SHALL show as normal text with the cursor where the user put it, and SHALL change only when the user types or picks a suggestion.

#### Scenario: Tapping into a field with text (GitHub #23)
- **WHEN** the user taps into the middle of a word in the session note or the sync server address, with Gboard's suggestions on, and waits
- **THEN** the word is not highlighted, does not flicker and does not change; the cursor stays where the tap put it
- **MANUAL** on the API 35 emulator with Gboard: the composing region exists only between the Android IME and the backend's Java helper.

### Requirement: Text handles work as on native fields
On Android, dragging a text handle SHALL show the system magnifier, a double tap SHALL select the word, and a tap on the cursor handle SHALL show the text menu.

#### Scenario: Dragging a selection handle
- **WHEN** the user selects a word in the session note and drags one of its handles
- **THEN** a magnifier shows the text under the finger above it, and goes away on lift
- **MANUAL** on the API 35 emulator: the magnifier is an Android widget.

#### Scenario: A double tap on a word
- **WHEN** the user double-taps a word in a text field
- **THEN** that word is selected with its handles and the text menu
- **MANUAL** on the API 35 emulator: touch click counting runs in the backend.

#### Scenario: A tap on the cursor handle
- **WHEN** the user taps into a field (the cursor handle shows) and then taps that handle
- **THEN** the text menu (Paste, Select all) shows next to it; a field with nothing to offer shows no menu
- **MANUAL** on the API 35 emulator.
