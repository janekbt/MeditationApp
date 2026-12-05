## MODIFIED Requirements
### Requirement: A bell preview stops when its editor closes and never shows a silent Stop
On the phone, a bell preview SHALL play only while its editor is open and a sound actually plays, with "Playback failed" when it cannot.

#### Scenario: Back pressed during a volume preview
- **WHEN** the user drags Volume in the interval-bell editor and presses the phone's Back
- **THEN** the bell stops and the editor closes as with Cancel
- **TEST** `meditate-android/src/app.rs::back_runs_each_pages_own_close`

#### Scenario: A sound whose file hasn't arrived yet
- **WHEN** the user taps Play on a sound or pattern that cannot play
- **THEN** "Playback failed" shows and the row keeps its Play button
- **TEST** `meditate-android/src/app.rs::a_preview_that_cannot_play_says_so`

#### Scenario: A preview cut short shows Play again
- **WHEN** a volume or sound-chooser preview stops before its end because headphones were plugged in or pulled
- **THEN** its Stop turns back into Play within a quarter second, not only after the sound's length; a preview that ends on its own reverts the same way, at the latest after its length
- **TEST** `meditate-android/src/app.rs::a_preview_cut_short_shows_play_again`

#### Scenario: Seen on the phone
- **WHEN** the maintainer drags Volume and presses Back; plays a long preview and plugs in or pulls headphones
- **THEN** the sound stops at once; the preview stops and its button shows Play again
- **MANUAL** sound needs a speaker
