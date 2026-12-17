# Tasks: ring-wakes-per-step

Base: 7c8804bc; suites on it: core 1762, GTK 257 (Adwaita Sans fontconfig
from BUILDING.md), Android 412 passed. Uncommitted on base:
DEVICE-TESTING.md and build-aux/device-test/ (local only).

## Loop
- [x] 0 Skills loaded: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-17)
- [x] 3 Build (4.x device checks in step 6)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list (check-specs: only the two old test names in the living timer spec, which the MODIFIED delta replaces at archive; ARCHITECTURE.md updated; nothing in OPEN-ISSUES)
- [ ] 6 Verify and hand over
- [ ] 7 Ship

## Review Focus
- Pause, Resume, overtime, Stop and a stopwatch -> no wake (core test);
  the quarter-second look (laptop) and the 200 ms tick (phone) start the
  ring again after Resume, as today
- Preparation ending into the session -> the wake time covers both rings
  (core test, the 11 s case)
- The laptop page hidden (#338) -> the wake timer is removed with the
  quarter-second look (source test)
- A window moved to a screen with another scale -> the next wake reads
  the scale again; nothing of its own (minor, not worth a test)
- A very short session or preparation -> wakes come faster than frames
  only below about 30 s per 1600 px; GTK and Slint then draw once per
  frame anyway, no cap needed (my call)
- A bead riding the fill's front -> moves with the fill's step, as today

## 1. Core
- [x] 1.1 Test first: `RingPixels { ring, prep }`; the step count is the
  circumference rounded, at least one; `bell_ring_if_changed(now, px,
  seen)` fills by it. Files: meditate-core/src/session/mod.rs. Proof:
  `the_ring_has_a_step_per_pixel`, Expected: FAIL then PASS
- [x] 1.2 Test first: `until_next_ring_step(now, px) -> Option<Duration>`,
  none when the ring is at rest. Files: same. Proof:
  `the_ring_wakes_at_its_next_pixel`, Expected: FAIL then PASS

## 2. Laptop
- [x] 2.1 Test first: `ring_pixels(scale)` from the drawing's radius
  (128 px) and the preparation's (18 px). Files:
  meditate-gtk/src/window/imp.rs. Proof: `the_ring_counts_its_pixels`
- [x] 2.2 `bell_ring` sets a one-shot timer to core's next step instead of
  the frame clock, removed on unmap; the scale from the window's surface.
  Files: meditate-gtk/src/window/imp.rs, src/timer/. Proof:
  `the_ring_sleeps_between_its_steps` (replaces
  `the_ring_follows_every_frame`)

## 3. Phone
- [x] 3.1 Test first: `ring_pixels(width, scale)`. Files:
  meditate-android/src/app.rs. Proof: `the_ring_counts_its_pixels`
- [x] 3.2 The ring's width as a window property; `refresh` passes the
  pixels; a one-shot ring timer to core's next step; `BellRingView`
  without its three animations. Files: meditate-android/ui/main.slint,
  src/ui.rs, src/app.rs. Proof: `the_ring_sleeps_between_its_steps`
  (replaces `the_ring_glides_between_ticks`)

## 4. Devices
- [ ] 4.1 Librem 5: cross-build, `GDK_DEBUG=frames` and CPU over a 10
  minute Timer. Proof: the MANUAL scenario, numbers in Notes
- [ ] 4.2 FP5 and laptop: the maintainer looks at the motion

## Notes
- Pre-build questions (fresh agent), my calls: a wake is rounded up to
  whole ms and is never 0, so a timer can't fire just before its pixel
  and spin; at the end of the preparation, before the tick moves the
  session on, the wake already counts the session's first step; a wake
  is at least 16 ms (one frame), so a 1 s preparation doesn't wake 200
  times a second (core decides all three); one wake timer at a time
  (laptop: one SourceId the quarter-second look arms only when empty,
  removed on unmap; phone: one single-shot Slint timer, restarted); the
  phone's ring width is a window property with the ring's own size
  expression and `BellRingView` uses it, so it is known before the ring
  shows; the laptop reads the scale from its surface, the widget's
  scale factor before it has one; the phone's ring timer updates only
  the ring, not the whole page; a bell's bead may fill up to 250 ms
  after its sound on the laptop (today the next frame), as the phone
  does with its 200 ms tick: accepted.
- The two shell "sleeps" tests read source: whether the frame clock runs
  can't be seen without a shown window (as the tests they replace).
- Build: 1.1 and 1.2 failed first on their first assertion (the fixed
  2000 steps; no wake). The step count and the wake are worked out in
  whole nanoseconds, so a wake set for a step lands on it; the first
  version of the 1.2 test walked past the session's end (my test's
  mistake, bounded to the end). 2.1 and 3.1 failed on the zero stubs.
  2.2: the laptop's wake code was written before its source test; the
  test fails on the base (its `add_tick_callback`) and checks the one
  wake, its re-arming and its removal on unmap. 3.2's test failed first
  on the Slint animations. The phone's ring timer re-arms itself from
  its own callback and after every `apply` (each tick and transition).
- Suites: core 1764, GTK 258, Android 413 passed; clippy (GTK+core all
  targets, core+Android lib -D warnings, Android target) clean;
  check-specs clean.
