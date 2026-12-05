## ADDED Requirements

### Requirement: Back on Android closes the page opened last, the way its own button does
On Android, the phone's Back SHALL close the page that opened last, by that page's own back or Cancel, and a session started from the widget SHALL close every open page.

#### Scenario: A chooser opened from Edit Session
- **WHEN** Edit Session is open, the label chooser is opened from it, and Back is pressed twice
- **THEN** the first Back closes the label chooser and Edit Session stays with its edits, the second closes Edit Session as Cancel does
- **TEST** `meditate-android/src/app.rs::back_closes_the_page_opened_last`

#### Scenario: Back during a preview in the vibration editor
- **WHEN** a pattern preview plays in the vibration editor and Back is pressed
- **THEN** the preview stops and the editor closes as with Cancel, the pattern chooser under it stays open
- **TEST** `meditate-android/src/app.rs::back_runs_each_pages_own_close`

#### Scenario: A widget start while pages are open
- **WHEN** the Bells page, Interval Bells and the interval-bell editor are open and a session starts from the widget
- **THEN** every page is closed and the running screen is not covered
- **TEST** `meditate-android/src/app.rs::a_widget_start_closes_every_open_page`

#### Scenario: A new page
- **WHEN** a page is added to the app
- **THEN** it cannot be left out of Back or of the widget start's close (the build fails until its close is named)
- **TEST** `meditate-android/src/app.rs::back_runs_each_pages_own_close`

### Requirement: A closed page lets go of its field
On Android, closing a page SHALL take the focus from any field on it, so no cursor, keyboard or cut/copy/paste bar stays behind.

#### Scenario: Back while typing a note in Edit Session
- **WHEN** the note in Edit Session is being typed in, its cut/copy/paste bar is open, and Back is pressed
- **THEN** the page slides out and the bar, the cursor handle and the keyboard go with it
- **TEST** `meditate-android/src/app.rs::every_page_close_lets_go_of_focus`

### Requirement: A closed page costs nothing to draw
On Android, a page that is fully closed SHALL not be drawn, while one that is sliding in or out SHALL be.

#### Scenario: A session runs with every page closed
- **WHEN** a session runs and no page is open
- **THEN** none of the closed pages is drawn on a frame; a page sliding in shows from its first frame
- **TEST** `meditate-android/src/app.rs::closed_pages_are_not_drawn`

### Requirement: Full-screen pages slide over the app bars
On Android, Edit Session and the running screen SHALL slide in over the app and navigation bars and out from over them, without the bars vanishing or appearing at once.

#### Scenario: Opening and saving Edit Session
- **WHEN** a session in the Log is opened for editing and then saved
- **THEN** the page slides over the bars, and on Save the bars are uncovered as it slides out, never painted over it
- **TEST** `meditate-android/src/app.rs::full_screen_pages_cover_the_bars`

#### Scenario: Starting and stopping a session
- **WHEN** a session starts from Setup and is stopped
- **THEN** the running screen slides over the bars and back out from over them
- **MANUAL** on the emulator (MCP build): screenshots during the 300 ms slide; motion needs a running app
