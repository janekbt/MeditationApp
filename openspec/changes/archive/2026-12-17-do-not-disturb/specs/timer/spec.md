## ADDED Requirements

### Requirement: A phone session can silence notifications
On Android 10 and later, a session started in a mode whose Do Not Disturb switch is on SHALL turn on Meditate's own Do Not Disturb rule until the session ends, without touching the user's own Do Not Disturb or schedules.

#### Scenario: The switch is off until turned on, per mode
- **WHEN** a fresh install shows Setup in Timer, Guided and Box Breath, and the switch is turned on in Timer only
- **THEN** it reads off in every mode before, and afterwards on only in Timer
- **TEST** `meditate-core/src/settings_keys.rs::do_not_disturb_is_remembered_per_mode`

#### Scenario: Not offered before Android 10
- **WHEN** Setup is shown on Android 8 or 9
- **THEN** there is no Do Not Disturb switch
- **TEST** `meditate-android/src/app.rs::the_do_not_disturb_switch_needs_android_10`

#### Scenario: A session turns Do Not Disturb on and its end turns it off
- **WHEN** Do Not Disturb is off, the switch is on and access is granted, and a session is started, paused, resumed and then ended with Save (again with Discard, and with Auto-Finish)
- **THEN** Do Not Disturb is on from the start through the pause, shown as "Meditate", and off after each end
- **MANUAL** the phone's system state; `adb shell settings get global zen_mode` reads 1 during, 0 after (no Android system on the test host)

#### Scenario: Do Not Disturb that was already on stays on
- **WHEN** the user turned Do Not Disturb on before starting a session with the switch on, and the session ends
- **THEN** Do Not Disturb is still on
- **MANUAL** the phone's system state, as above

#### Scenario: A schedule that starts during the session
- **WHEN** a Do Not Disturb schedule of the user's starts during a session with the switch on, and the session ends before the schedule does
- **THEN** Do Not Disturb stays on for the schedule
- **MANUAL** the phone's system state, as above; a schedule starting a minute after the session

#### Scenario: The user turns Do Not Disturb off during the session
- **WHEN** the user turns Do Not Disturb off during the session, and the session ends
- **THEN** the app doesn't turn it back on during the session, and it is off after the end
- **MANUAL** the phone's system state, as above

#### Scenario: A session swiped away or killed
- **WHEN** a session with Do Not Disturb running is swiped away from recents, or its process is killed, and the app is opened again
- **THEN** Do Not Disturb is off after the swipe, and after the kill once the app is open again
- **MANUAL** the phone's system state, as above; `adb shell am force-stop` for the kill

#### Scenario: Turning the switch on without access
- **WHEN** the switch is turned on and Meditate has no Do Not Disturb access, and the user comes back to Meditate with or without granting it
- **THEN** the switch is on and saved at once, and Android's Do Not Disturb access page opens; nothing waits for the way back (without the access, every start asks)
- **TEST** `meditate-android/src/app.rs::turning_do_not_disturb_on_without_access_asks_for_it`

#### Scenario: The access page can't open
- **WHEN** the switch is turned on without access on a phone that has no Do Not Disturb access page
- **THEN** the switch is on and saved, and "Allow Meditate to use Do Not Disturb" shows
- **TEST** `meditate-android/src/app.rs::a_missing_access_page_says_so`

#### Scenario: A phone without access, the switch stored on
- **WHEN** the switch was turned on (on this phone before the access was taken away, or on another device and synced), and a session is started on a phone without access
- **THEN** Setup shows the switch on, the session runs without Do Not Disturb, "Allow Meditate to use Do Not Disturb" shows at every start until the access is granted or the switch turned off, and the start writes nothing
- **TEST** `meditate-android/src/app.rs::a_session_without_do_not_disturb_access_runs_without_it`

#### Scenario: Allowed from the start's message
- **WHEN** a session started without access shows "Allow Meditate to use Do Not Disturb", the user taps its Allow button, grants the access and comes back
- **THEN** the access page opened, and Do Not Disturb is on for the rest of that session; on a phone without the page the message shows again, without the button
- **TEST** `meditate-android/src/app.rs::the_do_not_disturb_message_opens_the_access_page`
- **MANUAL** emulator: zen_mode 0 at the start, 1 after the grant, 0 after Save

#### Scenario: The rule opened from Android's settings
- **WHEN** a session runs and the user taps the "Meditate" rule in Android's Do Not Disturb settings
- **THEN** Meditate comes to the front with the session still running
- **TEST** `meditate-android/src/app.rs::the_rule_opens_the_running_app`
- **MANUAL** emulator: Settings, Do Not Disturb, Schedules, Meditate during a session

#### Scenario: The bells sound under Do Not Disturb
- **WHEN** the user's own Do Not Disturb policy mutes media and alarms, and a session runs with the switch on
- **THEN** the session's bells and guided recording still sound; everything else follows the user's policy
- **TEST** `meditate-android/src/app.rs::do_not_disturb_keeps_the_bells`
- **MANUAL** emulator: media muted in the Do Not Disturb settings, the end bell sounds during the session

#### Scenario: Do Not Disturb in German at 360 dp
- **WHEN** Setup is shown in German, French or Russian on a 360 dp wide screen
- **THEN** the Do Not Disturb switch is fully visible and its texts show in full
- **MANUAL** layout on a phone