- Review round 1 (our reviewer FAIL, /code-review 3 important + 2 nits).
  Fixed, each with its test first:
  1. A crash: past a full ring (session end, or the preparation's end
     with a late tick) `next - clock` underflowed. Core now gives no
     wake once the ring is full, and none when a late tick let the next
     step pass (`the_ring_wakes_at_its_next_pixel` walks on past the end
     and checks a late preparation tick). My earlier "test's mistake"
     note was wrong: the test had found this.
  2. The laptop armed a wake while building the page, before it shows;
     it arms only from the map handler now (`the_ring_sleeps_between_its_steps`).
  3. The phone woke for the ring in the background; `arm_ring` sets no
     wake there, the first tick after Resume does (same test, phone).
  4. Specs: "The ring moves in steps too small to see" now counts pixels
     (MODIFIED), "On the phone a riding bead glides with the fill" is
     renamed to "keeps pace" and no longer glides.
  Rejected: the phone's ring width before the first layout (a negative
  `running-stack` width gives one step): the ring is empty then anyway
  and the next 200 ms tick sets the real pixels; no case where it shows.
  The TDD nit on 2.2 is the note above.
- Fix review: one finding, fixed: the MODIFIED "steps too small to see"
  had lost three scenarios (quick check, new session's beads, the
  Librem's long session; its "still glides" is now "still moves
  smoothly"). Wording only, no further round.
- Fix /code-review: four nits, all fixed, no further round: the laptop
  reads the clock once for the ring and its next wake (`look_at_ring`,
  so a step between two reads isn't skipped); each quarter-second look
  sets the wake anew, so a window moved to another scale counts at once;
  the phone's pixel test also checks `BellRingView`'s 22 px inset and
  18 px preparation ring; ARCHITECTURE.md names the ring's wake timer.
  Suites: GTK 258, Android 413 passed.
- /simplify (four agents), all done: the pixel count is core's
  (`RingPixels::of`, `RING_INSET`, `PREP_RADIUS`; the laptop draws with
  them, the phone's test checks `BellRingView` uses them; one core test
  replaces the two app ones); one core look (`look_at_ring`) gives the
  ring's change and its next wake from one clock reading, and
  `RingKey::moving` is gone (the wake checks the phase itself); both apps
  set a wake only for a pixel due before their own regular look (laptop
  250 ms, phone 200 ms tick), so no timer is rebuilt on every look and a
  new scale still counts at the next look; the laptop adds GLib's 5 ms
  as `tick_wait` does; the phone checks the foreground first and counts
  its pixels once per look. Behaviour change for the hand-over: a step
  longer than the look is drawn by that look, up to 250 ms (phone 200
  ms) after it is due: one pixel, not visible. Skipped: dropping the
  preparation-end lookahead (it keeps the ring moving at the start of a
  short session, decided before the build).
- Suites after /simplify: core 1765, GTK 257, Android 413 passed;
  clippy (three runs) clean. Non-test lines vs base: +65 (the wake
  timers and core's step arithmetic; no refactor item to fold in).

## Step 6: verified
- Librem 5 (dev build in the Flatpak, devdata, 10 min Timer, scale 2):
  3 frames/s instead of 58, 197 of 204 frames paint (12 ms median),
  CPU 5 % instead of 9 %; paused 0 %, no frames.
- Artifacts: `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk`
  (18:26), `meditate-gtk/builddir/src/meditate` (laptop debug build).

- FP5 (debug APK, Janek asked me to test, 2026-12-17): 1 min Timer:
  the ring's angle from a screen recording rises 72 deg in 12 s with no
  step over 0.55 deg (2.5 px) and no gap over 0.13 s; 45 min Timer with
  1 min preparation: 6.7 frames/s in the preparation (its 297 px ring
  plus the seconds), 1.6 frames/s after it, CPU about 9 % of a core; in
  the background 0-5 %; back in front the fill stands at 19.6 deg for
  2:25 of 45 min (19.3 expected). Both sessions discarded; the 45 min
  preset stayed applied.
- Laptop (headless shell, scale 1): 10 min Timer, 2.35 frames/s, CPU
  under 1 %, ring in place. Moving to another scale not tried (the
  virtual monitor has one scale; the per-look re-read is source-tested).

## Test steps (Janek)
1. FP5 (`adb install -r` the debug APK): Timer, 10 min, with a
   preparation. The small preparation ring fills smoothly, then the big
   ring moves without jumps; a bead riding the front keeps pace. Leave
   the app and come back: the ring is where it should be.
2. FP5: a 1 min Timer: the ring still moves smoothly, no stutter.
3. Laptop debug build: the same 10 min Timer; the ring moves smoothly,
   also after moving the window to another monitor (other scale).

## Commit message
```
timer: wake the ring only when it moves a pixel

The ring looked at the frame clock every frame (58 a second on the
Librem 5, 9 % CPU) though it moves one pixel every few hundred ms.
Core now counts the ring's device pixels and says when the next one
is due; the laptop sets a GLib timeout and the phone a one-shot timer
for it, only when that comes before their own regular look. Librem 5,
10 min Timer: 3 frames a second, 5 % CPU.
```
