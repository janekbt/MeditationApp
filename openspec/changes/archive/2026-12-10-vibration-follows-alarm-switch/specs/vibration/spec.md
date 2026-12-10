## REMOVED Requirements
### Requirement: Vibration bells get through Battery Saver
**Reason**: #32: vibration now follows "Play Bells as Alarm"; Battery Saver does not matter (the maintainer, 2026-12-10).
**Migration**: "Vibration follows Play Bells as Alarm" below.

## ADDED Requirements
### Requirement: Vibration follows Play Bells as Alarm
On the phone, every vibration (bells, previews, the pulse after a session button) SHALL go out as a media vibration while "Play Bells as Alarm" is off, and as an alarm vibration while it is on, on every Android version. The text above the switch SHALL say that it covers vibration too.

#### Scenario: Alarm vibration off in Android, the switch off
- **WHEN** Android's "Alarm vibration" is off, "Play Bells as Alarm" is off, and a Vibration bell rings or a pattern preview plays
- **THEN** the phone vibrates (a media vibration), on Android 13 and newer and below it
- **TEST** `meditate-android/src/app.rs::vibrations_follow_the_alarm_switch`
- **MANUAL** emulator: `dumpsys vibrator_manager` shows Usage=MEDIA, status finished, for the start bell and for a 10 s end bell with the screen locked; also under Do Not Disturb (alarms only); and on the phone

#### Scenario: The switch on
- **WHEN** "Play Bells as Alarm" is on and a Vibration bell rings
- **THEN** it goes out as an alarm vibration, as before #32
- **TEST** `meditate-android/src/app.rs::vibrations_follow_the_alarm_switch`
- **MANUAL** emulator: `dumpsys vibrator_manager` shows Usage=ALARM

#### Scenario: The text above the switch
- **WHEN** Preferences is open in any of the ten languages
- **THEN** the text above "Play Bells as Alarm" says bells then play and vibrate on the alarm channel
- **TEST** `meditate-android/src/app.rs::the_bells_group_holds_the_alarm_switch`
- **TEST** `meditate-android/src/app.rs::ui_text_is_translated_whole`
