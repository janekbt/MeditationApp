## ADDED Requirements

### Requirement: A widget row starts the preset it shows
On the phone, a tap on a widget row SHALL start the preset or file that row shows, also after starred rows were reordered or unstarred.

#### Scenario: Reordering starred presets with the widget on the home screen
- **WHEN** the user stars A, B and C, then moves C to the top and unstars A, and taps the widget's first row
- **THEN** the row shows C and C starts
- **MANUAL** on the emulator with the widget on the home screen; the launcher exists only on a device
