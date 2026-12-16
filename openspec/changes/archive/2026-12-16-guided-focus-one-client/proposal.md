# The guided track's audio focus has one owner

## Why
Found on the FP5 on 2026-12-16: after a guided session that was paused
and resumed, every later guided Start showed "Couldn't start playback"
until the app restarted. The player asks Android for the audio through
the application context at the start, through the activity at a resume
and gives it back through the service at a stop from the notification.
Android files each context's request separately, so one stays behind;
the next start pushes it out, its listener reports a focus loss, and
the opening track is cancelled as if a call had taken the audio.

## What Changes
- `MeditateGuided.kt`: asking for and giving back the audio focus always
  goes through one AudioManager, the application context's, whoever calls (`MeditateAudio.audioManager`, shared with the bells).
- Left out: Linux (no Android audio focus); tagging focus events with
  their own playback number (the stale request is the cause, not the
  event's number).

## Decisions
- None beyond the fix (the maintainer confirmed the cause, 2026-12-16).

## Capabilities
### Modified Capabilities
- `guided`: a paused and resumed track leaves no audio request behind

## Impact
- Core, GTK, translations, data, Android build environment: none
- Android: `kotlin/MeditateGuided.kt`, `kotlin/MeditateAudio.kt` (its AudioManager lookup shared, /simplify), a test in `src/app.rs`
