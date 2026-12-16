## MODIFIED Requirements

### Requirement: The user can choose the app's language
Each app SHALL show its text in the language picked in Preferences on that device, or in the system language while System is picked.

#### Scenario: The choice stays on this device
- **WHEN** German is picked, and later System; or a code no app bundles is stored
- **THEN** the device reads German, then System, and System for the unknown code, and no sync event was written
- **TEST** `meditate-core/src/settings_keys.rs::a_language_choice_stays_on_this_device`

#### Scenario: The choice is known before the app opens
- **WHEN** the app starts with German picked, or for the first time with no database yet
- **THEN** it reads German, or System, before any window or text exists, and the database is left unchanged
- **TEST** `meditate-core/src/startup.rs::the_language_is_read_before_the_app_opens`

#### Scenario: Every Linux translation can be picked
- **WHEN** the Language row lists its options
- **THEN** it offers System, English and each of the Linux app's nine catalogs, each named in its own language
- **TEST** `meditate-gtk/src/i18n.rs::every_linux_translation_can_be_picked`

#### Scenario: Every Android translation can be picked
- **WHEN** the Language chooser lists its options
- **THEN** it offers System, English and each of the Android app's nine catalogs
- **TEST** `meditate-android/src/app.rs::every_android_translation_can_be_picked`

#### Scenario: A Linux restart starts from the system's language
- **WHEN** the Linux app ran with a picked language while the system says "de_DE:en", or says nothing, and restarts
- **THEN** the restarted app gets "de_DE:en", or no language setting, so the language picked now applies, System too
- **TEST** `meditate-gtk/src/main.rs::a_restart_hands_back_the_system_language`

#### Scenario: Android picks the chosen translation and its formats
- **WHEN** the Android app starts on a phone set to English (UK) with Monday as first day, with Deutsch or Português (Brasil) picked; or on a Russian phone with English picked
- **THEN** it selects de and formats as German in the UK with Monday kept, pt_BR as Portuguese in Brazil with Monday kept, or English formatted as English in Russia
- **TEST** `meditate-android/src/app.rs::a_chosen_language_picks_its_translation`

#### Scenario: Picking a language offers a restart on Linux, until the running language is picked again
- **WHEN** Deutsch is picked in the Linux Language row on the General page, Preferences is closed and opened again, then System is picked
- **THEN** Deutsch is stored and a banner "Restart Meditate to use the new language" with a "Restart" button shows at the top of the General page of Preferences; it shows again on the reopened Preferences, and picking System, the language Meditate runs in, takes it away
- **TEST** `meditate-gtk/src/preferences.rs::picking_a_language_offers_a_restart`

#### Scenario: A Linux restart closes Preferences and quits
- **WHEN** Restart is clicked in the banner of the open Preferences
- **THEN** Preferences closes, then the window, and the app quits to start again
- **TEST** `meditate-gtk/src/preferences.rs::a_restart_with_preferences_open_quits`

#### Scenario: An Android restart keeps a delete just made
- **WHEN** sessions were deleted in the Log and Restart is tapped while their Undo still shows
- **THEN** the delete is final before the process ends; if writing it fails, its message shows and Meditate stays until Restart is tapped again
- **TEST** `meditate-android/src/app.rs::a_restart_commits_a_pending_undo`

#### Scenario: Restart shows the new language
- **WHEN** the maintainer picks Deutsch in each app, locks the phone before tapping Restart and opens Preferences again, taps Restart, toggles dark mode, then picks System and restarts again; on Linux also starting Meditate from the app grid
- **THEN** the Android row "Restart Meditate to use the new language" with Restart shows under the Language chooser, also after the lock; each app comes back in German (Android with German dates in the Log, also after dark mode), then in the system language; Linux opens its window after a restart from the app grid
- **MANUAL** restarting the process, the Android Preferences page and configuration changes only happen in a running app
