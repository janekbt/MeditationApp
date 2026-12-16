## ADDED Requirements

### Requirement: Copies of picked files don't pile up on the phone
The phone SHALL keep, per folder, only the latest accepted pick's copy and copies changed within 10 minutes of now, and after a restart only the latter or a folder's copies whose pick still waits.

#### Scenario: Copies of earlier picks are gone after a restart
- **WHEN** copies of picked files of several types, older than 10 minutes, lie in app storage and the app starts
- **THEN** they are deleted
- **AND** imported guided files and bell sounds stay
- **TEST** `meditate-android/src/app.rs::picked_copies_go_at_startup`

#### Scenario: A pick that finished while the app was closed keeps its copy
- **WHEN** Android closed the app during a pick, the pick's copy was written, and the app starts again
- **THEN** that folder's copy stays and the pick is taken as usual
- **TEST** `meditate-android/src/app.rs::a_waiting_pick_keeps_its_copy_at_startup`

#### Scenario: A new pick drops older copies
- **WHEN** an MP3 was opened more than 10 minutes ago and an OGG is opened now
- **THEN** the MP3's copy goes and the OGG is the selection
- **AND** a copy an earlier pick is still writing (its screen was left with Back) stays
- **TEST** `meditate-android/src/app.rs::a_new_pick_drops_the_older_copies`

#### Scenario: A copy still being written at the start stays
- **WHEN** Android closed the app during a pick and the app's screen starts while the picked file is still being copied
- **THEN** that copy stays, and the pick is taken once it is done
- **TEST** `meditate-android/src/app.rs::a_fresh_copy_stays_at_startup`

#### Scenario: A refused pick of the same type keeps the selection
- **WHEN** an MP3 is selected and the next picked MP3 has no audio or can't be copied
- **THEN** the first MP3 stays selected, its copy is unchanged and still plays
- **AND** the refused file leaves no copy
- **TEST** `meditate-android/src/app.rs::drop_files_take_one_path_and_report_failures`

#### Scenario: Another type's copy goes only with an accepted pick
- **WHEN** an MP3 is selected and the next picked file is refused
- **THEN** the MP3's copy stays
- **TEST** `meditate-android/src/app.rs::only_an_accepted_pick_drops_older_copies`

#### Scenario: A screen rebuild keeps the copy in use
- **WHEN** the app's screen is rebuilt while an opened file is selected
- **THEN** its copy stays and it still plays
- **TEST** `meditate-android/src/app.rs::startup_clears_what_interrupted_imports_left`
