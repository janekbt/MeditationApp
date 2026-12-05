## ADDED Requirements

### Requirement: The user's alarm step comes back after the bells
On Android, the first bell that raises a stream SHALL remember the user's step, and once the stream's last bell ends SHALL put it back, but only while the stream is still at the step the app set.

#### Scenario: A bell raises and ends
- **WHEN** the alarm is at step 3, a bell needing step 6 starts and ends
- **THEN** step 3 is saved before step 6 is set, and step 3 is set again at the end
- **TEST** `meditate-android/src/alarm_volume.rs::the_users_step_comes_back_after_the_bell`

#### Scenario: The user moves the volume while a bell rings
- **WHEN** a bell set step 6 and the user moves the stream to step 4 before it ends
- **THEN** the app no longer sets the stream while it rings, and leaves step 4 at the end
- **TEST** `meditate-android/src/alarm_volume.rs::a_step_the_user_moved_stays`

#### Scenario: The app died while a bell rang
- **WHEN** the app starts and the stream is still at the step the app saved as set, with the user's step saved
- **THEN** the user's step is put back; when the stream is elsewhere, nothing changes
- **TEST** `meditate-android/src/alarm_volume.rs::a_crash_leftover_is_put_back_at_start`

#### Scenario: A crash leftover is not taken for the user's step
- **WHEN** a bell raises while the stream is still at a step a crashed run set
- **THEN** the step saved from that run stays the one put back
- **TEST** `meditate-android/src/alarm_volume.rs::a_leftover_set_step_is_not_saved_as_the_users`

#### Scenario: Media moves to another output while a bell rings
- **WHEN** a bell plays as media and the headphones are unplugged while it rings
- **THEN** the app stops setting the stream until the bells end
- **TEST** `meditate-android/src/alarm_volume.rs::an_output_change_takes_the_stream_over`
