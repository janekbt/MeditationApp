## MODIFIED Requirements
### Requirement: Void-Controls turn and shake the phone to control a session
On the phone with Void-Controls on, turning the phone face down SHALL pause a session, turning it face up SHALL resume it, and shaking it SHALL save it, each only where the session page offers that button, with a short vibration when the session acts on it.

#### Scenario: Each gesture in every state
- **WHEN** face down, face up and shake arrive while running, preparing, paused, paused in preparation, and in overtime of 30 s and of 90 s
- **THEN** running: Pause, nothing, Save; preparing: Pause, nothing, nothing; paused: nothing, Resume, Save; paused in preparation: nothing, Resume, nothing; overtime 30 s: nothing, nothing, Save; overtime 90 s: nothing, nothing, Add
- **TEST** `meditate-android/src/app.rs::each_void_gesture_stands_for_one_session_button`

#### Scenario: A gesture acts like the button and vibrates
- **WHEN** a gesture the session offers arrives, and one it doesn't offer
- **THEN** the first goes through the same path as the media control's button and vibrates once briefly; the second changes nothing and doesn't vibrate
- **TEST** `meditate-android/src/app.rs::a_void_gesture_goes_through_the_session_buttons`

#### Scenario: The sensor listens only with the switch on and a session live
- **WHEN** a session starts with the switch off, the switch is turned on and off during it, and a session starts with it on and ends
- **THEN** the phone listens for gestures only while the switch is on during a session, and stops when the session ends; it listens to the linear sensor too, only on a phone with a gyroscope, and then counts shakes from it alone
- **TEST** `meditate-android/src/app.rs::void_controls_listen_only_during_a_session`

#### Scenario: Turning, shaking and the vibration on the phone
- **WHEN** on the FP5 with the screen off, a Timer session runs; the phone lies face up, is turned face down, waits, is turned face up, is shaken; the start happens with the phone already face down; the phone is knocked once on the floor and set down hard; a vibrating interval bell plays while it lies face up on a hard table; the phone is carried around in a pocket for a minute
- **THEN** face down pauses with one short vibration, face up resumes with one, shaking saves with one; starting face down does not pause; a single knock or a hard set-down does not save; a brisk turn face down with a hard set-down pauses and does not save; a turn during a shake does not also pause; an interval bell with a long vibration pattern while it lies face down does not save; carrying it in a pocket may set it off (what the explanation warns about)
- **MANUAL** on the FP5: sensors and vibration exist only on a phone.

#### Scenario: Shaking in different ways on the phone
- **WHEN** on the FP5 a running session is shaken five times each way, starting a new session each time: a double shake held flat, a shake sideways, a shake towards oneself, a whip, a shake up and down
- **THEN** each of the 25 shakes saves the session with one short vibration
- **MANUAL** on the FP5: a real hand and accelerometer; the host tests only see readings written by hand.

### Requirement: Void-Controls tell a turn from a knock
On the phone, a side SHALL count once the phone stays face down or face up for half a second, a shake SHALL take movement of over 8 m/s² beyond gravity, in any direction, for a quarter second within half a second, measured by the phone's linear sensor where it has one backed by a gyroscope, and turns SHALL be ignored for two seconds after a shake.

#### Scenario: Turning face down and back
- **WHEN** readings show the phone face up, turned evenly within half a second, face down for 600 ms, turned back and face up for 600 ms
- **THEN** the detector reports face down once and face up once; the first side reports nothing
- **TEST** `meditate-android/src/void_controls.rs::a_held_turn_counts_once`

#### Scenario: A turn too short to count
- **WHEN** the phone is face down for 400 ms and back
- **THEN** nothing is reported
- **TEST** `meditate-android/src/void_controls.rs::a_short_turn_counts_nothing`

#### Scenario: Knocks and jolts, then a shake and a turn right after it
- **WHEN** the phone lying face up gets one knock of several hard readings, a knock that rings back and forth for 300 ms, and three single jolts 300 ms apart; then it is shaken for half a second at 4 Hz with 20 m/s²; then it is turned face down
- **THEN** the knocks and jolts report nothing; the shake reports once; the turn reports nothing for two seconds, and the side it ends on is the new baseline
- **TEST** `meditate-android/src/void_controls.rs::a_shake_needs_a_quarter_second_of_hard_movement_and_quiets_turns`

#### Scenario: The same shake sideways, towards oneself and up and down, slow and fast
- **WHEN** the phone lies face up and is shaken for one second at 4 Hz with 15 m/s² along each of the screen's three axes, and sideways at 2 Hz and at 7 Hz with 20 m/s², and held at about 45° and shaken along the screen at 4 Hz with 15 m/s², with a reading every 20 ms and again every 5 ms; and sideways at 3 Hz with 15 m/s² on a phone that reads every 60 ms
- **THEN** each shake reports a shake exactly once
- **TEST** `meditate-android/src/void_controls.rs::a_shake_counts_in_every_direction`

#### Scenario: Gentle shaking, turns, walking and readings out of order
- **WHEN** the phone is shaken at 4 Hz with 10 m/s² along each axis; turned over evenly within half a second and back; turned face down within 120 ms, set down hard so it rings, and turned back within 120 ms right after it paused; carried with a footfall of 20 m/s² for 60 ms twice a second for three seconds; given one jolt after a 300 ms gap in the readings; and given readings with the same and an older time, then a shake
- **THEN** no shake is reported until that last shake, which counts; the turns report face down and face up
- **TEST** `meditate-android/src/void_controls.rs::gentle_movement_is_no_shake`

#### Scenario: A phone with the linear sensor
- **WHEN** the phone sends its linear sensor next to the accelerometer, and the linear sensor shows a back-and-forth at 4 Hz for one second along each of the three axes with 15 m/s², then with 10 m/s², with a reading every 20 ms and again every 5 ms
- **THEN** each 15 m/s² shake reports a shake exactly once, the 10 m/s² one nothing
- **TEST** `meditate-android/src/void_controls.rs::a_shake_on_the_linear_sensor_counts_in_every_direction`

#### Scenario: A quick turn on a phone with the linear sensor
- **WHEN** the phone sends its linear sensor, is turned face down within 260 ms and set down so it rings, then turned up and straight back down within half a second
- **THEN** it reports face down once and no shake
- **TEST** `meditate-android/src/void_controls.rs::with_the_linear_sensor_a_quick_turn_is_no_shake`
