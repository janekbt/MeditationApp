# Appearance

## Purpose
How the Android app and its home-screen widget look: which Material 3
colour role each kind of element takes, so every accent and the
system colours reach every element the same way.

## Requirements

### Requirement: Android elements take their colours from Material 3 roles
Every element of the Android app SHALL take its colour from a Material 3 colour role or a state layer over one; only the black running screen, the white wand on the System circle (which shows the system primary) and the transparent chart and heatmap fills are exempt.

#### Scenario: Rows inside an expanded group
- **WHEN** the user expands a group such as Label, Bells or Preparation Time, in light and in dark mode
- **THEN** the rows inside sit on the container-low colour, a step apart from the card around them, and a pressed row shifts toward the text colour by the on-surface state layer
- **MANUAL** screenshots on the API 35 emulator, light and dark, with Blue and Rose: colours need a render.

#### Scenario: A selected segment or preset
- **WHEN** a segment of a toggle (such as s / min) or a preset in the list is selected
- **THEN** its text has the on-secondary-container colour on the secondary-container fill
- **MANUAL** screenshot on the API 35 emulator with Rose: colours need a render.

#### Scenario: Pressing a button and the Play/Stop pill
- **WHEN** the user presses a filled or outlined wrap button, or the Play/Stop pill of a bell sound
- **THEN** the button shows a Material state layer, the pill's text is in the accent colour and it fills lightly with the accent while pressed
- **MANUAL** press and hold on the API 35 emulator: a pressed state needs a device.

#### Scenario: A dialog, a sheet or the snackbar opens
- **WHEN** a dialog or the Log filter sheet opens, or a snackbar shows
- **THEN** the screen behind dims by the scrim colour at 32 %, and the snackbar's shadow uses the shadow colour
- **MANUAL** screenshot on the API 35 emulator: colours need a render.

#### Scenario: The page behind the cards
- **WHEN** the Timer page shows with Rose, or with System on Android 14+
- **THEN** the space between the cards is the surface colour of that scheme, not a fixed light grey
- **TEST** `meditate-android/src/app.rs::the_window_background_is_the_surface_role`

#### Scenario: A later edit brings back a colour outside the roles
- **WHEN** the layout file contains a darkened, brightened or faded colour, or any fixed colour outside the running screen
- **THEN** the build's tests fail
- **TEST** `meditate-android/src/app.rs::the_layout_uses_only_material_roles`

### Requirement: The widget follows the system colours
On Android 12 and later, the home-screen widget SHALL take its background, text, row colours and the background of its app image from the system colours, light and dark; below Android 12 it SHALL keep its slate colours and the blue app image.

#### Scenario: The widget on Android 12 or later
- **WHEN** the widget is on the home screen of a phone with Android 12+ and the user switches dark mode or sets a wallpaper with other colours
- **THEN** the widget's background, text and preset rows take the new system colours, and the app image's background turns into a gradient of the new system colour with the white lotus on it
- **MANUAL** on the FP5: the widget host and wallpaper colours need a phone.

#### Scenario: The widget below Android 12
- **WHEN** the widget is on a phone with Android 8 to 11
- **THEN** it looks as before, in slate with the blue app image
- **MANUAL** on the API 30 emulator: the widget host needs a device.

#### Scenario: The app image's colours come from the system on 12+ and stay blue below
- **WHEN** the app is built
- **THEN** the app image's gradient reads its two colours from the colour list, blue in the base list and the system accent in the Android 12 list
- **TEST** `meditate-android/src/app.rs::the_widget_app_image_takes_the_system_accent`

### Requirement: System bar symbols stay readable in both themes
The navigation bar and status bar symbols SHALL be dark over a light page and light over a dark or black page, also after the theme changes while the app is open.

#### Scenario: Three-button navigation in the light theme
- **WHEN** the phone is in light mode with three-button navigation and Meditate is opened
- **THEN** the back, home and recent buttons and the status bar clock and battery are dark on the light page
- **MANUAL** on the FP5: Android draws the system bars, so only a phone shows them.

