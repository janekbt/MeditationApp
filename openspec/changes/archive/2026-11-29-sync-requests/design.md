# Design: sync-requests

## Failure state (#254)
`sync_state` keeps its two keys: `nextcloud_last_sync_error` (the English text, for the log only; non-empty means "the last sync failed") and `nextcloud_last_sync_error_kind`. One enum in `settings.rs`:

```rust
pub enum LastFailure { Reason(Option<SyncFailureKey>), RemoteDataLost, PasswordMissing }
```

Stored as today: `"remote_data_lost"`, `"password_missing"`, JSON of a `SyncFailureKey`, or `""` (an error stored before reasons). One writer `record_failure(db, message, LastFailure)`, one `record_successful_sync`, one `clear_sync_error`; each writes both keys in one transaction. One reader parses the kind. `state_from_db` reads url, username, the timestamp and both error keys with one `SELECT key, value FROM sync_state WHERE key IN (...)` (new `Database::sync_states(&[&str])`), then reads the parked files only when the state is OK. `derive` goes (tests only); `runner::failure_key` maps a `RunError` to `Option<LastFailure>` (`None`: nothing recorded), so `record_outcome` is one match.

## Reset (#255, #263, #268)
`Database::reset_remote_trackers()`: in one transaction, wipe the three known trackers, flag every event unsynced and clear `upload_failures`. `adopt_account` runs it and writes the marker in the same transaction; `prepare_push_local_recovery` runs it and clears the error in the same transaction. The marker compares `normalise(url)\nusername`, where `normalise` trims trailing `/` and lowercases scheme and host; the stored marker is normalised the same way when read, so a marker from 26.11.1 matches.

## Pulled events (#92)
`append_event_returning_newness(event, synced)`: replay inserts with `synced = 1`, `emit_event` and `append_event` with 0. An event of a new batch that is already here (an own upload whose local record failed) is marked synced in the pull's write (`mark_events_on_server`, review round 1).

## Worker open (#100)
`Database::open` stays the one open (schema, columns, user_version, rebuilds, the 26.11 list move): `SCHEMA_VERSION` never changes when columns are added, so a "skip the init" check could not tell a migrated database from one that isn't. What fails a sync today is the init's writes under the app's 1 s busy timeout. `Database::open_for_sync(path)` is the same open with `SYNC_BUSY_TIMEOUT` set before the init; the runner uses it and drops its own `set_busy_timeout`. `quick_check` leaves the open: `Database::check_integrity()` runs it and logs a failing check or a failed query; both apps call it after their startup open.

## Requests per sync (#258)
`sync()` hands one `listed: Option<Vec<(String, String)>>` from `pull_listing` to `push_after_pull` and then to compaction (after `/simplify`; a field before): `None` while the listing found no events folder, which is what makes the push run its MKCOLs (a bare `push()`, as in tests, runs them too); `Some` as soon as the listing succeeded, so a pull failing later doesn't bring them back; then the batches known after the pull's records (pre-known plus newly ingested, never one whose GET found nothing) and the pushed batch once its write commits. `Sync.audio` keeps this sync's audio list, built on first use after the replay. The pull reads event ids on the first unknown batch, builds the bell set for pulled deletes once, and wraps replay plus batch records in one `tx()`, removing the files of pulled deletes only after it commits; the push wraps mark-synced plus record-known in one `tx()`.

## Manifest read
One helper fetches and parses the manifest and returns `Ok(None)` for a missing one and the parse result otherwise; each caller keeps its policy: the data-lost check reads a corrupt manifest as "vouches for nothing", compaction stops on it.
