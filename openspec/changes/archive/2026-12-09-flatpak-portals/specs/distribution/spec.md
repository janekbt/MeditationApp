## ADDED Requirements
### Requirement: The Linux app asks only for what no portal gives
The Linux app's Flatpak manifest SHALL grant no bus name that a portal or Flatpak's own defaults already cover.

#### Scenario: Media control, notification and password without the dropped grants
- **WHEN** the beta Flatpak runs without the MPRIS, Secret Service and notification bus names, and a session ends while its window is not focused
- **THEN** the running session shows in the desktop's media control, its end shows the notification, and the Nextcloud password is kept after a restart
- **MANUAL** Janek on the laptop, with a temporary user override; only an installed Flatpak on a real desktop shows what its sandbox lets through
