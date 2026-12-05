## ADDED Requirements

### Requirement: Void-Controls tell a turn from a knock
On the phone, a side SHALL count once the phone stays face down or face up for half a second, a shake SHALL take three hard peaks within a second, and turns SHALL be ignored for two seconds after a shake.

#### Scenario: Turning face down and back
- **WHEN** readings show the phone face up, then face down for 600 ms, then face up for 600 ms
- **THEN** the detector reports face down once and face up once; the first side reports nothing
- **TEST** `meditate-android/src/void_controls.rs::a_held_turn_counts_once`

#### Scenario: A turn too short to count
- **WHEN** the phone is face down for 400 ms and back
- **THEN** nothing is reported
- **TEST** `meditate-android/src/void_controls.rs::a_short_turn_counts_nothing`

#### Scenario: A shake, a knock and a turn during the shake
- **WHEN** three peaks over 25 m/s² arrive within a second; one knock with several hard readings; a turn right after the shake
- **THEN** the shake reports once; the knock nothing; the turn nothing for two seconds, and the side it ends on is the new baseline
- **TEST** `meditate-android/src/void_controls.rs::a_shake_needs_three_peaks_and_quiets_turns`

### Requirement: A pause or resume never leaves a media session behind
On the phone, a pause or resume that reaches the session service after the session ended SHALL stop the service instead of starting a media session.

#### Scenario: A late pause after the service stopped
- **WHEN** the session service was stopped and a pause or resume reaches it
- **THEN** no notification or media control appears and the service stops
- **TEST** `meditate-android/src/app.rs::void_controls_listen_only_during_a_session` (source rule: the service is Kotlin and not exported, so neither the host nor adb can send it a late pause)

### Requirement: Notification texts come from the app's translations
On the phone, every text of the session and "Meditation complete" notifications SHALL come from the app's own translations, in the language the app shows.

#### Scenario: The notification in German
- **WHEN** the app shows German and a session runs, then ends in the background
- **THEN** the channel names, the running line and "Meditation complete" are German from the app's catalogue
- **TEST** `meditate-android/src/app.rs::the_notification_texts_are_translated`
