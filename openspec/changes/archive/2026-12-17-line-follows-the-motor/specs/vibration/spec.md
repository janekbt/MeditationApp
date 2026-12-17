## ADDED Requirements

### Requirement: A Line pattern changes its strength smoothly
Playback of a Line pattern SHALL change its strength every 40 ms to the exact value of the drawn line at that moment, on every device, and play a value below 5 % (half a grid step) as off, as a 0 % bar.

#### Scenario: A slow rise between two points
- **WHEN** a 10 s Line pattern with points 30 % and 100 % plays
- **THEN** each 40 ms piece plays the line's value at its middle, not a value rounded to 10 %
- **TEST** `meditate-core/src/vibration.rs::a_line_plays_its_exact_value_every_40_ms`

#### Scenario: A length that 40 ms does not divide
- **WHEN** a 950 ms Line pattern with points 0 % and 100 % plays
- **THEN** its pieces last 40 ms give or take 1 ms and add up to exactly 950 ms
- **TEST** `meditate-core/src/vibration.rs::a_line_keeps_its_exact_length`

#### Scenario: A line through zero, also on a phone that can only buzz fully
- **WHEN** a 10 s Line pattern 100 %, 0 %, 100 % plays, with or without the Librem 5 profile
- **THEN** it is off for about half a second around the dip, where the line is below 5 %
- **TEST** `meditate-core/src/vibration.rs::a_line_is_off_where_it_dips_to_zero`

#### Scenario: A long Line pattern handed from one call to the next
- **WHEN** a 10 s Line pattern plays on Linux, where each call to the vibration service holds at most ten pieces
- **THEN** each next call starts while the one before still has 200 ms to play, so a late call leaves no gap
- **TEST** `meditate-core/src/vibration.rs::a_long_line_hands_over_with_200_ms_to_spare`

#### Scenario: On the Librem 5
- **WHEN** the 10 s pattern 30 %, 100 % previews on a Librem 5, and plays as a session's end bell with the screen locked
- **THEN** the motor speeds up and slows down evenly, with no felt steps
- **MANUAL** feedbackd and the motor exist only on the phone; measure the motor speed with the phone's microphone and feel it

### Requirement: The Librem 5 plays every strength above zero
On a Librem 5, playback SHALL play every strength it does not play as off at 28 % plus 72 % of it, where its motor turns; other devices play the strength unchanged.

#### Scenario: A 10 % bar and a 0 % bar on the Librem 5
- **WHEN** a Bar pattern with points 10 %, 0 %, 100 % plays on a Librem 5
- **THEN** it plays 35.2 %, off, 100 %
- **TEST** `meditate-core/src/vibration.rs::the_librem_lifts_every_strength_above_zero`

#### Scenario: The same pattern on any other device
- **WHEN** the same pattern plays on a phone without a profile
- **THEN** it plays 10 %, off, 100 %
- **TEST** `meditate-core/src/vibration.rs::other_devices_play_the_strength_unchanged`

#### Scenario: Which machine is a Librem 5
- **WHEN** the kernel names the machine "Purism Librem 5r4", "Purism Librem 5 Evergreen", "Pine64 PinePhone", or nothing
- **THEN** the first two play with the Librem 5 profile, the others without
- **TEST** `meditate-core/src/vibration.rs::the_librem_is_recognised_by_its_machine_name`

#### Scenario: A rise from zero on the Librem 5
- **WHEN** a 4 s Line pattern 0 %, 100 %, 0 % previews on a Librem 5
- **THEN** the motor is felt from the start of the rise to the end of the fall, without a jolt
- **MANUAL** feedbackd and the motor exist only on the phone; measure with the phone's microphone and feel it
