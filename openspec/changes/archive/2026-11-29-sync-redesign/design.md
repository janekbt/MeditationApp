# Design: sync errors, redesigned

## Context
The first try (`lessons.md`) broke in six classes. Each decision below names the class it rules out and the rejected alternative.

## Goals / Non-Goals
- Goals: every rule in one place; no state rewritten from a stale copy; no clock in any sync decision.
- Non-goals: compaction's threshold and manifest format (unchanged); streaming audio (#259), request counts (#258), the rest of P8.

## Decisions

### 1. One row per failed upload (class 1)
```sql
CREATE TABLE IF NOT EXISTS upload_failures (
    uuid      TEXT PRIMARY KEY,   -- bell sound or guided file row
    status    INTEGER NOT NULL,   -- HTTP status; 0: over the size sync carries
    syncs     INTEGER NOT NULL,   -- how many syncs it failed in
    last_sync INTEGER NOT NULL    -- the sync number of its last failure
);
```
Its SQL sits in `db/upload_failures.rs` (the connection is private to `db`); `sync/uploads.rs` is the only code that calls it outside tests:
- `fail(db, uuid, status, sync_no) -> parked: bool`: one UPSERT, `syncs = syncs + (last_sync <> excluded.last_sync)`, `RETURNING`. The count is changed by the database, never written from a value read earlier, so a release in between simply restarts it at 1.
- `succeeded(db, known, uuid)`: deletes the row, in one transaction with recording the file as known.
- `skip(db, uuid, sync_no) -> Option<Skip>`: `Parked`, or `FailedThisSync(status)` for a file that already failed in this sync. The push doesn't send it again, doesn't count it again, and still fails with its status at the end, so a retry or a follow-up pass never turns the status green over a file that isn't on the server.
- `listed(db)`: the parked files whose file is still here, with their names (one query, joined with the two audio tables): what the status lists and what Sync Now releases (`indicator::sync_now`, only after a good sync, in one transaction). `release(db, uuid)`, `forget_all(db)` (a new account, the push-local recovery).
- Parked means `lasting(status) || syncs >= 2`, computed on read, never stored. A row of a file the trackers know as uploaded is not read (26.11.1, which ignores the table, may have uploaded it).
- Rejected: the JSON list in `sync_state` (rewritten whole from the copy read at the push's start: #544 and every class-1 bug); one `sync_state` key per file (counting needs JSON in SQL, listing needs `LIKE`); deleting known files' rows at every open (a repair whose order matters, one write per open).

### 2. A sync number instead of a clock (class 2)
`sync_state.sync_no`, raised by one when a sync starts: the first pass of a coordinator drain that gets past opening the database. `SyncCoordinator::drain` holds a `new_sync` flag for the whole drain (true at its start) and hands it to each pass; `runner::run_attempt` raises the number and clears the flag right after the database opens, before the password or the server can fail. Network retries and the drain's later passes reuse the number. The push reads the number from `sync_state` itself, so `Sync::new` keeps its signature; every `Sync` a test builds without raising it belongs to one sync, and tests of two syncs go through `run_with`. Rejected: wall-clock windows (wrong clocks, daily devices); an in-memory set (lost between syncs); the coordinator handing `first` to each pass (a first pass failing at the open would leave its follow-ups on the old number); each app keeping the flag (held in place only by source-text tests).

### 3. Two retry layers, each for one cause (class 3)
- `HttpWebDav::send`: a 429 is waited out for every verb but DELETE (a delete is always a best-effort cleanup). Nothing else retries there. `backoff.rs` and the PUT-only wrappers go.
- `runner::run_attempt`: a `Network` failure re-runs the whole attempt after 5 s and 10 s (tests pass zero waits). Safe because each step skips what is done: pulled batches are known, pushed events are synced, uploaded files are known, a file that failed in this sync is skipped by `skip`. Each try reads the account and password again, so a removed account stops the retry. `run_attempt` hands each try's `Refresh` to a callback at once, so the screens update before a retry's wait (both apps). Only the last outcome is recorded.
- The wait before the n-th 429 retry is a pure function `rate_limit_wait(n, retry_after) -> Option<Duration>` (`None`: give up), tested alone; the HTTP tests use "Retry-After: 0".
- Per file across syncs: decided only by `uploads.rs`; the coordinator's follow-up passes are part of the same sync (2.). Rejected: re-running only the failed step (the steps already skip finished work, so a step-level retry adds a second loop for nothing).

### 4. One classification each (class 4)
- `WebDavError::from_status(status, retry_after, body)`: the only map from an HTTP answer to an error; `HttpWebDav::check` and every test double use it. `Conflict` goes; 401 `Unauthorized`, 404 `NotFound`, 429 `RateLimited`, 3xx `Redirected`, every other 4xx/5xx `Server { status }`.
- `ensure_dir(path)` in the orchestrator, above the trait so doubles go through it: `WebDavError::folder_exists` (`Server { 405 | 409 }`) is success; the transport uses the same predicate to keep those answers out of the log. `WebDavError::status()` reads a status back, for the push and the reason map.
- `uploads::lasting(status)`: 0, 507 and every 4xx but 400, 404, 408, 409, 423 and 429. One table test. On an upload, `Server { status }` and `NotFound` (as 404) go through it; `Network`, `RateLimited`, `Unauthorized`, `Redirected` and the rest stop the sync and don't count against the file.
- `SyncFailureKey: From<&WebDavError>`: the only map from an error to a reason, used by the runner and the connection test (which only turns `NotFound` into `NotWebDavRoot`). `TestConnectionResult` goes.
- `SyncError::LocalFile` for local create-folder and write failures; `sync_with_progress` still pushes after it, and the pull's error wins over the push's (logged). This also turns around today's order for the two errors that already push anyway (a database error, an unreadable batch): today the push's error wins.

### 5. Compaction finishes before it starts again (class 3)
Today every batch this device knows counts toward the threshold, also those an earlier compaction swallowed but couldn't delete; so deletes refused by a rate limit make every later sync upload the whole log again. New order, only when the known batches in the listing pass the threshold (as today, so a small folder costs no extra request):
1. Read the manifest (it is read today right after this check).
2. Leftovers, the known batches the manifest already lists as swallowed: delete them.
3. Compact only when the known batches not yet swallowed pass the threshold, as today.
Every delete loop stops at the first `RateLimited`, the rest waits for the next sync, and the sync still succeeds; a rate limit on the leftovers ends the round before any upload. Any other delete failure is logged and the loop goes on, as today. A batch that never deletes stays a leftover and no longer counts toward the threshold. Rejected: waiting out a 429 per delete (50 deletes, up to 30 s each, hold the spinner for minutes).

### 6. Tests that run like the app (class 5)
Doubles build errors with `from_status`, and one scripted double (`fake::Scripted`) serves the orchestrator and runner tests; the strict double answers 405 for an existing folder and 409 for a missing parent, as Nextcloud does. One `Sync` per sync: a test that means two syncs calls `run_attempt` (or builds two `Sync`s) with two sync numbers. The Android host suite runs after every Android edit.

## Risks / Trade-offs
- Two saves a minute apart during a server maintenance park a file (Janek chose this over a clock); Sync Now releases it.
- A deleted file's row stays until the account changes: a few rows at most.

## Migration Plan
On open, after the schema (`uploads::adopt_old_list`, run only while the old key holds something): 26.11's `sync_state.refused_uploads` list is parsed as it was written (`UploadRefusal` deserializes it), each entry goes in as parked (`syncs = 2`, an existing row replaced), and the key is cleared, in one transaction. A list that doesn't parse is cleared, as 26.11.1 read it as empty. Test: `uploads.rs::a_list_from_the_last_release_stays_parked`, on a fixture `db/fixtures/schema_v26_11_1.sql` taken from the `v26.11.1` tag (`test_helpers::release_v26_11_1_database`). The new table and `sync_no` are additive; 26.11.1 opening the database afterwards ignores both (`SCHEMA_VERSION` stays 1), and a file it uploads then no longer counts as parked here (rows of known files are not read).

## Open Questions
None.
