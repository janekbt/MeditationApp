## ADDED Requirements
### Requirement: A held bell time on Linux is saved once it rests
On Linux, the bell page's Time, Jitter and Step rows SHALL save once the number has rested for 400 ms (a switch between s and min included), and at once when the page closes or a chooser opens on it with a number still waiting.

#### Scenario: Holding + on an interval bell's Time
- **WHEN** an interval bell's Time is stepped from 5 to 15 faster than 400 ms apart, then rests
- **THEN** the bell is written once, with 15, and the Setup page is told once
- **TEST** `meditate-gtk/src/bells.rs::a_held_bell_time_is_saved_once_it_rests`

#### Scenario: The page closed while the number still moves
- **WHEN** Time is changed and the page is left within 400 ms
- **THEN** the new Time is saved
- **TEST** `meditate-gtk/src/bells.rs::a_held_bell_time_is_saved_once_it_rests`
