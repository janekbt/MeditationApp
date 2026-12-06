## ADDED Requirements
### Requirement: A held number in Linux Preferences is saved once it rests
On Linux, Daily goal and the lead-in Length SHALL save their value once it has rested for 400 ms, and at once when Preferences closes with a value still waiting, so holding + writes one synced change instead of one per step.

#### Scenario: Holding + on Daily goal
- **WHEN** Daily goal is stepped from 20 to 40 one step after another, faster than 400 ms apart
- **THEN** nothing is written while it moves, and once it rests one setting change with 40 is written
- **TEST** `meditate-gtk/src/preferences.rs::a_held_number_is_saved_once_it_rests`

#### Scenario: Preferences closed while the length still moves
- **WHEN** the lead-in Length is changed to 1.50 and Preferences is closed within 400 ms
- **THEN** 1.50 s is saved, once
- **TEST** `meditate-gtk/src/preferences.rs::a_held_number_is_saved_once_it_rests`
