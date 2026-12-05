## ADDED Requirements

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
- **THEN** Start could be tapped, "Couldn't start playback" shows and no session starts, in both apps
- **TEST** `meditate-gtk/src/timer/mod.rs::an_empty_guided_file_says_playback_failed`

#### Scenario: A media key in Guided without a file
- **WHEN** Guided has no file chosen and the user presses Space, a media key or the widget
- **THEN** nothing starts and nothing is said, in both apps
- **TEST** `meditate-android/src/app.rs::a_guided_start_without_a_file_says_nothing`
