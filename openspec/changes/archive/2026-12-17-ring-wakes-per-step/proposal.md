# The ring wakes only when it moves a pixel

## Why
Profiling on the Librem 5 (2026-12-17): a running 10 minute Timer costs
9 % of a core. The laptop app looks at the frame clock 58 times a second
for the bell ring, but the ring only changes about 3.5 times a second
(2000 fixed steps); 565 of 600 frames do nothing. On Android the ring
glides in a 200 ms animation after every step, which for sessions under
about 7 minutes redraws on every frame of the phone's screen.

## What Changes
- Core works out how many steps the ring has from its circumference in
  the device's real pixels (one step per pixel), the same for the
  preparation's small ring, and how long it is until the next step.
- Both apps wake up only at that time: the laptop with a timer instead
  of the frame clock, the phone with a one-shot timer next to its 200 ms
  tick. A step is one pixel, so the ring needs no glide animation; the
  phone drops it (the arc, the preparation arc and the beads).
- The pixel size is measured on each device: the laptop from its ring
  (300 px, fixed) times the window's scale (fractional too); the phone
  from its ring's width (depends on the screen) times its scale factor.
  A screen size or scale change takes effect at the next wake-up.
- Unchanged: the 1 Hz time, the bell counters (the quarter-second look
  on the laptop, the 200 ms tick on the phone), pause, resume, the end.
- Left out: the stopwatch and Box Breath (no ring here).

## Decisions
- Variant "wake per step, keep it smooth", with the real ring size
  (maintainer, 2026-12-17).
- One step per device pixel of the circumference, rounded, at least one
  (my call).
- The steps come from the ring's track (the circle the arc is drawn
  on), not its outer edge (my call).

## Capabilities
### Modified Capabilities
- `timer`: "The ring moves smoothly" now wakes per pixel step

## Impact
- Core: `meditate-core/src/session/mod.rs` (`RingPixels`, step count,
  `until_next_ring_step`, `bell_ring_if_changed` takes the pixels)
- GTK: `meditate-gtk/src/window/imp.rs` (`bell_ring`), `src/timer/` (passes
  the pixels on)
- Android: `meditate-android/ui/main.slint` (`BellRingView` without the
  animations, the ring's width as a window property), `src/ui.rs`
  (`refresh` and a ring timer), `src/app.rs` (passes the pixels on)
- Translations: none
- Data: none
- Android build environment: untouched
