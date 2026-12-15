## MODIFIED Requirements

### Requirement: A guided track plays only with the audio to itself
On the phone, a guided track SHALL start only when Android grants it the audio, and SHALL pause with its session when the headphones disconnect.

#### Scenario: Starting a guided session during a call
- **WHEN** the user starts a guided session while Android refuses the audio, as during a call
- **THEN** "Couldn't start playback. Check the sound output and that the file still plays, then try again." shows and no session starts
- **TEST** `meditate-android/src/app.rs::a_refused_audio_focus_starts_no_track`

#### Scenario: Bluetooth earbuds disconnect during a guided session
- **WHEN** the earbuds disconnect while a guided session plays, and connect again
- **THEN** the session and its track pause instead of playing on the loudspeaker, and resume together when the earbuds are back
- **TEST** `meditate-android/src/app.rs::unplugged_headphones_pause_and_replugging_resumes`
