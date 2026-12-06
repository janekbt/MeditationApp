## ADDED Requirements

### Requirement: A file the scan can't look at keeps its place
A local folder scan that finds a guided audio file but can't look at it SHALL keep that file as it was, not missing, and a refresh the user tapped SHALL count it among the files that couldn't be read, on both apps; a link whose target is gone SHALL still count as gone.

#### Scenario: A file that can't be looked at, and a link to a deleted file
- **WHEN** a scanned folder holds "Sleep/Body scan.ogg", which can't be looked at (a link to itself), and "Old.ogg", a link to a deleted file
- **THEN** the walk names "Sleep/Body scan.ogg" as one it couldn't look at and leaves "Old.ogg" out
- **TEST** `meditate-core/src/db/local_guided_files.rs::the_walk_names_a_file_it_cannot_look_at`

#### Scenario: The file stays in the lists
- **WHEN** a folder with "Body scan.ogg" (starred) and "Body scan.ogg.bak.ogg" is scanned again and the walk couldn't look at "Body scan.ogg" and doesn't find the other
- **THEN** "Body scan.ogg" stays found with its length, and "Body scan.ogg.bak.ogg" is missing
- **TEST** `meditate-core/src/db/local_guided_files.rs::a_file_the_walk_cannot_look_at_keeps_its_place`

#### Scenario: A tapped refresh counts it
- **WHEN** a tapped refresh ends after the walk couldn't look at "Body scan.ogg" and "cover.jpg" and couldn't read one folder
- **THEN** it reports one file and one folder, and no "Folder refreshed"
- **TEST** `meditate-core/src/local_folder.rs::a_file_the_walk_cannot_look_at_is_counted`

#### Scenario: A phone row without a document id
- **WHEN** on the phone the folder's provider lists a file by name but without a document id
- **THEN** the scan names that file instead of dropping it, and the app reads it as one it couldn't look at
- **TEST** `meditate-android/src/app.rs::a_scan_drop_names_a_file_without_a_document`

## MODIFIED Requirements

### Requirement: A starred guided file starts from the widget
The phone's home-screen widget SHALL list the starred guided files that can start (a library file, or a local file of the current folder that was found and has a length) after the Timer presets and before the Box Breath presets, in the Starred Files order with the second line Starred Files shows, and a tap on one SHALL open Guided and start that file.

#### Scenario: Files between the Timer and Box Breath presets
- **WHEN** Timer and Box Breath presets and two files are starred
- **THEN** the widget shows the Timer presets, then the two files in their Starred Files order, then the Box Breath presets
- **TEST** `meditate-android/src/widget.rs::the_widget_lists_files_between_timer_and_box_breath`

#### Scenario: A starred local file without a length, and one not found
- **WHEN** three local files are starred: one with a length, one whose length isn't read, one not found
- **THEN** the widget lists only the first; Starred Files lists all three
- **TEST** `meditate-android/src/app.rs::the_widget_lists_only_files_that_can_start`

#### Scenario: Tapping a starred file in the widget
- **WHEN** the user taps a starred file in the widget while no session runs
- **THEN** the app opens in Guided with that file chosen and its session starts
- **MANUAL** tap a widget file row on the phone; the widget host can't run on the laptop

#### Scenario: A tap while a session runs
- **WHEN** a session runs or waits to be saved and the user taps a file in the widget
- **THEN** the app shows that session and starts nothing
- **MANUAL** on the phone, during a Timer session tap a widget file row

#### Scenario: The tapped file is gone
- **WHEN** the tapped file was deleted, or the local file is not found or lost its length since the widget was drawn
- **THEN** the app comes forward as the user left it, with a dialog being filled in still open, says "File not found" and starts nothing
- **MANUAL** on the phone: star a local file, rename it on the phone's storage, refresh the folder, tap its widget row
