## MODIFIED Requirements

### Requirement: A preset with the label switched on but none picked applies the mode's default label
Applying a preset saved with the label switch on and no label picked SHALL pick the mode's default label, a merge of that default into another label SHALL make the presets stored on the device at the merge use the kept label, and a preset with the switch off SHALL switch it off and put back the label it stored behind the switch, keeping the one there when it stored none.

#### Scenario: "Walking" is picked when such a preset is applied
- **WHEN** a preset saved with the label switch on and no label picked is applied while "Walking" is picked
- **THEN** the mode's default label is picked and the preset shows as active
- **TEST** `meditate-core/src/preset_config.rs::a_preset_without_a_label_picks_the_mode_default`

#### Scenario: A preset from an older version with the label switched off keeps the label picked behind the switch
- **WHEN** a preset saved by an older version with the label switch off and no label is applied while "Walking" is picked
- **THEN** the switch is off and "Walking" is still the label behind it
- **TEST** `meditate-core/src/preset_config.rs::a_preset_with_the_label_off_keeps_the_label_behind_it`

#### Scenario: A preset saved here with the label switched off
- **WHEN** the label switch is off with no label ever picked, the setup is saved as a preset, "Walking" is then picked behind the switch, and the preset is applied
- **THEN** the switch is off and the mode's default label is behind it again, as when the preset was saved
- **TEST** `meditate-core/src/preset_config.rs::a_preset_saved_with_the_label_off_puts_its_label_back`

#### Scenario: The mode's default label was merged into "Sitting"
- **WHEN** the default label is merged into "Sitting", "Walking" is picked, and a preset saved with the label on and none picked is applied
- **THEN** "Sitting" is picked and the preset shows as active
- **TEST** `meditate-core/src/preset_config.rs::a_preset_without_a_label_keeps_the_label_its_merged_default_went_into`

#### Scenario: Setup is saved while the mode's default label is in use
- **WHEN** the label switch is on, no label was ever picked, and the setup is saved as a preset
- **THEN** the preset holds the mode's default label itself, so an older app version on another device applies it the same way
- **TEST** `meditate-core/src/preset_config.rs::a_preset_saved_on_the_default_label_holds_that_label`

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

#### Scenario: A preset saved with the label on and none picked
- **WHEN** a Timer preset from an older version has the label switch on and no label picked
- **THEN** its subtitle names the Timer's default label, "Meditation"
- **TEST** `meditate-core/src/format.rs::preset_subtitle_names_the_default_label`

## ADDED Requirements

### Requirement: A preset whose label was deleted applies like any preset on a deleted label
Applying a preset with the label switch on whose label no longer exists SHALL switch the label on with none picked, and the preset SHALL show as active.

#### Scenario: The mode's default label was deleted and "Walking" is picked
- **WHEN** the mode's default label was deleted, "Walking" is picked, and a preset saved with the label on and none picked is applied
- **THEN** the label row shows "(none, pick one)" and the preset shows as active
- **TEST** `meditate-core/src/preset_config.rs::a_preset_on_a_deleted_default_label_applies_like_a_pinned_one`

#### Scenario: A preset from before a merge of the default
- **WHEN** a preset with the label on and none picked reaches this device after the mode's default label was merged into "Sitting", and it is applied
- **THEN** the label row shows "(none, pick one)", as for any preset on a deleted label
- **TEST** `meditate-core/src/preset_config.rs::a_preset_from_before_a_merge_applies_like_one_on_a_deleted_label`

### Requirement: Tapping a preset that is already applied writes nothing
Applying a preset whose every value is already stored SHALL write nothing and SHALL not wait for another writer, such as a running sync.

#### Scenario: A sync holds the database while the applied preset is tapped
- **WHEN** another connection holds the write lock and the preset that is already applied is tapped
- **THEN** the tap returns at once without an error and no event is written
- **TEST** `meditate-core/src/preset_config.rs::applying_the_applied_preset_takes_no_lock`

#### Scenario: The preset differs only behind a switch
- **WHEN** the preset shows as active but the label picked behind its switched-off label switch differs from the stored one, and it is tapped
- **THEN** the preset's label is written behind the switch, as before
- **TEST** `meditate-core/src/preset_config.rs::a_preset_that_differs_behind_a_switch_is_still_applied`
