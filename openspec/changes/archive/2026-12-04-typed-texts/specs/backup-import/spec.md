## ADDED Requirements
### Requirement: The import question says the same in both apps
Before importing a file with unreadable lines, both apps SHALL name the first unreadable line and what in it can't be read, then how many more lines can't be read if any, then that nothing can be imported if no line can.

#### Scenario: Three unreadable lines and nothing to import
- **WHEN** line 3's start time and two more lines can't be read, and no line can
- **THEN** the question says line 3's start time can't be read, 2 more lines can't be read either, and nothing in the file can be imported, in that order
- **TEST** `meditate-core/src/data_io.rs::the_import_question_lists_its_sentences_in_order`
