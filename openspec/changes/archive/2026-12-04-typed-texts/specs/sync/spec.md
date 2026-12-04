## ADDED Requirements
### Requirement: The sync symbol claims success only after a sync
The sync symbol SHALL show neutral sync arrows while an account is set up but no sync has finished yet, a check only after a sync succeeded, and the warning after a failure, in both apps.

#### Scenario: Right after saving the account
- **WHEN** the user saved a sync account and no sync has finished yet
- **THEN** the sync symbol shows neutral sync arrows, not a check
- **TEST** `meditate-core/src/sync/indicator.rs::the_sync_symbol_claims_success_only_after_a_sync`

#### Scenario: After the first good sync
- **WHEN** the first sync succeeded
- **THEN** the sync symbol shows the check
- **TEST** `meditate-core/src/sync/indicator.rs::the_sync_symbol_claims_success_only_after_a_sync`
