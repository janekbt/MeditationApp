# Tasks: line-follows-the-motor

Base: 0bea9d6d; suites on it: core 1765, Android 413 passed; GTK
250 passed, 7 failed only because the laptop had been up 20 min after a
crash (those tests move a session's start back up to 25 min from boot
time, which saturates at 0); rerun once uptime > 30 min before step 3.
Uncommitted on base: DEVICE-TESTING.md and build-aux/device-test/ (local).

## Loop
- [x] 0 Skills loaded: `/ponytail ultra`; `slint:slint` (ui.rs touched)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-17)
- [x] 3 Build (3.1 device checks in step 6)
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list (check-specs clean; ARCHITECTURE.md vibration line; nothing in OPEN-ISSUES)
- [x] 6 Verify and hand over (Janek approved 2026-12-17)
- [x] 7 Ship

## Review Focus
- A point at exactly 0 inside a Line pattern on the Librem -> the piece
  whose middle is exactly 0 is off; a piece next to it with a small value
  plays at about 28 % (measured smooth: "fromzero3 4s | t40dz") -> covered
  by the 10 %/0 %/100 % Bar scenario, the Line path uses the same mapping
- A synced or imported strength below 0 or above 1 -> clamped before the
  profile, so the Librem never gets more than 100 % -> in
  `the_librem_lifts_every_strength_above_zero` (1.5 and -0.2 extra cases)
- A 10 s Line pattern -> 250 pieces, 49 feedbackd calls 200 ms apart
  (after Fix B); 32 calls 320 ms apart were measured without a gap, the
  49 are measured in 3.1; Android's waveform has no piece limit
- A flat Line pattern -> still one piece (existing test
  `master_envelope_line_constant_intensity_collapses_to_one_segment`)
- The FP5 (no amplitude control) -> Line is not offered there; unchanged
- The same pattern synced to the laptop, the Librem, a phone -> feels
  stronger at the low end on the Librem on purpose; nothing stored
- The editor's preview and a bell's vibration -> one playback path per
  app, both get the profile (GTK `PatternPlayback::play`, Android
  `vibrate_pattern`)
- Bar on the editor grid -> unchanged except the Librem lift
  (`the_editor_snaps_where_playback_plays` keeps passing, no profile)

## 1. Core
- [x] 1.1 Test first: Line plays the exact line value at each 40 ms
  piece's middle. Files: meditate-core/src/vibration.rs. Proof:
  `a_line_plays_its_exact_value_every_40_ms`, Expected: FAIL then PASS.
  The old tests `master_envelope_line_ramp_quantises_to_ten_percent_steps`
  and `master_envelope_line_long_sparse_pattern_collapses_aggressively`
  describe the old rounding and are deleted with it.
- [x] 1.2 Test first: pieces of 40 ms (+-1) adding up to the length.
  Proof: `a_line_keeps_its_exact_length` (replaces
  `master_envelope_line_total_duration_preserved_after_rle`).
- [x] 1.3 Test first: `MotorProfile { Plain, Librem5 }`, applied to every
  piece of `build_master_envelope(shape, profile)`. Proofs:
  `the_librem_lifts_every_strength_above_zero`,
  `other_devices_play_the_strength_unchanged`. Expected: FAIL then PASS.
- [x] 1.4 Test first: `MotorProfile::for_machine(name)`. Proof:
  `the_librem_is_recognised_by_its_machine_name`.

## 2. Apps
- [x] 2.1 GTK: read `/sys/devices/soc0/machine` on each play and pass
  `MotorProfile::for_machine` of it. Files: meditate-gtk/src/vibration.rs.
  Proof: the core test `the_librem_is_recognised_by_its_machine_name`
  (empty name = Plain, as a laptop without the file); the GTK test and
  its scenario were dropped by /simplify.
- [x] 2.2 Android: `build_master_envelope(shape, MotorProfile::Plain)`;
  update the source test in app.rs (line ~7733). Proof: the Android
  suite.

