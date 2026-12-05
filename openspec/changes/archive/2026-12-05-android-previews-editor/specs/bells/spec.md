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

#### Scenario: A volume bell whose file hasn't arrived yet
- **WHEN** the user releases a bell's Volume slider and its sound cannot play
- **THEN** "Playback failed" shows and the row shows no Stop
- **TEST** `meditate-android/src/app.rs::a_volume_preview_that_cannot_play_says_so`

#### Scenario: A preview cut short shows Play again
- **WHEN** a volume or sound-chooser preview stops before its end because headphones were plugged in or pulled
- **THEN** its Stop turns back into Play within a quarter second, not only after the sound's length; a preview that ends on its own reverts the same way, at the latest after its length
- **TEST** `meditate-android/src/app.rs::a_preview_cut_short_shows_play_again`

#### Scenario: Seen on the phone
- **WHEN** the maintainer drags Volume and presses Back; plays a long preview and plugs in or pulls headphones
- **THEN** the sound stops at once; the preview stops and its button shows Play again
- **MANUAL** sound needs a speaker

## ADDED Requirements
### Requirement: One sound preview at a time on the phone
On the phone, starting a sound preview in the sound chooser or on a Volume row SHALL stop the other one and take away its Stop.

#### Scenario: A chooser sound previews while a Volume row rings
- **WHEN** a Volume row's bell rings in the interval bell editor and the user opens its sound chooser and previews a sound
- **THEN** only the chooser's sound plays, and the Volume row no longer shows Stop
- **TEST** `meditate-android/src/app.rs::previews_on_one_output_stop_each_other`
