## ADDED Requirements

### Requirement: A guided session can be set longer than its file
Guided Setup SHALL offer a Duration that starts at the chosen file's length, never goes below it, and ends the session at the set length, in silence after the track.

#### Scenario: Duration starts at the file's length and can't go below it
- **WHEN** a 15:00 file is chosen, then Duration is set to 10 min, then to 25 min
- **THEN** Duration shows 15:00, then stays at 15:00, then shows 25:00
- **TEST** `meditate-core/src/guided.rs::the_guided_duration_starts_at_the_file_and_never_goes_below`

#### Scenario: Every choice starts at the file's length, a rename or import keeps the set one
- **WHEN** Duration is set to 25 min for a 15:00 file, which is renamed, chosen again (as the widget does), deleted and brought back with Undo, then another file is chosen, and an opened file set longer is imported
- **THEN** after the rename Duration is still 25:00; chosen again, after Undo and for the other file it is the file's length; the imported file keeps its Duration
- **TEST** `meditate-core/src/guided.rs::another_file_starts_at_its_own_length_and_a_rename_keeps_it`

#### Scenario: A longer session runs on in silence after its track
- **WHEN** a 15:00 file plays in a 25 min session and the track ends at 15:00
- **THEN** the session keeps running with no end bell and no Completed, and at 25:00 the end bell rings and the session saves 25 min
- **TEST** `meditate-core/src/session/mod.rs::a_longer_guided_session_runs_on_past_its_track`

#### Scenario: At the file's length the track's end still ends the session
- **WHEN** Duration equals the file's length and the track ends a little before it
- **THEN** the session ends with the track, as before
- **TEST** `meditate-core/src/session/mod.rs::guided_track_ending_first_also_stops_it_before_the_end_bell`

#### Scenario: Stopwatch in Guided sums up like in Timer
- **WHEN** Auto-Finish is on in Guided, then Stopwatch goes on
- **THEN** the Session row reads "Auto-Finish", then "Stopwatch"
- **TEST** `meditate-core/src/preset_config.rs::the_guided_summary_follows_its_stopwatch`

#### Scenario: The Linux Duration row starts a longer guided session
- **WHEN** on Linux Guided has no file, then a file is chosen and Duration is set shorter, then longer, then Stopwatch goes on and off again
- **THEN** the row is greyed out without a file; it and the hero show the file's length, then the set length; with Stopwatch the Duration, End Bell and Auto-Finish rows grey out; Start counts down from the set length
- **TEST** `meditate-gtk/src/timer/mod.rs::a_longer_guided_duration_shows_and_starts`

#### Scenario: Pause and Resume in the silence don't replay the track
- **WHEN** a longer guided session is paused after its track ended and resumed
- **THEN** it goes on in silence; the track doesn't start again
- **MANUAL** on the phone (Linux: `a_track_ending_before_a_longer_duration_lets_go_of_its_player`): the phone's player can't run on the host

#### Scenario: Stopwatch in Guided runs on until stopped
- **WHEN** a 15:00 file plays with Stopwatch Mode on, the track ends, and the user stops at 32:00
- **THEN** the time counts up past 15:00 with no end bell and no Auto-Finish, and the session saves 32 min
- **TEST** `meditate-core/src/session/mod.rs::a_guided_stopwatch_runs_on_until_stopped`
