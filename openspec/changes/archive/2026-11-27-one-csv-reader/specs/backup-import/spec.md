## ADDED Requirements

### Requirement: A character that can't be read never loses a session
Every import SHALL keep a line whose characters are not valid text, with each bad character replaced by "�", and fail only for a file that cannot be read at all.

#### Scenario: A bad character in a note or a label, in each format
- **WHEN** a Meditate backup, an Insight Timer export and a Meditation Assistant export each hold three lines, the second with a byte that is not valid UTF-8 in its note or its activity
- **THEN** each reads all three sessions without asking, and the note or label shows "�" where the bad byte was
- **TEST** `meditate-core/src/data_io.rs::a_character_that_cant_be_decoded_keeps_its_session`

#### Scenario: A file that can't be read
- **WHEN** the picked path can be opened but not read (a folder)
- **THEN** each of the three readers fails with a file error and returns
- **TEST** `meditate-core/src/data_io.rs::a_file_that_cant_be_read_fails_the_import`

### Requirement: An unreadable line is named by its own line
The import question SHALL name each unreadable line by the line it starts on in the file.

#### Scenario: After blank lines and a note over two lines
- **WHEN** a backup has a bad duration on line 2, a note over lines 3 and 4, a blank line 5, a bad duration on line 6, two blank lines and a bad start time on line 9
- **THEN** the unreadable lines are 2, 6 and 9
- **TEST** `meditate-core/src/data_io.rs::an_unreadable_line_keeps_its_number_after_blank_lines_and_long_notes`

### Requirement: A database failure is reported as one
An import or export that fails in the database SHALL be reported as a database error, never as a CSV error.

#### Scenario: A decode error from the database
- **WHEN** the database reports that stored data could not be decoded
- **THEN** the import and export error is a database error
- **TEST** `meditate-core/src/data_io.rs::a_database_decode_error_is_a_database_error`
