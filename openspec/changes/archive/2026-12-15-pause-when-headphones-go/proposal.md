# Pause when the headphones go

## Why
GitHub #33: on the phone only a guided session pauses when the
headphones disconnect. A Timer or Box Breath session runs on, and its
next bell rings from the loudspeaker. The reporter also asks for the
session to go on by itself when the headphones come back, as music
players do.

## What Changes
- On the phone, every session (Timer, Box Breath, Guided) pauses when
  the audio leaves the headphones for the loudspeaker, as with the
  headphones' play/pause button: not in overtime, not once paused.
- When headphones connect again and the session is still in that
  pause, it resumes by itself. A pause or resume by the user in between
  makes it the user's pause, which stays.
- The guided track's own unplug pause goes; the session's pause takes
  the track with it, as the Pause button does. A guided preview in
  Manage Files still stops when the headphones go.
- Left out: Linux (see Decisions); a notice saying why it paused (the
  paused page and the media control already show it; no new text).

## Decisions
- Phone only. Linux does not watch the sound output live, and pulling
  a wired headphone from a laptop is a port switch on the same device,
  not a device going away; Linux keeps today's behaviour (a guided
  session moves to the speakers or pauses). Maintainer, 2026-12-15.
- Resume whenever any headphones come back, however long the pause
  lasted, as long as the user didn't pause or resume in between.
  Maintainer, 2026-12-15.
- "Headphones" are the outputs the bells already treat as headphones:
  wired, USB and Bluetooth (a Bluetooth speaker too). (my call)
- "Gone" is Android's "audio becoming noisy" broadcast (sent only while
  media plays or an app holds the audio) or the last headphone output
  leaving the device list, whichever comes first; "back" is a headphone
  output being added. A second pair still connected is no "gone".
  (my call; the device list after review round 1)
- No pause in overtime, like the headphones' button. (my call)
- Not remembered across an app restart: a recovered session stays
  paused (no session special cases). (my call)

## Capabilities
### Modified Capabilities
- `timer`: the phone's session pauses with the headphones and resumes with them
- `guided`: the track pauses through the session's unplug pause

## Impact
- Core: none (phone-only behaviour, decided in `meditate-android/src/app.rs`)
- GTK: none
- Android: `src/app.rs` (two new taps, the pause's origin), `src/ui.rs`
  (one line: mark the pause after a "gone" tap), `kotlin/MeditateSessionService.kt`
  (noisy receiver and device callback while a session runs),
  `kotlin/MeditateAudio.kt` (headphone check shared), `kotlin/MeditateGuided.kt`
  (its session unplug receiver goes)
- Translations: none
- Data: none
- Android build environment: untouched
- Docs: README features line if it lists the guided unplug pause
