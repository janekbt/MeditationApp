## ADDED Requirements

### Requirement: Picking a bell sound doesn't block the window
On Linux, picking a sound file SHALL open the name dialog without probing it first; a file without audio is refused by the conversion, and a file whose size can't be read is refused with "Import failed".

#### Scenario: A file whose size can't be read
- **WHEN** the size check meets a path it can't read
- **THEN** it refuses the file, instead of counting it as 0 bytes
- **TEST** `meditate-gtk/src/sounds.rs::a_sound_file_whose_size_cant_be_read_is_refused`

#### Scenario: A video without sound
- **WHEN** a video-only file is imported as a bell sound
- **THEN** the conversion fails with `NoAudioTrack` ("This file has no audio track")
- **TEST** `meditate-gtk/src/sounds.rs::bell_transcode_of_video_only_mp4_is_no_audio_track`

### Requirement: The bell error notice is used up only when shown
On Linux, "Couldn't play bell sound" SHALL count as shown for the session only once it was posted.

#### Scenario: No window to post on
- **WHEN** a bell fails while no main window exists
- **THEN** the notice is not counted, so the next failure with a window shows it
- **TEST** `meditate-gtk/src/sound.rs::the_bell_error_notice_counts_only_when_posted`

### Requirement: The lead-in check doesn't hold up a bell
On Linux with the lead-in on, a bell SHALL use the last known answer to "is the output Bluetooth", refreshed off the main thread at start and after each bell; only with no answer yet is it asked on the spot.

#### Scenario: A known answer
- **WHEN** an answer is known and a bell rings
- **THEN** the bell uses it without asking the devices, and a refresh starts in the background
- **TEST** `meditate-gtk/src/sound.rs::a_bell_uses_the_last_bluetooth_answer`

#### Scenario: Switching to headphones
- **WHEN** Bluetooth headphones are connected during a session with interval bells
- **THEN** from the second bell after the switch on, each bell has its lead-in
- **MANUAL** on Linux with Bluetooth headphones: audio output can't be checked on the host

### Requirement: Closing Preferences stops the Bluetooth test sound
On Linux, closing Preferences SHALL stop the lead-in test sound.

#### Scenario: Close while it plays
- **WHEN** the Bluetooth test plays and Preferences closes
- **THEN** the preview slot is empty
- **TEST** `meditate-gtk/src/preferences.rs::closing_preferences_stops_the_test_sound`
