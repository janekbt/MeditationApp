## ADDED Requirements

### Requirement: A WAV bell imported on the phone stays a WAV
A bell sound imported on the phone SHALL be stored under the extension and type of what it holds: a WAV or OGG file as itself, anything else converted to OGG.

#### Scenario: A WAV, an OGG and an MP3 bell
- **WHEN** the phone imports "Chime.wav", "Bowl.ogg" and "Gong.mp3" as bell sounds
- **THEN** they are stored as `<uuid>.wav` with type `audio/wav`, `<uuid>.ogg` with `audio/ogg` and `<uuid>.ogg` with `audio/ogg`, and a guided "Talk.wav" is stored as `<uuid>.ogg`
- **TEST** `meditate-android/src/app.rs::a_wav_bell_import_keeps_its_wav_name`

#### Scenario: The WAV bell plays and syncs
- **WHEN** a WAV bell imported on the phone is previewed there and on a synced laptop
- **THEN** it plays on both
- **MANUAL** on the FP5 with a WAV file and a synced Linux app: audio playback can't run on the host

### Requirement: Deleting a sound stops its preview
Deleting a bell sound that is previewing SHALL stop the preview, in both apps.

#### Scenario: Delete while it plays
- **WHEN** sound "a" is previewing and "a" is deleted, or sound "b" is previewing and "a" is deleted
- **THEN** the preview of "a" stops and its button shows Play; the preview of "b" keeps playing
- **TEST** `meditate-core/src/preview.rs::deleting_a_sound_stops_only_its_own_preview`

#### Scenario: Linux stops it before the delete, also after the list was rebuilt
- **WHEN** the user previews a sound, renames another one (the list rebuilds), and deletes the previewing sound
- **THEN** its preview is stopped first, also when the delete then fails
- **TEST** `meditate-gtk/src/sounds.rs::the_sound_delete_stops_its_preview_first`

#### Scenario: The phone stops it before the delete
- **WHEN** the user confirms deleting a sound on the phone
- **THEN** its preview is stopped first, also when the delete then fails
- **TEST** `meditate-android/src/app.rs::a_deleted_bell_takes_its_file`

### Requirement: An audio import that fails says so in plain words
When importing a bell sound or a guided file fails for an unexpected reason, both apps SHALL show "Import failed" and keep the technical message for Diagnostics.

#### Scenario: GStreamer refuses the file (Linux)
- **WHEN** a bell or guided import, or the guided picker's check, fails with an unexpected error, or its worker dies
- **THEN** the toast says "Import failed" with no technical text, and a file without audio still says "This file has no audio track"
- **TEST** `meditate-gtk/src/sound.rs::an_unexpected_audio_error_says_import_failed`
