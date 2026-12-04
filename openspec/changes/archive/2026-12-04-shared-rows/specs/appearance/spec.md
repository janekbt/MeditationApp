## ADDED Requirements
### Requirement: Create and import rows look the same in every Android list
Every Android row that creates or imports a new item SHALL show its text in the normal text colour with a dimmed plus symbol on the right, as the Linux app does, and without a "…".

#### Scenario: The six create and import rows
- **WHEN** the interval bells, labels, sound chooser, pattern chooser, preset chooser in Save mode or Manage Imports list is opened
- **THEN** its first row reads "Create interval bell", "Create new label", "Create pattern", "Import sound", "Create new preset" or "Create new guided file" in the normal colour, with the plus symbol on the right and no "…"
- **TEST** `meditate-android/src/app.rs::every_create_row_is_one_row`

### Requirement: A greyed-out switch row dims its text
An Android row with a title and a switch that can't be used SHALL dim its title and subtitle as a greyed-out Duration row does and show the switch in its disabled look.

#### Scenario: The End Bell in Stopwatch mode and a bell that can't ring
- **WHEN** Stopwatch is on and Setup shows the End Bell header, or the Interval Bells list shows a bell that can't ring in this session
- **THEN** its title and subtitle are drawn at the disabled opacity, the switch in its disabled colours (not dimmed twice) and it takes no tap; an interval bell's row still opens its editor and its Delete still works
- **TEST** `meditate-android/src/app.rs::one_switch_header`

### Requirement: Revealed rows open to their full height
A row that slides open under a switch or a choice on Android SHALL open to the height of what it holds, so a title that wraps is never cut at the bottom.

#### Scenario: The bell volume in German with a large font
- **WHEN** a bell's Type includes sound and its Volume row slides open with a title that wraps
- **THEN** the Volume title, the Stop pill and the slider show in full
- **TEST** `meditate-android/src/app.rs::every_reveal_is_measured`

### Requirement: Every icon button carries a name for a screen reader
Every Android button that shows only an icon, every star, switch and accent swatch, and every row a tap picks SHALL carry a name and a default action, ready for a screen reader once Slint's Android backend passes them on.

#### Scenario: The names a screen reader would read
- **WHEN** a screen reader reaches a star, an edit, rename, delete or play button in a list, Add, Filter or Menu in the app bar, or an accent colour in Preferences
- **THEN** the element's name is the action ("Star", "Unstar", "Edit", "Rename", "Delete", "Play", "Stop", "Add Session", "Filter Sessions", "Main Menu", the colour's name)
- **TEST** `meditate-android/src/app.rs::every_icon_button_has_a_name`

#### Scenario: A row a tap picks
- **WHEN** a screen reader reaches a sound, pattern or label in a chooser, a starred preset or file in Setup, a preset in Save Preset or an interval bell
- **THEN** the row is a button named by its title, says whether it is the picked one, and its default action does what a tap does
- **TEST** `meditate-android/src/app.rs::reorderable_lists_share_one_row`

### Requirement: A row that slides shut lets go of its field
When a number row on Android slides shut while its field is being typed in, it SHALL let go of the field, so the keyboard stops writing into a row nobody can see.

#### Scenario: Jitter closes while typing
- **WHEN** the interval-bell editor's Jitter number is being typed in and the Kind changes to one without Jitter
- **THEN** the Jitter row slides shut and the field loses its focus, keeping the number it had or the clamped number typed
- **TEST** `meditate-android/src/app.rs::every_reveal_is_measured`

### Requirement: Android texts show no ellipsis
No Android text SHALL contain the "…" character, which the phone's font lacks; progress texts read without it ("Converting 40%", "Testing", "Syncing with Nextcloud").

#### Scenario: Every translated text
- **WHEN** any text of the app is shown in any of the nine languages
- **THEN** none of them contains "…"
- **TEST** `meditate-android/src/app.rs::every_create_row_is_one_row`
