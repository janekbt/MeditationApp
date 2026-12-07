## ADDED Requirements

### Requirement: A session finds its label whichever arrives first
A synced session SHALL show its label once both have arrived, in whatever order and in however many syncs they came, also when the label was deleted here and a peer's later rename or a restored backup brought it back.

#### Scenario: The session arrives a sync before its label, on a database from 26.11.1
- **WHEN** a database written by 26.11.1 is opened, a pull brings a session on label "Focus" and a later pull brings "Focus"
- **THEN** the session shows "Focus"
- **TEST** `meditate-core/src/db/mod.rs::a_release_database_links_a_session_to_its_late_label`

#### Scenario: Session and label in one pull, the session rebuilt first
- **WHEN** one pull brings a label and a session on it, and the session's row is rebuilt before the label's
- **THEN** the session shows the label
- **TEST** `meditate-core/src/db/events.rs::a_session_and_its_label_link_in_either_order`

#### Scenario: A peer's rename brings back a label deleted here
- **WHEN** this device deletes "Walk" (its sessions lose it) and a peer renamed "Walk" to "Stroll" later than that delete
- **THEN** after the pull "Stroll" is back and those sessions show "Stroll"
- **TEST** `meditate-core/src/db/labels.rs::a_label_a_peers_rename_brings_back_gets_its_sessions_back`

#### Scenario: A restored backup brings back a label deleted here
- **WHEN** this device deletes "Walk" (its sessions lose it) and a backup holding "Walk" is restored
- **THEN** "Walk" is back and its sessions show it
- **TEST** `meditate-core/src/db/labels.rs::a_label_restored_here_gets_its_sessions_back`

### Requirement: A peer's value this version doesn't know stops the sync
An item from another device with a kind, mode, category, signal or chart value this version doesn't know SHALL stop the sync with the local-database reason, and nothing of that pull SHALL be stored.

#### Scenario: An item of an unknown kind of value arrives
- **WHEN** a peer sends, together with a new label, a bell sound of category "chime", a preset of mode "breathwork", an interval bell of kind "every_breath" or signal "light", or a pattern drawn as "curve"
- **THEN** each such pull fails, and neither the item nor the label is stored
- **TEST** `meditate-core/src/db/events.rs::a_peers_unknown_value_stops_the_pull_and_stores_nothing`

### Requirement: A peer's pattern points stay between off and full
A vibration pattern point from another device below 0 or above 1 SHALL be stored as 0 or 1.

#### Scenario: A damaged pattern arrives
- **WHEN** a peer sends a pattern with the points -0.5, 0.4 and 1e300
- **THEN** it is stored with the points 0, 0.4 and 1, and a later edit here sends those three points
- **TEST** `meditate-core/src/db/vibration_patterns.rs::a_peers_points_out_of_range_are_clamped`
