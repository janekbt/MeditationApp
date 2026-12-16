## ADDED Requirements

### Requirement: Preferences open as a list of pages
Preferences SHALL open as one list of rows, each a page name with a ">" and no subtitle, that opens that page over the list, Back returning to the list: on Android General, Appearance, Sound, Nextcloud Sync, Data, Experimental, About; on Linux General, Appearance, Sound, Nextcloud Sync, Data.

#### Scenario: The list on Android
- **WHEN** Preferences is opened on the phone
- **THEN** it shows only the seven rows General, Appearance, Sound, Nextcloud Sync, Data, Experimental, About, in that order, with no setting on it
- **TEST** `meditate-android/src/app.rs::preferences_open_as_a_list_of_pages`

#### Scenario: Each Android row opens its page
- **WHEN** each row is tapped in turn and Back pressed after each
- **THEN** General holds Language and the daily goal; Appearance the accent colours and Black Session Screen; Sound the alarm channel and the Bluetooth lead-in; Nextcloud Sync the sync account; Data export and the three imports, then Danger Zone; Experimental Void-Controls; About the version, links and Diagnostics; each page is titled with its row's name and Back shows the list again
- **TEST** `meditate-android/src/app.rs::preferences_open_as_a_list_of_pages`

#### Scenario: The list and its pages on Linux
- **WHEN** Preferences is opened on Linux and each row activated in turn
- **THEN** the dialog shows only General, Appearance, Sound, Nextcloud Sync and Data; General holds the language choice and Statistics, Appearance Black Session Screen, Sound Bluetooth, Nextcloud Sync the sync group, Data Backup, Migrate and Danger Zone; each subpage is titled with its row's name
- **TEST** `meditate-gtk/src/preferences.rs::preferences_open_as_a_list_of_pages`

#### Scenario: The sync status opens the Nextcloud Sync page
- **WHEN** the sync status's Preferences button is pressed; then, with the password missing, its Enter Password button
- **THEN** Preferences opens with the Nextcloud Sync page on top of the list, and Back from it shows the list; on Linux the WebDAV URL field (or App password field) is the chosen one, with no cursor and nothing selected
- **TEST** `meditate-gtk/src/preferences.rs::the_sync_status_opens_the_sync_page`; `meditate-android/src/app.rs::the_sync_status_opens_the_sync_page`

#### Scenario: Leaving the Nextcloud Sync page with a typed password on Android
- **WHEN** a password is typed on the Nextcloud Sync page and not saved, and the page is left with Back
- **THEN** the typed password is dropped; opening the page again shows the field empty
- **TEST** `meditate-android/src/app.rs::leaving_the_sync_page_drops_a_typed_password`

#### Scenario: A page opens at its top after another was scrolled on Android
- **WHEN** the Sound page is scrolled down to Test, Back is pressed and General is opened
- **THEN** General shows from its top
- **TEST** `meditate-android/src/app.rs::preferences_open_as_a_list_of_pages`

#### Scenario: Leaving the Sound page while the Test plays
- **WHEN** Test is pressed on the Sound page and the page is left with Back before the sound ends
- **THEN** the sound stops, in both apps
- **TEST** `meditate-gtk/src/preferences.rs::leaving_the_sound_page_stops_the_test`; `meditate-android/src/app.rs::leaving_the_sound_page_stops_the_test`

#### Scenario: The list and the pages at phone width
- **WHEN** Preferences and each page are opened at 360 px in German and in Russian
- **THEN** every row name and every text on the pages shows in full
- **MANUAL** screenshots on the API 35 emulator: layout needs a render.

## MODIFIED Requirements

### Requirement: Preferences hold the Bluetooth lead-in
Preferences SHALL have a "Bluetooth" group on the Sound page, on Android below "Bells", with the explanation under its heading, the switch "Wake-up Lead-in for Bluetooth" (off until set), "Length (Seconds)" from 0.10 to 5.00 in 0.01 steps (0.10 until set, shown only while the switch is on) and a "Test" row with a "Play" button; both values sync.

