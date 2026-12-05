## ADDED Requirements

### Requirement: An unreadable subfolder keeps its files
A local folder scan that can't read one of its subfolders SHALL keep that subfolder's files as they were, not missing, and a refresh the user tapped SHALL say at its end how many folders couldn't be read, on both apps.

#### Scenario: A subfolder loses its access
- **WHEN** a folder with "Sleep/Body scan.ogg" (starred) and "Walking.ogg" is scanned again and "Sleep" can't be read
- **THEN** "Body scan.ogg" stays in both views and in Starred Files as found, "Walking.ogg" is read as usual
- **TEST** `meditate-core/src/db/local_guided_files.rs::an_unreadable_subfolder_keeps_its_files`

#### Scenario: The walk reports the subfolder it skipped
- **WHEN** a folder on disk has a subfolder without read permission
- **THEN** the walk returns the other files and names the skipped subfolder
- **TEST** `meditate-core/src/db/local_guided_files.rs::the_walk_names_a_subfolder_it_cannot_read`

#### Scenario: The end of the scan counts folders and files
- **WHEN** a tapped refresh ends with one folder unread; with two folders unread; with two files and one folder unread; and a walk the app started itself ends with one folder unread
- **THEN** it reports one folder; two folders; two files and one folder, and no "Folder refreshed"; the app's own walk keeps the files and says nothing
- **TEST** `meditate-core/src/local_folder.rs::a_scan_with_unread_folders_counts_them`

#### Scenario: The messages in both apps
- **WHEN** the scan reports one folder, three folders, and two files with one folder
- **THEN** Linux shows "1 folder couldn't be read", "3 folders couldn't be read", "2 files and 1 folder couldn't be read"
- **TEST** `meditate-gtk/src/local_folder.rs::the_scan_messages_count_folders_and_files`

#### Scenario: The same messages on the phone in every language
- **WHEN** the phone shows one of the nine languages and the scan reports folders, or files and folders
- **THEN** the message is in that language
- **TEST** `meditate-android/src/app.rs::the_scan_messages_are_translated`

#### Scenario: A folder the phone can't list
- **WHEN** on the phone a Local Folder's subfolder query throws (provider error, lost grant)
- **THEN** the scan names that subfolder instead of dropping it, and the app reads it as one it couldn't read
- **TEST** `meditate-android/src/app.rs::a_scan_drop_names_the_folders_it_skipped`

### Requirement: A picked file whose name can't be read still imports
A guided or bell file pick whose provider can't tell the file's name SHALL import it under the generic name, or say why it couldn't be copied.

#### Scenario: An offline cloud file without a name
- **WHEN** the user picks a file and the provider fails the name query
- **THEN** the import goes on under "Audio file", or, when the copy fails too, its error shows as for any failed copy
- **MANUAL** on the phone with a cloud provider offline; the provider exists only on a device
