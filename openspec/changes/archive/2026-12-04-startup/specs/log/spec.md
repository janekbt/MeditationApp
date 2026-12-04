## ADDED Requirements

### Requirement: A crashed session that can't be saved is kept and said
When the session left by a crash can't be saved at startup, the app SHALL keep it, say "The session from before the crash couldn't be saved. Meditate tries again at the next start.", and save it at the next start or when the next session starts.

#### Scenario: Saving the rescued session fails
- **WHEN** saving the crashed session fails at startup
- **THEN** the database opens, the notice is returned and the session is still kept
- **AND** at the next start without the failure, it lands in the Log
- **TEST** `meditate-core/src/startup.rs::a_failed_rescue_keeps_the_session_for_the_next_start`

#### Scenario: A new session starts before the next start
- **WHEN** a kept session from a crash exists and a new session writes its first heartbeat
- **THEN** the kept session lands in the Log first, and the new one is tracked
- **TEST** `meditate-core/src/db/session_in_progress.rs::a_new_session_saves_a_kept_one_first`

#### Scenario: Another session is discarded while one is kept
- **WHEN** a session kept from a crash exists and another session is discarded or ends at 0 s
- **THEN** the kept session is still there to be saved
- **TEST** `meditate-core/src/db/session_in_progress.rs::a_discard_leaves_a_kept_session`

#### Scenario: The time zone changes during a session
- **WHEN** the device's time zone changes while a session runs, then the session is saved or discarded
- **THEN** it keeps the start time it began with, at most one Log entry exists for it, and nothing is recovered at the next start
- **TEST** `meditate-android/src/app.rs::a_session_keeps_the_start_text_of_its_start`
- **TEST** `meditate-gtk/src/timer/mod.rs::a_session_keeps_the_start_text_of_its_start`

#### Scenario: The phone rebuilds its screen with a session on it
- **WHEN** the phone rebuilds its screen in the same process while a session runs or waits on its Done page
- **THEN** that session lands in the Log with the recovery notice and its Undo, as after a crash
- **TEST** `meditate-core/src/startup.rs::a_rebuilt_screen_saves_the_session_its_old_screen_held`

#### Scenario: The rescue on a rebuilt screen fails
- **WHEN** saving the old screen's session fails on the rebuild, and a new session starts in the same process
- **THEN** the new session saves the old one to the Log first, it is never overwritten
- **TEST** `meditate-core/src/startup.rs::a_rebuilt_screen_whose_rescue_failed_keeps_the_old_session`
