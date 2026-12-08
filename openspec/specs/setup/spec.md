# Setup

## Purpose
Setup is the screen a session starts from: the time, the mode, the
presets, and the pages for session and bell settings.

## Requirements

### Requirement: Session and Bells settings live on their own pages
The main screen SHALL show a Session row and a Bells row whose subtitles sum up the settings, each opening its own page.

#### Scenario: Session summary with a label, Stopwatch and Auto-Finish on
- **WHEN** Stopwatch, the label "Walking" and Auto-Finish are on in Timer mode, and then Stopwatch goes off
- **THEN** the Session row reads "Stopwatch · Walking" (Auto-Finish does nothing with Stopwatch), then "Walking · Auto-Finish"
- **TEST** `meditate-core/src/preset_config.rs::session_summary_names_stopwatch_and_label`

#### Scenario: Session summary with nothing set
- **WHEN** Stopwatch and Auto-Finish are off and no label is on
- **THEN** the Session row has no subtitle
- **TEST** `meditate-core/src/preset_config.rs::session_summary_is_empty_when_plain`

#### Scenario: Bells summary per mode
- **WHEN** starting bell, two of three interval bells and the end bell are on, and Box Breath cues are on
- **THEN** Timer reads "Starting Bell · 2 interval bells · End Bell", Box Breath "End Bell · Cues during phases", Guided "End Bell"
- **TEST** `meditate-core/src/preset_config.rs::bells_summary_lists_what_rings_per_mode`

#### Scenario: Bells summary with Stopwatch on
- **WHEN** Stopwatch is on in Timer mode with starting, interval and end bell switched on
- **THEN** the Bells row names only what will ring: no end bell, and no interval bells timed from the end
- **TEST** `meditate-core/src/preset_config.rs::bells_summary_follows_what_rings_with_stopwatch`

#### Scenario: No bells at all
- **WHEN** every bell of the mode is off
- **THEN** the Bells row reads "No bells"
- **TEST** `meditate-core/src/preset_config.rs::bells_summary_says_no_bells`

#### Scenario: The summary follows a change on the page
- **WHEN** the end bell is switched off on the Bells page and the user goes back
- **THEN** the Bells row no longer names it
- **MANUAL** Janek on laptop and FP5: needs the running pages

#### Scenario: The new texts in every language
- **WHEN** a catalog lacks "No bells" or the interval bell count
- **THEN** the check names the language and the text
- **TEST** `meditate-android/src/app.rs::setup_summaries_are_translated`

### Requirement: A session starts from every settings page
Session, Bells and Manage Bells SHALL show a start bar with the session's time and Start Session.

#### Scenario: Starting from the Bells page
- **WHEN** Start Session is tapped in the Bells page's start bar
- **THEN** the running screen slides in over the page, and Stop returns to the main screen, not to Bells
- **MANUAL** Janek on laptop and FP5: page transitions only show in the running app

#### Scenario: The start bar at phone width
- **WHEN** the Session page is open on the FP5 in German and Russian
- **THEN** the time, "Stunden · Minuten" and "Sitzung starten" show in full, nothing cut off
- **MANUAL** Janek on the FP5: layout at 360 px

### Requirement: Tapping the time sets the duration
Tapping the time on the main screen or in the start bar SHALL open the Duration dialog in Timer and Box Breath unless Stopwatch is on.

#### Scenario: Tap the time in Timer mode
- **WHEN** the time is tapped on the main screen, and again in a start bar
- **THEN** the Duration dialog opens each time; in Guided or with Stopwatch on, nothing opens
- **MANUAL** Janek on laptop and FP5: a tap on a running page

### Requirement: The app opens in the mode used last
Each device SHALL remember the mode that was open last and open in it at the next start, unless a widget tap sets the mode; this memory SHALL stay on the device.

#### Scenario: The app is started again
- **WHEN** Box Breath is open and the app is closed and started again
- **THEN** Box Breath is open
- **TEST** `meditate-core/src/settings_keys.rs::the_last_mode_comes_back_after_a_restart`

#### Scenario: Another device switches mode
- **WHEN** the laptop switches to Guided and the devices sync
- **THEN** the mode the phone opens in is unchanged
- **TEST** `meditate-core/src/settings_keys.rs::the_last_mode_stays_on_its_device`

#### Scenario: Nothing remembered yet
- **WHEN** the app starts for the first time after the update
- **THEN** Timer is open, as before
- **TEST** `meditate-core/src/settings_keys.rs::the_app_opens_in_timer_with_nothing_remembered`

#### Scenario: A widget tap at the start
- **WHEN** Guided was open last and the app starts from a widget tap on a Timer preset
- **THEN** Timer is open and the preset's session runs
- **MANUAL** on the phone: leave Guided open, end the app, tap a Timer preset in the widget; the deep link and restore run only on the device

### Requirement: Start can be tapped only when there is something to start
Both apps SHALL offer Start only when the session has something to count: Stopwatch or a length above 0 in Timer and Box Breath, a chosen file that isn't still opening in Guided.

#### Scenario: Timer at 0:00
- **WHEN** Timer is set to 0 h 0 min with Stopwatch off, then Stopwatch is switched on
- **THEN** Start is greyed, then can be tapped, in both apps
- **TEST** `meditate-core/src/session/settings.rs::start_needs_something_to_count`

#### Scenario: Guided without a file, and while its file opens
- **WHEN** Guided has no file chosen, or Start was tapped and the file is still opening
- **THEN** Start is greyed
- **TEST** `meditate-core/src/session/settings.rs::start_needs_something_to_count`