## 3. Device (step 6)
- [x] 3.1 Librem 5: build and install the GTK dev Flatpak; record the two
  MANUAL scenarios (also as an end bell with the screen locked, 49 calls) with the measurement setup in ~/.cache/vibtest (the
  app's own playback this time, not the test player); Janek feels them.

## Notes
- Builder questions, all my call:
  - Pieces: n = max(round(len / 40), 1), piece i runs from round(len·i/n)
    to round(len·(i+1)/n), so 950 ms = 24 pieces of 39-40 ms; a Line
    pattern shorter than 40 ms is one piece.
  - The value is the line's at each piece's real middle.
  - Line values are clamped to 0..1, then the profile; equal neighbours
    still merge (1e-9).
  - Bar: 10 % grid, then the profile, then merge (the lift is one to one
    above zero, so the order does not change the result).
  - Machine name: trimmed, `starts_with("Purism Librem 5")`; empty or
    missing file = Plain.
  - GTK keeps the profile in a `static OnceLock` in vibration.rs, read on
    the first play through `profile_at(&Path)`, which the test calls.
  - Android source test text: `build_master_envelope(shape, meditate_core::vibration::MotorProfile::Plain)`.
  - Doc comments: `LINE_TICK_MS` 40 ms and why; `quantise_amplitude` Bar
    only; `snap_intensity` "the grid Bar plays on".
  - Sandbox reads `/sys/devices/soc0/machine`: checked on the Librem in the
    installed Meditate Flatpak on 2026-12-17 ("Purism Librem 5r4").
- `other_devices_play_the_strength_unchanged` passed at once against the
  stub: Plain is today's Bar playback, the behaviour existed; the Librem
  test beside it failed first.
- The 7 GTK failures on the base were the uptime: 258/258 pass at 30 min.
- Android-target clippy: clean (only Slint's build-script notes).
- Review round 1 (spec reviewer + /code-review), all checked and fixed:
  - Fix A: nothing proved the Librem lift on Line -> Line case added to
    `the_librem_lifts_every_strength_above_zero`.
  - Fix B (both reviewers): 2-piece chunk overlap shrank from ~200 ms to
    80 ms with 40 ms pieces -> `CHUNK_OVERLAP_SEGMENTS` 5; scenario + test
    `a_long_line_hands_over_with_200_ms_to_spare`; split tests rewritten
    for stride 5 (a 10 s Line = 49 calls, 200 ms apart).
  - Fix C: unrounded Line values never reach 0 at a dip, so the FP5
    (on/off) buzzed through a synced 1-0-1 Line, and the Librem lifted
    the last piece of a fade to 28 % -> below 5 % (half a grid step) is
    off, as a 0 % bar; scenario + test `a_line_is_off_where_it_dips_to_zero`.
  - Set aside: a fade to 0 on the Librem still ends from the motor's
    lowest speed; the motor can't go lower (measured), the floor only
    makes the end tidy.
- Fix review round 2: three wording fixes (GTK comment "5-segment
  overlap", both requirement texts name the 5 % off, Review Focus call
  count); no code behaviour, no further round.
- /code-review round 2: "49 supersedes 200 ms apart may stutter" -> set
  aside on measurement: run p1 (2026-12-17) played a ramp of 20 ms pieces
  in 13 chained calls 160 ms apart through the same chunk player, motor
  speed rose without a dip; 3.1 measures the app's own 49-call path.
- /simplify (4 agents), done:
  - Chunk overlap by time, not count: `CHUNK_OVERLAP_MS = 200`, the fewest
    last segments that hold 200 ms (at least one). Base's 100 ms split
    tests are back unchanged; variable durations 850 -> 750 ms; new
    `long_bars_overlap_by_one`. Bar patterns hand over as on the base; a
    10 s Line still 49 calls 200 ms apart.
  - Line floor reuses `decile` (one rule with Bar's 0 %).
  - GTK: no `profile_at`, no OnceLock, no GTK test; one sysfs read per
    play (negligible), the decision stays in core.
  - Doc of `a_long_line_hands_over_with_200_ms_to_spare` without history.
- /simplify skipped, with reason:
  - Keep the old envelope signature and lift only in GTK: puts the
    profile decision in the app, against "decisions in core".
  - Delete `other_devices_play_the_strength_unchanged`: it is the named
    proof of a spec scenario.
  - Merge Line pieces on a 1 % grid / set timers one by one: unmeasured
    change to what plays, for ~500 tuples of memory; not worth it.
- Non-test lines vs base: core 465 -> 489 (+24, the profile), GTK 168 ->
  170, Android unchanged: +26 for a new feature.
- Suites after /simplify: core 1770, GTK 257, Android 413; clippy (both
  host runs) and Android-target clippy clean.

## Device (step 6)
- Artifact: aarch64 debug binary (script `~/.cache/vibtest/l5-debug-build.sh`,
  built 19:54, 43 MB) at `~/.var/app/io.github.janekbt.Meditate/dev/meditate`
  on the Librem, running on `devdata` (real data untouched), with the test
  patterns "Test Rampe 10 s" (30 -> 100 %) and "Test ab null 4 s"
  (0-100-0 %), seeded by `/tmp/l5-app.sh seed`.
- Measured 2026-12-17 (preview through the app, Librem mic, feedbackd log):
  - Rampe 10 s: 49 Vibrate calls, first piece 0.497 (30 % lifted); motor
    155 -> 244 Hz evenly, about 2 Hz per 200 ms, no gap, 9.96 s long.
  - Ab null 4 s: 19 calls; 125 -> 242 -> 107 Hz evenly, soft start, no jolt.
  - End bell with the screen locked: not measured. The 1-minute session
    did not start (the taps on the time dialog missed; screenshots are
    refused while locked), and I had locked the phone; it waits for
    Janek's unlock.
- Test steps for Janek (Librem 5, the test app is open on its test data):
  1. Unlock. Bells > End Bell > Pattern: preview "Test Rampe 10 s": the
     buzz swells evenly from medium to strong, no felt steps.
  2. Preview "Test ab null 4 s": felt from the very start of the rise to
     the end of the fall, without a jolt.
  3. Optional: Timer 1 min, Start, lock the phone, wait for the end bell
     (Test Rampe 10 s): the same smooth swell.
- Proposed commit message:

      vibration: Line follows the motor, Librem 5 profile

      A Line pattern played the drawn line rounded to 10 % every 100 ms,
      on the Librem 5 a staircase of felt steps. It now plays the exact
      value every 40 ms, measured as smooth as the motor goes, and is off
      below half a grid step as a 0 % bar. A motor profile per device
      lifts every strength above zero into the range the Librem 5's motor
      turns in (28-100 %); other devices play as drawn. feedbackd chunks
      hand over with 200 ms in hand, by time instead of by count.
