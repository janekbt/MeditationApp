## ADDED Requirements
### Requirement: A paused Box Breath on Linux draws nothing
On Linux, a paused Box Breath session SHALL stop redrawing its square and labels, and SHALL go on drawing from where it is when resumed.

#### Scenario: Pause, wait, resume
- **WHEN** a Box Breath session is paused, and later resumed
- **THEN** while paused no frame is drawn; after Resume the square and the phase labels move again from the paused point
- **MANUAL** on the Librem 5: pause a Box Breath session for a minute; `top` shows Meditate near 0 % CPU, and Resume moves the dot on from where it stopped (host tests show no window, so no frame clock runs there)
