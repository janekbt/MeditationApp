## ADDED Requirements

### Requirement: A preset carries Do Not Disturb
A preset SHALL save the mode's Do Not Disturb switch and set it again when applied where the switch is shown; a preset saved before the switch existed SHALL apply it as off.

#### Scenario: Save and apply
- **WHEN** a Timer preset is saved with Do Not Disturb on, the switch is turned off, and the preset is applied
- **THEN** Do Not Disturb is on again
- **TEST** `meditate-core/src/preset_config.rs::a_preset_keeps_do_not_disturb`

#### Scenario: A preset from an older version
- **WHEN** a preset whose stored setup has no Do Not Disturb value (written by 26.11.1, or synced from it) is applied
- **THEN** it applies normally and Do Not Disturb is off
- **TEST** `meditate-core/src/preset_config.rs::a_preset_from_before_do_not_disturb_applies_it_off`

#### Scenario: Not shown, ignored for the active preset
- **WHEN** a device doesn't show the Do Not Disturb switch (Linux, Android 8 and 9) and a preset differs from Setup only in Do Not Disturb
- **THEN** that preset still shows as active
- **TEST** `meditate-core/src/preset_config.rs::a_hidden_do_not_disturb_does_not_change_the_active_preset`

#### Scenario: Not shown, a preset leaves it alone
- **WHEN** a preset is applied on a device that doesn't show the Do Not Disturb switch (Linux, Android 8 and 9)
- **THEN** the stored Do Not Disturb choice stays as it was, so it isn't turned off on the phone through sync
- **TEST** `meditate-core/src/preset_config.rs::a_hidden_do_not_disturb_is_left_alone_by_a_preset`