#### Scenario: Start follows core on Linux
- **WHEN** the Linux Setup page is at 0:00 with Stopwatch off, then Stopwatch goes on, then the length is 1 min, then Guided has no file
- **THEN** Start is greyed, can be tapped, can be tapped, and is greyed
- **TEST** `meditate-gtk/src/timer/imp.rs::start_greys_when_there_is_nothing_to_start`

#### Scenario: Start follows core on the phone
- **WHEN** the phone's Setup changes mode, length, Stopwatch or file
- **THEN** Start's state is the one core gives, on the main screen and in every start bar
- **TEST** `meditate-android/src/app.rs::start_is_gated_by_core`

#### Scenario: A guided file whose length is 0 s
- **WHEN** the chosen guided file's length reads as 0 s and the user taps Start
- **THEN** Start could be tapped, "Couldn't start playback. Check the sound output and that the file still plays, then try again." shows and no session starts, in both apps
- **TEST** `meditate-gtk/src/timer/mod.rs::an_empty_guided_file_says_playback_failed`

#### Scenario: A media key in Guided without a file
- **WHEN** Guided has no file chosen and the user presses Space, a media key or the widget
- **THEN** nothing starts and nothing is said, in both apps
- **TEST** `meditate-android/src/app.rs::a_guided_start_without_a_file_says_nothing`

### Requirement: A phone settings switch reports only the user's tap
On the phone, a settings switch SHALL report a change only when the user taps it; a value the app sets (a reload, a sprung-back failed save, a row dimmed by Stopwatch) SHALL NOT be written back as a choice.

#### Scenario: The app sets a switch
- **WHEN** the app shows a stored value on a switch row, or puts a switch back after a failed save
- **THEN** no write follows, and no writer needs a guard for it
- **TEST** `meditate-android/src/app.rs::a_switch_reports_only_the_users_tap`

#### Scenario: A failed save without the database
- **WHEN** a Stopwatch, Cues or Box Breath cue change fails because the database can't be reached
- **THEN** "Couldn't save. Try again in a moment; if it keeps failing, free up storage." and "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." show, and no row is set from a default
- **TEST** `meditate-android/src/app.rs::an_unreadable_setup_keeps_the_page_and_says_so`

#### Scenario: A read that fails on the phone
- **WHEN** a label, an interval bell, a pattern or the interval bell list can't be read
- **THEN** "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." shows, the list keeps its rows and the open edit keeps its label
- **TEST** `meditate-android/src/app.rs::a_failed_read_says_so_and_changes_nothing`

#### Scenario: Stopwatch dims the end bell
- **WHEN** the user turns Stopwatch on and off on the Bells page
- **THEN** the End Bell switch keeps the state the user gave it
- **MANUAL** emulator through the MCP server (the Slint UI has no host test runner)

### Requirement: An unreadable setup keeps what the page shows
When the Timer page or its preset list can't read the stored settings, both apps SHALL say "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." once and keep every value, switch and active mark the page showed.

#### Scenario: Laptop, the page loads while the settings can't be read
- **WHEN** the Timer page shows 25 minutes with Stopwatch Mode off and the setup is loaded again while the settings can't be read
- **THEN** "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." shows and the page still shows 25 minutes with Stopwatch Mode off
- **TEST** `meditate-gtk/src/timer/imp.rs::an_unreadable_setup_keeps_the_page_and_says_so`

#### Scenario: Phone, the page loads while the settings can't be read
- **WHEN** the phone's Timer page is loaded again (mode switch, sync, preset apply, spring-back) while the settings can't be read
- **THEN** "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate." shows once and no value, switch or bell row is set from a default
- **TEST** `meditate-android/src/app.rs::an_unreadable_setup_keeps_the_page_and_says_so`

#### Scenario: The remembered mode and file can't be read at startup
- **WHEN** the app starts and the mode and Guided file used last can't be read
- **THEN** it opens in Timer with nothing chosen, says "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate.", and the stored choice is not overwritten
- **TEST** `meditate-gtk/src/timer/imp.rs::an_unreadable_setup_keeps_the_page_and_says_so`

#### Scenario: The active check can't read the setup
- **WHEN** a preset shows as active and the setup can't be read when the marks are refreshed
- **THEN** the check reports the failure instead of "no preset is active", and both apps keep the mark and say "Meditate can't read its data right now. Try again in a moment; if it keeps happening, restart Meditate."
- **TEST** `meditate-core/src/preset_config.rs::an_unreadable_setup_is_an_error_for_the_active_check`

#### Scenario: Laptop, the marks stay when the setup can't be read
- **WHEN** on the laptop a preset shows as active and the preset list is rebuilt while the settings can't be read
- **THEN** that preset still shows as active
- **TEST** `meditate-gtk/src/timer/imp.rs::an_unreadable_setup_keeps_the_active_mark`

### Requirement: The current setup is what is stored
"Save current setup", a preset tap's Undo and Start SHALL take the length, Stopwatch Mode and breath pattern from what is stored, never from a copy on the page.

#### Scenario: The stored Timer length is saved
- **WHEN** the stored Timer length is 25 minutes and the current setup is taken for a preset
- **THEN** the preset holds 25 minutes; when the settings can't be read it is an error, not 10 minutes
- **TEST** `meditate-core/src/preset_config.rs::the_current_setup_is_read_from_the_database`

#### Scenario: Start runs the stored length
- **WHEN** 25 minutes are stored for the Timer and Start is pressed, whatever the page showed after a failed load
- **THEN** the session counts down 25 minutes; when the settings can't be read it is an error, not the page's 10 minutes
- **TEST** `meditate-core/src/session/settings.rs::a_start_takes_its_shape_from_what_is_stored`
