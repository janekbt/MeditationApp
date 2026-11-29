# Sync requests

## Why
The last P8 change. The sync's failure state is spread over two keys in three formats with five writers, and the Linux status reads it with five to eight queries every 2 s (#254). Saving a new account and "Push My Data" reset the trackers in four or five separate writes; a "Push My Data" cut short leaves the server empty while the status says OK (#255, bug #263). Every sync opens the database as if the app started, integrity check included, and waits for the app's write lock before it even begins (#100, #258). Every sync sends folder requests and listings it doesn't need, reads the same lists twice and commits in many small transactions (#258); a device uploads every event it pulled (#92); the same server re-saved with a trailing slash uploads everything again (#268). REFACTORING #254, #255, #258, the rest of #261; bugs #263, #92, #100, #268.

## What Changes
- The failure state is one stored reason, written by one function and read with the rest of the status in one query; errors stored by older releases still read (#254).
- Saving another account and "Push My Data" reset the trackers in one transaction: cut short, nothing is half done (#255, #263).
- The same server with a trailing slash or another case in the host is the same account (#268).
- A pulled event counts as on the server: it is not uploaded again (#92).
- The sync worker's open waits out an app write instead of failing after 1 s; the integrity check runs at app start only and logs a failing check or query (#100, #258).
- Per sync (#258):
  - folders are created only when the listing says they are missing;
  - compaction uses the pull's listing and the pushed batch instead of listing and reading the trackers again;
  - the event ids are read only when an unknown batch arrives; the runner's log line counts pending events instead of loading them;
  - the audio file list and the bell list for pulled deletes are built once per sync;
  - a pull's replay and its batch records are one transaction, a push's mark-synced and record-known another.
- The rest of #261: one helper each for the events listing, the manifest read and the batch upload; the batch name parsed without allocation; the progress callback and the generic push/sync pairs go; the coordinator's inner steps become private, `release` two lines (the GTK source-text test goes; Android's loses only its step list and keeps the indicator-after-drain guard); `push()`/`sync()` stay as the one non-generic pair; the runner's unreachable arms go; one last-segment helper in `webdav.rs`; its hand-written base64 and percent coding replaced by the `base64` and `percent-encoding` crates, already built through ureq; #254's repeat of `should_attempt` goes with the one query; #258's "rewrites refused_uploads" is gone already (the `upload_failures` table).
- Left out:
  - `fake` as `#[cfg(test)]`: the integration tests in `meditate-core/tests/` use it, so it stays public; its doc is corrected instead.
  - `clear_nextcloud_account` is #58 (P17).

## Decisions
- Janek, 2026-11-29: "go" on the proposal, with #261's base64 and percent coding through the crates already in Cargo.lock ("kannst du mit erledigen, go"); "go" on the say-back; batch Q (#92, #100) comes along ("Beide mitnehmen"); #268 comes along ("Mitnehmen").
- (my call) The stored reason keeps the two bare strings of 26.11 for "remote data lost" and "password missing" and JSON for the others, so 26.11.1 still routes a database this release wrote, and no migration is needed.
- (my call) The error text stays stored next to the reason (only the log reads it); success and "clear" empty both in one write.
- (my call) URL normalising for #268: trailing slashes and the case of scheme and host, no default port or percent forms (a miss costs one re-upload, no data); the path keeps its case (usernames in Nextcloud paths are case-sensitive). Applied on both sides of the comparison, so the old marker needs no rewrite.
- (my call) #92: a pulled event is stored as synced; a duplicate of a pending local event keeps its row as it is. "Push My Data" still flags every event.
- (my call, builder questions) #100: the worker's open stays the full open but waits with the sync's busy timeout from the start; the version number can't tell a migrated database apart, so skipping the init isn't safe. The integrity check moves to app start.
- (my call) The audio file list built once per sync: a file imported during a sync goes up in the follow-up sync its own write starts.

## Capabilities
### Modified Capabilities
- `sync`: the account comparison, the recovery reset, pulled events, the worker's open, requests per sync.

## Impact
- Core: `sync/settings.rs`, `sync/indicator.rs`, `sync/runner.rs`, `sync/orchestrator.rs`, `sync/coordinator.rs`, `sync/webdav.rs`, `sync/fake.rs`, `sync/mod.rs`, `db/mod.rs` (open), `db/events.rs`, `db/known_remote.rs`, `db/sync_state.rs`; `tests/sync_roundtrip.rs` comment.
- GTK: `application.rs` (source-text test out), the startup open runs the integrity check (`db/mod.rs`).
- Android: `app.rs` (source-text test out), `ui.rs` startup open runs the integrity check.
- Translations: none.
- Data: no schema change; the failure key keeps its formats; pulled events land with `synced = 1`. No wire-format change.
- Android build environment: `meditate-core/Cargo.toml` gains `base64` and `percent-encoding` at the versions Cargo.lock already holds (Janek's go); Cargo.lock gains only the two dependency lines of `meditate-core`. A repro probe before the next release.
- Docs: ARCHITECTURE.md (sync section, open path), REFACTORING.md (#254, #255, #258, #261 out; P8 ticked), OPEN-ISSUES.md (#263, #268, #92, #100 out; batch Q ticked).
