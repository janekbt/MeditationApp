## ADDED Requirements

### Requirement: A pattern preview that can't vibrate says so
On the phone, a pattern preview SHALL say "Playback failed" and show Play when the phone did not vibrate, as on a device without a vibrator.

#### Scenario: A tablet without a vibrator
- **WHEN** the user taps Play on a pattern on a device whose vibrator refuses the pattern
- **THEN** "Playback failed" shows and the row shows Play, not Stop
- **TEST** `meditate-android/src/app.rs::a_preview_that_cannot_play_says_so`
