## ADDED Requirements

### Requirement: The phone's session pauses when the headphones go
On the phone, a session SHALL pause when its audio leaves the headphones for the loudspeaker, and SHALL resume by itself when headphones connect again while it is still in that pause.

#### Scenario: Unplugged and plugged back in
- **WHEN** a Timer session runs with Bluetooth earbuds, they disconnect, and later connect again
- **THEN** the session pauses at the disconnect, as with the Pause button, and resumes when they are back
- **TEST** `meditate-android/src/app.rs::unplugged_headphones_pause_and_replugging_resumes`

#### Scenario: The user touched the pause in between
- **WHEN** the session paused at a disconnect, the user taps Resume and Pause (in the app, the media control or by turning the phone), then the earbuds connect again
- **THEN** the session stays paused
- **TEST** `meditate-android/src/app.rs::unplugged_headphones_pause_and_replugging_resumes`

#### Scenario: Already paused, in overtime, or plugged in without a disconnect
- **WHEN** the headphones disconnect while the session is paused by the user, or in overtime; or headphones connect while it runs or is paused by the user
- **THEN** nothing changes
- **TEST** `meditate-android/src/app.rs::headphones_coming_and_going_leave_other_states_alone`

#### Scenario: The phone listens only while a session is live
- **WHEN** a session starts and ends
- **THEN** the session service listens for the audio leaving the headphones and for headphones being added from its start, and stops listening when it ends
- **TEST** `meditate-android/src/app.rs::the_session_service_hears_headphones_come_and_go`

#### Scenario: On the phone
- **WHEN** the maintainer runs a Timer, a Box Breath and a Guided session with Bluetooth earbuds, switches them off and on again; does the same with wired headphones; and once switches them off, taps Resume, Pause, and switches them on
- **THEN** each session pauses with no bell from the loudspeaker and resumes when they are back, a guided track with it; after his own taps it stays paused
- **MANUAL** on the FP5: Android's audio routing exists only on a phone
