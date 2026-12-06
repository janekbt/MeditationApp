## ADDED Requirements
### Requirement: Linux export, import and Delete All keep the window drawing
On Linux, CSV export, both imports and Delete All SHALL run without blocking the window, with the window drawn but taking no clicks while a file is read or the database written, refusing to close while it writes, and SHALL report as before.

#### Scenario: A second click while a job runs
- **WHEN** Delete All (or an import, or Export) writes, and the user clicks anything in the window or tries to close it
- **THEN** nothing reacts until the job has ended; then the window works again
- **TEST** `meditate-gtk/src/preferences.rs::the_data_buttons_wait_for_a_running_job`

#### Scenario: A long import on the Librem 5
- **WHEN** a CSV of several thousand sessions is imported on the Librem 5
- **THEN** the window keeps drawing (grey, never "not responding") until "Imported N sessions" shows
- **MANUAL** on the Librem 5: the hitch only shows on its eMMC

#### Scenario: Closing the window while an import writes
- **WHEN** Delete All (or an import) writes and the window's close is pressed
- **THEN** the window stays (grey) until the job has ended and shows its message; a close after that closes it
- **TEST** `meditate-gtk/src/preferences.rs::the_data_buttons_wait_for_a_running_job`
