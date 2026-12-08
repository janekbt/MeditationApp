## ADDED Requirements
### Requirement: A saved session survives a power cut
Saving a new session (at its end, recovered after a crash, or added by hand) or an edited one SHALL be written through to the disk before Save returns, in both apps, so a power cut right after Save loses neither, even before it syncs.

#### Scenario: A new session is saved
- **WHEN** a finished session is saved, a crashed one is recovered, or one is added by hand
- **THEN** its write is a durable one, and writes that follow (a setting, a slider) stay fast
- **TEST** `meditate-core/src/db/sessions.rs::saving_a_session_writes_it_through_to_disk`

#### Scenario: An edited session is saved
- **WHEN** a session's note is edited and saved
- **THEN** its write is a durable one; an edit that changes nothing writes nothing
- **TEST** `meditate-core/src/db/sessions.rs::saving_an_edit_writes_it_through_to_disk`
