## ADDED Requirements

### Requirement: The delete dialog names the presets that lose the label
The "Delete Label?" dialog SHALL say in one sentence how many sessions lose the label and, only when there are any, how many presets with the label switched on lose it too, in both apps.

#### Scenario: A label used by sessions and presets
- **WHEN** "Walking" tags 12 sessions and 3 presets with the label on use it, and the user deletes it
- **THEN** the dialog reads "12 sessions and 3 presets will lose the label."
- **TEST** `meditate-gtk/src/labels.rs::the_delete_body_names_presets_only_when_there_are_some`

#### Scenario: Which presets count
- **WHEN** one preset uses "Walking" with the label on, one with the label switched off, and one older preset has the label on with none picked
- **THEN** "Walking" counts one preset, and the mode's default label counts the older one
- **TEST** `meditate-core/src/labels.rs::a_label_delete_counts_the_presets_that_lose_it`

#### Scenario: No preset uses the label
- **WHEN** "Walking" tags 12 sessions and no preset with the label on uses it
- **THEN** the dialog reads "12 sessions will lose the label." with no presets part
- **TEST** `meditate-gtk/src/labels.rs::the_delete_body_names_presets_only_when_there_are_some`

#### Scenario: No session uses the label, but presets do
- **WHEN** "Walking" tags no session and 3 presets with the label on use it
- **THEN** the dialog reads "3 presets will lose the label."
- **TEST** `meditate-gtk/src/labels.rs::the_delete_body_names_presets_only_when_there_are_some`

#### Scenario: The same on the phone
- **WHEN** the phone shows the dialog for the label above
- **THEN** it builds the same sentence from the same counts
- **TEST** `meditate-android/src/app.rs::the_delete_body_names_presets_only_when_there_are_some`

#### Scenario: The counts can't be read
- **WHEN** reading the counts fails as the dialog opens
- **THEN** no dialog opens and the app says the data can't be read, instead of showing 0
- **TEST** `meditate-gtk/src/labels.rs::an_unreadable_delete_count_opens_no_dialog`
