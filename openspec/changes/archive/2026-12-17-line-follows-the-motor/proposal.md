# Line patterns follow the motor

## Why
A Line pattern was meant to rise and fall smoothly, but it never was:
playback rounds the drawn line to the editor's 10 % grid and holds each
level for at least 100 ms. On the Librem 5 that is a staircase of about
seven felt steps, each up to seconds long when a pattern has few points.
Measured on the Librem 5 (2026-12-17, its own microphone, motor speed):
steps of 40 ms with the exact value are as smooth as the motor can go
(it smooths anything shorter itself; 20 ms gains nothing), and the
point density then no longer matters. The Librem's motor also does not
turn below about 28 %, so low points and a rise from zero are silent and
then start with a jolt.

## What Changes
- A Line pattern plays its drawn line's exact value every 40 ms
  (it was: rounded to 10 %, every 100 ms). Both apps.
- A device profile picks how a strength reaches the motor. The Librem 5
  profile lays every strength above zero onto the range its motor turns
  in, 28 % + 72 % of the strength; zero stays off. Line and Bar alike.
- Every other device (Android, other Linux phones) plays the strength
  unchanged. More profiles can follow per phone.
- The Linux app recognises the Librem 5 by the machine name the kernel
  reports ("Purism Librem 5..."), which the app's sandbox can read.
- Left out: a per-device calibration screen, profiles for other phones
  (nothing measured), and the Android side of profiles (every Android
  phone has its own motor; none measured).

## Decisions
- The Librem lift applies: yes (Janek, 2026-12-17), also in Bar mode: yes.
- The step is 40 ms (measured: 20 ms no smoother, 100 ms shows plateaus).
- The editor keeps its 10 % snap for points; only the line between
  points plays unrounded. Bar plays its points as today. (my call)
- Detection by the kernel's machine name, any "Purism Librem 5" model
  (r2, r3, r4, Evergreen) gets the profile; the motor is the same part
  as far as known. (my call)
- A held strength is still sent as one piece, so a flat pattern costs
  one D-Bus call. (my call)

## Capabilities
### Modified Capabilities
- `vibration`: how a pattern's strength is played on the motor.

## Impact
- Core: `meditate-core/src/vibration.rs` (Line step, the device profile,
  machine-name check).
- GTK: `meditate-gtk/src/vibration.rs` (reads the machine name once and
  plays with its profile).
- Android: `meditate-android/src/ui.rs` (plays with the profile that
  changes nothing), the source test in `meditate-android/src/app.rs`.
- Translations: none.
- Data: none; the profile is not stored or synced.
- Android build environment: untouched.
- Docs: ARCHITECTURE.md (vibration pipeline line names the profile).
