## ADDED Requirements
### Requirement: Log times follow the device's clock setting
A Log entry's start time SHALL follow the device's 12- or 24-hour setting, on Linux the desktop's and on the phone the phone's, falling back to 24 hours when the setting can't be read.

#### Scenario: 12-hour clock
- **WHEN** the clock is set to 12 hours and a session started at 14:05
- **THEN** its Log entry shows 2:05 PM
- **TEST** `meditate-core/src/format.rs::time_of_day_follows_the_clock_format`

#### Scenario: A language that puts AM or PM first
- **WHEN** the clock is set to 12 hours in Chinese or Korean and a session started at 14:05
- **THEN** its Log entry shows the afternoon marker before the time, as the platform writes it ("下午2:05" on the phone)
- **TEST** `meditate-core/src/format.rs::the_marker_goes_where_the_language_puts_it`

#### Scenario: The Linux setting can't be read
- **WHEN** the desktop answers with no clock setting, or with 24h
- **THEN** the Log shows 14:05
- **TEST** `meditate-gtk/src/format.rs::the_desktop_clock_setting_picks_the_hours`

### Requirement: Editing a session's time follows the same clock setting
The Edit Session dialog SHALL show the start hour the way the Log does, "14" under a 24-hour setting and "2 PM" under a 12-hour one, stepping through the day from midnight to 11 PM and saving the hour shown.

#### Scenario: Editing a 14:05 session under a 12-hour setting
- **WHEN** the clock is set to 12 hours and the user edits a session that started at 14:05
- **THEN** the Hour row shows 2 PM, and saving it unchanged keeps 14:05
- **TEST** `meditate-core/src/format.rs::the_hour_field_reads_and_types_in_the_clock_format`

#### Scenario: Stepping across noon and the day's ends
- **WHEN** the clock is set to 12 hours and the user steps the hour up from 11 AM, or down from 12 AM
- **THEN** it reads 12 PM after 11 AM, and stops at 12 AM and at 11 PM, as the 24-hour row stops at 0 and 23
- **TEST** `meditate-core/src/format.rs::the_hour_field_reads_and_types_in_the_clock_format`

#### Scenario: Typing an hour
- **WHEN** the clock is set to 12 hours and the user types "2 pm", "14" or a bare "2" into the Hour row of an afternoon session
- **THEN** each reads as 14:00's hour; a bare number keeps the half of the day the row showed
- **TEST** `meditate-core/src/format.rs::the_hour_field_reads_and_types_in_the_clock_format`
