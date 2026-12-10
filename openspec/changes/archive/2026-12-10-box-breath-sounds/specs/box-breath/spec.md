## ADDED Requirements

### Requirement: Breath sounds last as long as their phase
A bundled breath sound SHALL play from its cue to the end of the phase it cues, swelling over In and fading over Out.

#### Scenario: A 4-7-8-0 pattern
- **WHEN** Air is made for an In of 4 s and for an Out of 8 s
- **THEN** the In sound lasts 4.0 s and the Out sound 8.0 s
- **TEST** `meditate-core/src/breath_sound.rs::a_breath_sound_lasts_exactly_its_phase`

#### Scenario: Direction
- **WHEN** a breath sound is made for In and for Out
- **THEN** In is quiet in its first quarter and loud in its third, and Out is the other way round
- **TEST** `meditate-core/src/breath_sound.rs::an_inhale_swells_and_an_exhale_fades`

#### Scenario: The session tells the phase length, also when late
- **WHEN** a 4-7-8-0 session with cues on is ticked 11.6 s after the start, 0.6 s into Out
- **THEN** the Out cue carries 8 s: a late tick doesn't change the sound, so the next cue reuses it
- **TEST** `meditate-core/src/session/mod.rs::a_phase_cue_carries_its_phase_length_also_when_late`

#### Scenario: Made once, the last one dropped
- **WHEN** Air is made for In 4 s and Out 8 s, Out 8 s is cued again, then Wind for Out 8 s and Out 9 s
- **THEN** the second Out cue plays the file already there; Wind makes a new file and drops Air's, 9 s drops Wind's 8 s; In's file stays, so the cache holds one file per direction
- **TEST** `meditate-core/src/breath_sound.rs::a_breath_sound_is_made_once_and_replaces_the_last_of_its_direction`

#### Scenario: Heard in a session
- **WHEN** a 4-4-4-4 session runs with Air on In and Out, on the laptop and on the phone
- **THEN** each inhale swells for the whole 4 s and stops as Hold starts, each exhale fades over 4 s
- **MANUAL** sound needs a person listening on each device

### Requirement: Each phase lists the sounds that fit it
In and Out SHALL list the five breath sounds and the user's own phase files, each breath sound noted "Lasts as long as the phase"; the holds SHALL list Woodblock and the user's own phase files.

#### Scenario: In and a hold
- **WHEN** the user has imported one phase file and opens the In chooser, then the Hold chooser
- **THEN** In lists Air, Ocean, Whisper, Wind, Natural and the file; Hold lists Woodblock and the file
- **TEST** `meditate-core/src/db/bell_sounds.rs::each_phase_lists_the_sounds_that_fit_it`

#### Scenario: An install from before
- **WHEN** a database whose bells were seeded by the last release opens
- **THEN** the five breath sounds are there once, also after a second open
- **TEST** `meditate-core/src/db/seeds.rs::an_existing_install_gets_the_breath_sounds_once`

#### Scenario: The note on Linux
- **WHEN** the In chooser opens on Linux
- **THEN** each breath sound's row says "Lasts as long as the phase" and no row says the list is empty
- **TEST** `meditate-gtk/src/sounds.rs::the_inhale_chooser_notes_the_breath_sounds`

#### Scenario: The note on the phone
- **WHEN** the chooser items for In are built on the phone
- **THEN** the breath sounds carry the note and the user's file doesn't
- **TEST** `meditate-android/src/app.rs::the_inhale_chooser_notes_the_breath_sounds`

### Requirement: A phase plays and shows a sound that fits it
A phase whose stored sound isn't one of its choices SHALL play and show Air for In and Out and Woodblock for the holds, and a sound the user picked SHALL stay.

#### Scenario: The Singing Bowl from before
- **WHEN** every phase still has the Singing Bowl, one of them gets the user's own file, and the cues are read
- **THEN** In and Out play Air, the holds Woodblock, and the phase with the file plays the file
- **TEST** `meditate-core/src/bells.rs::a_phase_without_a_fitting_sound_plays_its_default`

#### Scenario: The chooser ticks the default
- **WHEN** the In chooser opens for a phase still on the Singing Bowl
- **THEN** Air is ticked, and the phase row on the Bells page reads Air
- **TEST** `meditate-core/src/bells.rs::a_phase_without_a_fitting_sound_plays_its_default`

#### Scenario: The phone's phase rows
- **WHEN** the phone's Bells page shows the phase rows
- **THEN** each names the sound that plays, read the same way as the Linux rows
- **TEST** `meditate-android/src/app.rs::the_phase_rows_name_the_sound_that_plays`
