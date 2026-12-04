## ADDED Requirements
### Requirement: A preset's subtitle lists the same parts in both apps
A preset's subtitle SHALL list its timing (stopwatch, minutes, or the Box Breath phase lengths followed by stopwatch or minutes), then its label if the label still exists, then the number of bells that ring if any, separated by " · ", in both apps.

#### Scenario: A Box Breath preset with a label and two bells
- **WHEN** a Box Breath preset of 4-4-4-4 for 10 minutes carries the label "Walking" and two bells that ring
- **THEN** its subtitle reads 4-4-4-4 · 10 min · Walking · 2 bells
- **TEST** `meditate-core/src/format.rs::preset_subtitle_lists_its_parts_in_order`

#### Scenario: The preset's label was deleted
- **WHEN** a Timer preset's label no longer exists
- **THEN** its subtitle shows the timing and the bells without a label
- **TEST** `meditate-core/src/format.rs::preset_subtitle_skips_a_deleted_label`
