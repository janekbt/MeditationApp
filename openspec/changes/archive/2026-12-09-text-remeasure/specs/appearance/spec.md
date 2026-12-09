## ADDED Requirements

### Requirement: A text that changes after the start shows at its new size
On Android, a text whose content changes after the app has started SHALL be measured again, so the layout around it grows or shrinks to fit it.

#### Scenario: The Diagnostics page shows the whole log
- **WHEN** the user opens Preferences, then Diagnostics, with a log of several hundred lines
- **THEN** every line of the log shows, and the page scrolls to its last line
- **MANUAL** on the API 35 emulator: the bug needs a GPU renderer clearing its cache when the surface appears; the host's test backend draws in software and never clears it.

#### Scenario: Pause and Resume keep their words whole
- **WHEN** a Timer session with interval bells runs until the bell counter shows, then the user taps Pause
- **THEN** the labels read "Pause" and "Resume" on one line each, never broken inside the word, in English and German
- **MANUAL** on the API 35 emulator, as above.