#### Scenario: The values until set and after
- **WHEN** neither key was written; the switch is set on; the length is set to 1.234 s, 1.235 s, 0.05 s, 7 s; the stored length is text; only the first attempt's `bluetooth_lead_in` is "true"
- **THEN** off and 100 ms; on; 1230 ms, 1240 ms, 100 ms, 5000 ms; 100 ms; still off
- **TEST** `meditate-core/src/settings_keys.rs::the_lead_in_is_off_and_a_tenth_of_a_second_until_set`

#### Scenario: A length typed with more decimals is rounded once
- **WHEN** the length is set to 0.1049 s, then 0.105 s, then 1.005 s
- **THEN** it is stored as 100 ms, then 110 ms, then 1010 ms
- **TEST** `meditate-core/src/settings_keys.rs::a_typed_lead_in_length_is_rounded_once`

#### Scenario: The group on Android
- **WHEN** the Sound page is opened
- **THEN** the Bluetooth group follows Bells and holds the explanation, the switch, the length stepper with two decimals revealed by the switch, and Test; each control saves through the synced settings and shows the stored value again after a failed save
- **TEST** `meditate-android/src/app.rs::the_bluetooth_group_holds_the_lead_in`; **MANUAL** at 360 px in German, "5,00" fits

#### Scenario: The group on Linux
- **WHEN** the Sound page is opened on Linux
- **THEN** it holds the Bluetooth group with the explanation as its description, a switch row, a spin row 0.10 to 5.00 with two digits, insensitive while the switch is off, and a Test row with a Play button
- **TEST** `meditate-gtk/src/preferences.rs::the_bluetooth_group_holds_the_lead_in`

### Requirement: Preferences hold the Void-Controls on Android
Android Preferences SHALL have an Experimental page with the explanation and the switch "Void-Controls", off until set; the value syncs.

#### Scenario: The value until set and after
- **WHEN** the key was never written; then the switch is set on
- **THEN** off; on
- **TEST** `meditate-core/src/settings_keys.rs::void_controls_are_off_until_set`

#### Scenario: The group on Android
- **WHEN** the Experimental page is opened
- **THEN** it holds the explanation and the switch; the switch saves through the synced settings and shows the stored value again after a failed save
- **TEST** `meditate-android/src/app.rs::the_experimental_group_holds_the_void_controls`; **MANUAL** at 360 px in German the explanation shows in full

### Requirement: The Danger Zone comes last in Preferences
In both apps the Danger Zone SHALL be the last group on the Data page.

#### Scenario: Scrolling to the end of the Data page
- **WHEN** the user opens the Data page on the phone or on Linux and scrolls to the end
- **THEN** the last group is the Danger Zone with "Delete all sessions"
- **TEST** `meditate-android/src/app.rs::preferences_open_as_a_list_of_pages`; `meditate-gtk/src/preferences.rs::preferences_open_as_a_list_of_pages`

### Requirement: Preferences hold the black session screen switch
Preferences SHALL have, on the Appearance page, the switch "Black Session Screen" with the subtitle "Off: the session screen follows the light or dark theme", on until set; the value syncs.

#### Scenario: The value until set and after
- **WHEN** the key was never written; then the switch is set off
- **THEN** on; off
- **TEST** `meditate-core/src/settings_keys.rs::the_session_screen_is_black_until_set`

#### Scenario: The switch on Android
- **WHEN** the Appearance page is opened on the phone
- **THEN** it holds the accent colours and below them the switch with its subtitle; the switch saves through the synced settings and shows the stored value again after a failed save
- **TEST** `meditate-android/src/app.rs::the_appearance_group_holds_the_black_session_switch`; **MANUAL** at 360 px in German the subtitle shows in full

#### Scenario: The switch on Linux
- **WHEN** the Appearance page is opened on Linux and the switch is set off
- **THEN** the page holds the switch row with its subtitle, on; after the tap the stored value is off
- **TEST** `meditate-gtk/src/preferences.rs::the_appearance_group_holds_the_black_session_switch`

## REMOVED Requirements

### Requirement: Linux Preferences are one page
**Reason**: the maintainer chose subpages in both apps (2026-12-16).
**Migration**: "Preferences open as a list of pages"; the sync-status entry moves to its scenario "The sync status opens the Nextcloud Sync page".
