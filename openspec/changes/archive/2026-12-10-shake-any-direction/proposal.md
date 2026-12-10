# Shake in any direction

## Why
GitHub #31: shaking the phone to save a session works only now and then; which movement works
(double shake, whip, towards oneself) seems random. The detector counts a peak when the whole
force, gravity included, passes 25 m/s². Shaking up and down gets gravity's help, shaking
sideways or towards oneself hardly any, so the same shake counts in one direction and not in
another, and every one of the three peaks must be that hard.

## What Changes
- Android: the shake detector counts a shake when the movement beyond gravity is over 8 m/s²
  (about 0.8 times gravity) in any direction for a quarter second within half a second. The
  movement comes from Android's linear acceleration sensor where the phone has one and a
  gyroscope (gravity taken out with the gyroscope, so a turn is no movement); on a phone without it, from the
  accelerometer minus a smoothed gravity, where a brisk turn with a hard set-down can still
  count as a shake; turns are still ignored for two seconds after one, and a shake lasting
  up to about 2.7 s saves once.
- A knock, a ringing set-down, single jolts, walking, gentle shaking and turning (also quick
  turns down and straight back) are short or soft and never add up to a quarter second.
- Still set off, as before or by choice: a violent lift and set-down within half a second;
  running with the phone (the explanation already says movement sets it off).
- Left out: a sensitivity setting (nobody asked; the fix is the direction, not a taste);
  a recording build to tune on the FP5 (the maintainer: phones differ, one phone's data
  would not help much); the Linux app (has no Void-Controls).

## Decisions
- No recording build; the values follow common shake detectors (the maintainer, 2026-12-10).
- Time spent moving hard, not counted peaks (the maintainer, 2026-12-10, after three review
  rounds that each found a new corner of counting peaks: rings, the gap between peaks, the
  reading rate, quick turns). Common shake detectors work this way.
- 8 m/s² beyond gravity for 250 ms within 500 ms (my call: a back-and-forth of about 14 m/s²
  and up passes at 2 to 10 Hz, 10 m/s² never; simulated at 5, 10 and 20 ms readings with jitter).
- The linear acceleration sensor for shakes, the accelerometer for turns (the maintainer,
  2026-12-10, after research: seismic, React Native's detector and Android's own face-down
  detector all use the accelerometer alone and each trade turns against directions; Android's
  docs recommend the fused sensors). A rule on the force's strength was tried and dropped: it
  lost oblique shakes and did not hold off real turns.
- Each hard reading stands for the time since the reading before, at most 100 ms, so the same
  shake counts the same at any reading rate, also on a phone reading only every 60 ms, and one
  jolt after a gap is no quarter second (my call).
- Gravity is followed by a smoothing with a time constant of 0.1 s, measured by the readings'
  timestamps (my call: passes shakes from 2 Hz with most of their strength; a turn over in half
  a second stays under the threshold). Readings older than the last are ignored.

## Capabilities
### Modified Capabilities
- `timer`: Void-Controls count a shake by its movement in any direction.

## Impact
- Core: none (the detector lives in the Android crate, as before).
- GTK: none.
- Android: `meditate-android/src/void_controls.rs` and its tests; `kotlin/MeditateSessionService.kt`
  (also registers the linear sensor, passes which sensor a reading is from); `src/kotlin.rs`
  (the `voidFeed` and `voidReset` signatures); the source pin in `src/app.rs`.
- Translations: none (the explanation text stays true).
- Data: none.
- Android build environment: untouched.
- Docs: the timer spec through the delta; README unchanged.
