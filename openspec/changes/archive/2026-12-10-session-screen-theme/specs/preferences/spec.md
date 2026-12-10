## ADDED Requirements
### Requirement: Preferences hold the black session screen switch
Preferences SHALL have, in the "Appearance" group, the switch "Black Session Screen" with the subtitle "Off: the session screen follows the light or dark theme", on until set; the value syncs.

#### Scenario: The value until set and after
- **WHEN** the key was never written; then the switch is set off
- **THEN** on; off
- **TEST** `meditate-core/src/settings_keys.rs::the_session_screen_is_black_until_set`

#### Scenario: The switch on Android
- **WHEN** Preferences is opened on the phone
- **THEN** the Appearance group holds the accent colours and below them the switch with its subtitle; the switch saves through the synced settings and shows the stored value again after a failed save
- **TEST** `meditate-android/src/app.rs::the_appearance_group_holds_the_black_session_switch`; **MANUAL** at 360 px in German the subtitle shows in full

#### Scenario: The switch on Linux
- **WHEN** Preferences is opened on Linux and the switch is set off
- **THEN** the first titled group is Appearance with the switch row and its subtitle, on; after the tap the stored value is off
- **TEST** `meditate-gtk/src/preferences.rs::the_appearance_group_holds_the_black_session_switch`

## MODIFIED Requirements
### Requirement: Linux Preferences are one page
On Linux, Preferences SHALL show every group on one page without tabs, in this order: the language choice, Appearance, Statistics, Bluetooth, Backup, Migrate, Nextcloud Sync, Danger Zone. Opened from the sync status in the headerbar, it SHALL open scrolled to Nextcloud Sync (to the WebDAV URL field, or to the App password field for Enter Password), with no cursor in a field and nothing selected.

#### Scenario: Preferences opened from the menu
- **WHEN** Preferences is opened from the main menu on Linux
- **THEN** there are no tabs; the page starts with the language choice and Appearance, and scrolling down shows Statistics, Bluetooth, Backup, Migrate, Nextcloud Sync and Danger Zone, each working as before
- **MANUAL** Janek on the laptop: the preferences dialog only renders in a running app

#### Scenario: Preferences opened from the sync status
- **WHEN** the sync status in the headerbar is clicked and its Preferences button pressed; then again with the password missing and its Enter Password button pressed
- **THEN** the dialog opens scrolled to Nextcloud Sync, with no cursor in any field and nothing selected
- **MANUAL** Janek on the laptop: scrolling only happens in a running app
