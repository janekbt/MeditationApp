## ADDED Requirements

### Requirement: Custom Time's number fields carry names
The phone's Custom Time dialog SHALL name its two number fields "Hours" and "Minutes" for screen readers, in every language, as Preparation Time and Daily Goal name theirs.

#### Scenario: The names in the build
- **WHEN** Custom Time is built
- **THEN** its fields are named "Hours" and "Minutes", both translated in all nine languages
- **TEST** `meditate-android/src/app.rs::custom_time_fields_are_named`