#### Scenario: Three-button navigation in the dark theme
- **WHEN** the phone is in dark mode with three-button navigation and Meditate is opened
- **THEN** the buttons and the status bar symbols are light, as before
- **MANUAL** on the FP5: Android draws the system bars, so only a phone shows them.

#### Scenario: The theme changes while Meditate is open
- **WHEN** Meditate is open and the user switches the phone from dark to light mode in the quick settings, and back
- **THEN** each time the bar symbols switch with the page, without restarting the app
- **MANUAL** on the FP5: Android draws the system bars, so only a phone shows them.

#### Scenario: A session runs in the light theme
- **WHEN** the phone is in light mode with "Black Session Screen" on, and a session is started, then stopped and the session saved; then the same with the switch off
- **THEN** on the black session screen the bar symbols are light, and back on the timer page they are dark again; with the switch off they stay dark throughout
- **MANUAL** on the FP5: Android draws the system bars, so only a phone shows them.

### Requirement: The session screen uses the dark colours in both themes
While "Black Session Screen" is on, the black session screen SHALL draw its buttons, the Box Breath square and the note field in the dark scheme's colours, whatever the light or dark mode; while it is off, the session screen SHALL use the current theme's colours.

#### Scenario: Discard during a session in light mode
- **WHEN** the phone is in light mode, the switch is on and a Timer session runs
- **THEN** Pause is a light accent fill with dark text, and Discard has light red text and a red outline on the black screen
- **MANUAL** on the FP5: colours on the phone screen need a person to judge.

#### Scenario: The rule cannot quietly come back
- **WHEN** someone gives the session screen, its buttons or its note field a dark-scheme colour that does not depend on the switch, or a theme colour that ignores it
- **THEN** the build's tests fail
- **TEST** `meditate-android/src/app.rs::the_session_screen_takes_the_dark_roles`

#### Scenario: Box Breath in light mode
- **WHEN** the phone is in light mode, the switch is on and a Box Breath session runs
- **THEN** the square, its progress and the dot ring are in the light accent of the dark scheme, as in dark mode
- **MANUAL** on the FP5: colours on the phone screen need a person to judge.

#### Scenario: The note field after a pause in light mode
- **WHEN** the phone is in light mode, the switch is on and a paused or finished session shows the note field
- **THEN** the field is a dark box with light text, as in dark mode, while the note field on the Edit Session page stays light
- **MANUAL** on the FP5: colours on the phone screen need a person to judge.

#### Scenario: The switch off in light mode on the phone
- **WHEN** the phone is in light mode, the switch is off, and a Timer session and then a Box Breath session run
- **THEN** the page is light with dark text, Pause and the square in the light theme's accent, the note field light, and the system bar symbols dark
- **MANUAL** on the FP5: colours and system bars need a person to judge.

#### Scenario: The switch off on Linux
- **WHEN** the switch is off and a session starts on Linux; then it is on and the next session starts
- **THEN** the first session page is not black; the second one is
- **TEST** `meditate-gtk/src/window/mod.rs::the_session_page_is_black_only_while_set`

### Requirement: Actions that throw data away are red
Buttons that discard a session or delete data SHALL be drawn in the error colour, on the session screen and in their confirm dialogs.

#### Scenario: Discard on the session screen
- **WHEN** a session runs, in light or dark mode
- **THEN** Discard is a flat pill with red text on a faint red tint, as on the laptop, and Pause stays in the accent colour
- **MANUAL** on the FP5: colours on the phone screen need a person to judge.

#### Scenario: A delete dialog
- **WHEN** the user deletes a label, preset, sound, vibration pattern or bell, all sessions, discards a session with a note, or is asked to wipe local data after a sync problem
- **THEN** the dialog's Delete, Discard or Wipe button is red and Cancel stays in the accent colour
- **MANUAL** on the FP5: colours on the phone screen need a person to judge.

#### Scenario: A new destructive dialog cannot stay accent-coloured
- **WHEN** someone adds a confirm dialog whose button says Delete, Delete All, Discard or Wipe Local Data without marking it destructive, or the recovery dialog's Wipe Local loses its red, or the red is dropped from the buttons
- **THEN** the build's tests fail
- **TEST** `meditate-android/src/app.rs::destructive_buttons_are_red`

