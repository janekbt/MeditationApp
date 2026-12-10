# Proposal: vibration follows "Play Bells as Alarm" (#32)

## Why
On the phone every vibration goes out as an alarm vibration, so turning off Android's "Alarm vibration" silences Meditate's vibration bells too (#32). The sound already plays as media unless "Play Bells as Alarm" is on.

## What changes
- With "Play Bells as Alarm" off (the default), every vibration (bells, previews, the pulse after a session button) goes out as a media vibration; with it on, as an alarm vibration, as today. On all Android versions (13+ `VibrationAttributes`, below `AudioAttributes`).
- The text above the switch says it covers vibration too, in all nine languages.

## Decisions
- The maintainer: the vibration follows the existing switch (not always media, not a new switch). Battery Saver dropping media vibrations does not matter.
- The maintainer: no code for an unreadable database; the switch reads as off then (the existing `bells_as_alarm()` path), so media.
- New English text (to approve): "If you have trouble with bells not playing or vibrating, you can turn this option on. Bells then play and vibrate on the alarm channel, which is the most reliable option."
- My call: the switch is read at each vibration, as the sound reads it at each bell; no session special case.

Dropped: a separate vibration switch; any Linux change (Linux has no vibration kinds).

## Impact
- Core: none
- GTK: none
- Android: `kotlin/MeditateHaptics.kt` (`vibrateWaveform` gets `alarm: Boolean`), `src/kotlin.rs` (signature), `src/haptics.rs`, `src/ui.rs` (two callers pass `bells_as_alarm()`), `ui/main.slint` (text), `src/app.rs` (tests)
- Translations: the one changed Android string, nine `.po` files
- Data: none
- Android build environment: untouched
- Docs: the vibration spec (through the delta)
