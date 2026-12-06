## ADDED Requirements
### Requirement: Linux withdraws "Meditation Complete" when the user is back
On Linux, the "Meditation Complete" notification SHALL be withdrawn when the window becomes active again, which every next Start needs, as the phone withdraws it on its return.

#### Scenario: A session ends while another window has the focus
- **WHEN** a session ends while Meditate's window isn't active, the notification shows, and the user clicks into Meditate's window
- **THEN** the notification leaves GNOME's notification list
- **MANUAL** on the GNOME desktop: no test can read the shell's notification list