### Requirement: The lotus shows its petals apart on every colour
On the phone, the lotus in the app symbol, the themed app symbol, the widget, the media control and the status bar SHALL part its petals with gaps that show the colour behind it, not with lines of a fixed colour.

#### Scenario: The themed app symbol
- **WHEN** "Themed icons" is switched on in the phone's wallpaper and style settings (Android 13+)
- **THEN** the Meditate symbol shows the lotus in the system colour with its five petals visibly apart, not as one blob
- **MANUAL** on the FP5: the launcher draws the themed symbol, so only a phone shows it.

#### Scenario: The app symbol and the media control on a non-blue colour
- **WHEN** the plain app symbol is on the home screen, and a session runs with the accent set to Rose
- **THEN** the app symbol looks as before with the blue between the petals, and the media control shows rose, not blue, between the petals, as sharp as before, and the small lotus in the status bar shows its petals apart
- **MANUAL** on the FP5: the launcher, the media control and the status bar need a phone.

#### Scenario: A later edit brings back fixed-colour lines
- **WHEN** the lotus drawing contains a coloured stroke on a petal, or a line drawn over the petals
- **THEN** the build's tests fail
- **TEST** `meditate-android/src/app.rs::the_lotus_parts_its_petals_with_gaps`

### Requirement: Every Android dialog has the same frame
On Android, every dialog SHALL show one card of one width over a dimmed window, with a title that wraps instead of being cut.

#### Scenario: A long title in a narrow window
- **WHEN** any dialog opens (filter, Custom Time, Preparation Time, a name dialog, Daily Goal, a confirm dialog, Recovery, Sync status, Label conflict) and its title is longer than one line
- **THEN** the title wraps onto a second line; every card is as wide as the others, and a tap outside the card closes it as before (Cancel or Close; Label conflict: decide later; never while a file is converting)
- **TEST** `meditate-android/src/app.rs::every_dialog_has_one_frame`

#### Scenario: On the FP5 in German
- **WHEN** Filter, Custom Time, Preparation Time, Daily Goal and Delete Preset are opened with the phone in German
- **THEN** all five cards have the same width, every title shows in full, and the buttons look as before
- **MANUAL** layout and fonts exist only on a device

### Requirement: A long word breaks instead of pushing a row's buttons out
Every wrapping text on the phone SHALL break a word wider than its space, except side-by-side buttons and the Stats tiles, which share a row with equal neighbours, show only translated words or numbers and keep their words whole.

#### Scenario: A name without spaces
- **WHEN** a file, folder, preset, label, sound or pattern name, a subtitle or a Log card line holds a word wider than its row at 360 px
- **THEN** the word breaks onto more lines and the row's buttons (the star, a switch, the trash) stay in view
- **TEST** `meditate-android/src/app.rs::every_wrapping_text_can_break_a_word`

#### Scenario: Stats tiles and side-by-side buttons in a long language
- **WHEN** the three Stats tiles or two buttons side by side together need a little more than the row at 360 px
- **THEN** the longer one wraps at a space; the short ones ("Sitzungen", "Speichern") stay whole
- **TEST** `meditate-android/src/app.rs::every_wrapping_text_can_break_a_word`

### Requirement: The phone's list rows grow with their text
An Android list row of 64 px that holds wrapping text SHALL grow with it, so a name or translation that wraps never gets cut by its row. The fixed 64 px rows whose texts don't wrap (Cues, the pattern editor's Name, the sound Test, the accent swatches) keep their height.

#### Scenario: A row whose text wraps
- **WHEN** a list row's name, subtitle or title wraps to more lines at 360 px (a switch row, a preset, a starred file, an interval bell, a Local Folder entry)
- **THEN** the row grows to show every line with 8 px above and below; a row whose text fits stays 64 px
- **TEST** `meditate-android/src/app.rs::every_growing_row_is_a_list_row`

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
