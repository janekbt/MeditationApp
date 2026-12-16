## MODIFIED Requirements

### Requirement: A guided track plays only with the audio to itself
On the phone, a guided track SHALL start only when Android grants it the audio, SHALL give the audio back in full when it stops, and SHALL pause with its session when the headphones disconnect.

#### Scenario: Starting a guided session during a call
- **WHEN** the user starts a guided session while Android refuses the audio, as during a call
- **THEN** "Couldn't start playback. Check the sound output and that the file still plays, then try again." shows and no session starts
- **TEST** `meditate-android/src/app.rs::a_refused_audio_focus_starts_no_track`

#### Scenario: A guided session after a paused and resumed one
- **WHEN** a guided session is paused and resumed (in the app or from the notification), then ended or discarded, and another guided session is started
- **THEN** the new session starts and its track plays; the player asks for and gives back the audio through one and the same context every time
- **TEST** `meditate-android/src/app.rs::the_guided_player_owns_its_audio_focus`

#### Scenario: On the phone
- **WHEN** the maintainer starts a guided session, pauses and resumes it from the notification, discards it and starts another
- **THEN** the second one plays, and `adb shell dumpsys audio` lists no Meditate entry in the focus stack after it ends
- **MANUAL** on the FP5: Android's focus stack exists only on a phone

#### Scenario: Bluetooth earbuds disconnect during a guided session
- **WHEN** the earbuds disconnect while a guided session plays, and connect again
- **THEN** the session and its track pause instead of playing on the loudspeaker, and resume together when the earbuds are back
- **TEST** `meditate-android/src/app.rs::unplugged_headphones_pause_and_replugging_resumes`
