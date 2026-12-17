## RENAMED Requirements
- FROM: `### Requirement: On the phone a riding bead glides with the fill`
- TO: `### Requirement: On the phone a riding bead keeps pace with the fill`

## MODIFIED Requirements
### Requirement: The ring moves smoothly
The session ring and the preparation ring SHALL move one device pixel at a time, as smoothly as the screen can show, and the app SHALL wake up for the ring only when it reaches its next pixel: core counts one step per device pixel of each ring's circumference and says how long it is until the next step; between two steps the app neither draws the ring nor looks at it.

#### Scenario: The ring wakes at its next pixel
- **WHEN** a 10 minute Timer runs with a ring of 1600 device pixels and 10 seconds of preparation with a small ring of 200 pixels
- **THEN** 4 s into the preparation the next wake is in 50 ms; at 10 s, before the tick moves the session on, it is when the session's first step is due (375 ms), and none once a late tick let that pass too; a full ring waits for its tick without a wake; 1 s into the session (11 s in all) it is in 125 ms; with a ring of 1606 pixels every wake lands on a new step (rounded up to whole milliseconds, never 0); a 1 s preparation wakes no faster than every 16 ms; paused, overtime, stopped and in a stopwatch there is none
- **TEST** `meditate-core/src/session/mod.rs::the_ring_wakes_at_its_next_pixel`

#### Scenario: A sharper screen gets more steps
- **WHEN** the same 10 minute Timer is 1 s into the session, once with a ring of 1600 device pixels and once with 3200
- **THEN** the ring is filled to 2/1600 and to 5/3200 of its length
- **TEST** `meditate-core/src/session/mod.rs::the_ring_has_a_step_per_pixel`

#### Scenario: Each screen measures its ring
- **WHEN** the laptop's 300 px ring is drawn at a scale of 1, 1.5 and 2, and the phone's ring is 320 px wide at a scale factor of 2.625 and 220 px at 2
- **THEN** the laptop's ring has about 804, 1206 and 1608 device pixels and its preparation ring about 113, 170 and 226; the phone's about 2276 and 1106, its preparation ring about 297 and 226
- **TEST** `meditate-core/src/session/mod.rs::the_ring_counts_its_pixels`

#### Scenario: The phone draws the ring core measures
- **WHEN** the phone's ring is drawn
- **THEN** its track sits core's 22 px inside the ring and its preparation ring has core's 18 px radius, and the app counts its pixels from the ring's own width and the screen's scale factor
- **TEST** `meditate-android/src/app.rs::the_ring_counts_its_pixels`

#### Scenario: The laptop sleeps between steps
- **WHEN** a Timer countdown runs on the laptop
- **THEN** a step due before the next quarter-second look wakes the ring on a timer set to core's next step (later steps that look catches), never on the frame clock; no wake before the page shows, and none once it is hidden
- **TEST** `meditate-gtk/src/window/imp.rs::the_ring_sleeps_between_its_steps`

#### Scenario: The phone sleeps between steps
- **WHEN** a Timer countdown runs on the phone
- **THEN** a step due before the next 200 ms tick wakes a one-shot timer set to core's next step that updates only the ring (later steps the tick catches), none while the app is in the background, and the ring, its preparation ring and its beads have no animation
- **TEST** `meditate-android/src/app.rs::the_ring_sleeps_between_its_steps`

#### Scenario: Less work on the Librem 5
- **WHEN** a 10 minute Timer runs on the Librem 5
- **THEN** the frame clock runs only for the frames that draw (`GDK_DEBUG=frames`), and the app takes about half of the 9 % of a core it took before
- **MANUAL** CPU and frames need the real phone

#### Scenario: How it looks
- **WHEN** a 2 minute Timer with 10 seconds of preparation runs on the FP5 and on the laptop
- **THEN** both rings move as smoothly as the Box Breath dot, and pause, resume and the end still look right
- **MANUAL** motion on a real screen; a person checks the FP5 (release-type build) and the laptop

### Requirement: The ring moves in steps too small to see
The ring's fill, its preparation ring and a bead riding the fill (once the fill reached the bead's time) SHALL move in steps of one device pixel of their circumference, rounded down, and both apps SHALL build and draw the ring and its counters again only when a step, a bell, a pause or the phase changed them.

#### Scenario: A 1 hour ring holds still between steps
- **WHEN** a 1 hour Timer countdown with a bell every 5 seconds and a ring of 2000 device pixels has run 15:00, then 15:01, then 15:02
- **THEN** at 15:00 and 15:01 the ring is the same, filled 500 of 2000 steps; at 15:02 it is filled 501 of 2000
- **TEST** `meditate-core/src/session/mod.rs::a_long_ring_holds_still_between_steps`

#### Scenario: A random bell's bead rides the stepped fill
- **WHEN** a ring of 2000 device pixels: a 1 hour Timer has a bell every 10 minutes give or take 1 minute, and 9:10 has passed without its first ring; and a 50 minute Timer has a bell whose earliest first ring is at 16:41, seen at 16:40.5, 16:41.1 and 16:43
- **THEN** in the first its bead sits exactly at the front of the fill; in the second it stays at 16:41 while the fill's step is still below that time (16:40.5 and 16:41.1), never earlier, and at 16:43 it sits at the front of the fill
- **AND** a 2 hour Timer stopped a second before its end shows a ring one step short of full, not a complete one
- **TEST** `meditate-core/src/session/mod.rs::a_long_ring_holds_still_between_steps`

#### Scenario: The quick check changes exactly when the ring or its counters do
- **WHEN** a Timer countdown with a 10 second preparation and a bell every 5 seconds is checked within one step, across a step, when its preparation ends, when a bell rings, when it is paused, when it reaches its end and when it is stopped
- **THEN** the quick check stays the same within the step and changes at each of the others, and it says the ring moves only while running or preparing and not paused
- **TEST** `meditate-core/src/session/mod.rs::the_ring_check_changes_with_the_ring`

#### Scenario: A new session on the phone draws its own beads
- **WHEN** a session with bells is discarded within its first second and a session with other bells starts
- **THEN** the phone shows the new session's beads at once
- **TEST** `meditate-android/src/app.rs::a_new_session_brings_its_own_ring`

#### Scenario: A long session costs little on the Librem 5
- **WHEN** a 1 hour Timer countdown runs on the Librem 5, once with a bell every 5 seconds and once without bells, and Meditate is measured with `top` for 30 seconds
- **THEN** both stay far below the 60 % and 98 % of one core measured before, and a 1 minute ring still moves smoothly
- **MANUAL** load and smoothness on the device; Claude reads `top` over SSH, Janek watches the ring

### Requirement: On the phone a riding bead keeps pace with the fill
On Android a random bell's hollow bead riding the front of the fill SHALL move with the fill's arc, one pixel step at a time, not jump on each tick.

#### Scenario: The riding bead keeps pace with the arc
- **WHEN** a session with a bell every 5 seconds, spread on, runs on the Fairphone 5 and a bead rides the fill
- **THEN** the bead moves as smoothly as the arc's front and stays on it
- **TEST** MANUAL on the Fairphone 5 (the Slint ring cannot be drawn on the host)
