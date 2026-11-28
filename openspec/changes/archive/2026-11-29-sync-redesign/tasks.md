# Tasks: sync-redesign

Base: 654576ff95d547f21412d4413047e1ed6cfe4324; suites on it: meditate-core 1625 ok, meditate-android 310 ok, meditate (GTK) 204 ok (2026-11-28).
Lessons from the first try: `lessons.md`. Base non-test LOC: 58,689 (re-measure before step 6).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Android UI: `ui.rs`, `main.slint`)
- [x] 1 Understand (summary: Janek "go"; decisions in proposal.md)
- [x] 2 Propose (approved: Janek "go" 2026-11-28)
- [x] 3 Build (suites: core 1634, android 311, gtk 197; clippy host and Android target clean)
- [x] 4 Review (two reviewers, data/sync and completeness, plus `/code-review`), then `/simplify` after the last review: three rounds, the third minor-only; `/simplify` applied
- [x] 5 Specs, docs, list (check-specs green; ARCHITECTURE, REFACTORING, OPEN-ISSUES with #543 back)
- [x] 6 Verify and hand over (refactor package: simulated tests; hardware checks in REFACTORING.md "Hardware tests after the refactoring")
- [ ] 7 Ship

## Review Focus
- A database from 26.11.1 with a refused list -> "A file parked by the last release".
- 26.11.1 opening the database again after this release (downgrade) -> design.md Migration Plan: both additions are ignored, parked files go up once.
- A second device -> no scenario: the table and the sync number are local only, nothing new goes over the wire.
- A deleted file with a row -> covered by `refused_uploads_show_by_name_until_retried` (only files still here are listed); the row stays for Undo (my call).
- The app killed between an upload and its row -> each row is one statement; the file counts as known in the same transaction as its row's delete.
- Sync Now while a sync runs -> "Sync Now tapped while a sync runs".
- Account removed or changed during the retry wait -> "The account is removed while the retry waits"; a changed account is adopted by the retry like any new sync (its rows cleared).
- Retry-After as an HTTP date or missing -> exponential waits, "The server sends no Retry-After" (pure wait function; an HTTP date reads as missing).
- A folder that 409s because its parent is missing -> counts as there; the following PUT then answers 409 and keeps its number (passing, tried next sync).
- Another language -> the two translation scenarios.
- An empty table -> every existing "good sync" indicator test.
- Compaction: a peer's batch uploaded after our pull, a corrupt manifest, a manifest listing batches we don't know -> unchanged rules (only known batches count; a corrupt manifest stops the round, as today); a peer compacting at the same time -> its leftovers are known to us only once pulled, so we delete only what we know.

## 1. Transport: one status map, 429 in one place
- [x] 1.1 `WebDavError::from_status`; `Conflict` out; `check` uses it; `#[derive(Clone)]`. Files: `sync/webdav.rs`. Proof: `every_status_keeps_its_number` FAIL then PASS.
- [x] 1.2 429 loop in `send`, not for DELETE. Proof: `the_waits_without_retry_after_double_up_to_thirty_seconds`, `a_rate_limit_is_waited_out_on_a_listing`, `a_rate_limit_is_waited_out_on_a_rename`, `a_rate_limit_that_never_ends_fails_after_eight_tries`, `a_rate_limit_over_thirty_seconds_fails_at_once`, `a_rate_limited_delete_tries_once`.
- [x] 1.3 MKCOL with trailing slash. Proof: `mkcol_sends_a_folder_path`.
- [x] 1.4 `backoff.rs`, `put_with_rate_limit_retry` and `MAX_429_RETRIES` out; `put_atomic` without retry. Files: `sync/backoff.rs`, `sync/orchestrator.rs`, `sync/mod.rs`.
- [x] 1.5 Doubles build errors with `from_status`; the strict double answers 405/409 like Nextcloud. Files: `sync/fake.rs`, orchestrator tests. Proof: the whole core suite.

## 2. Orchestrator
- [x] 2.1 One `ensure_dir` (405/409 fine) for the three folders. Proof: `an_existing_folder_is_fine`.
- [x] 2.2 `SyncError::LocalFile` for local create-folder and write failures, push still runs, pull's error wins. Proof: `a_file_that_cant_be_saved_names_this_device_and_still_pushes`, `a_file_that_cant_be_saved_is_named_over_a_failed_upload`.

- [x] 2.3 Compaction: leftovers first, stop at the first 429, threshold over the batches not yet swallowed. Files: `sync/orchestrator.rs`. Proof: `compaction_stops_deleting_at_a_rate_limit`, `compaction_finishes_its_deletes_before_compacting_again`, `a_batch_that_cant_be_deleted_doesnt_stop_compaction`.

## 3. Failed uploads: one owner
- [x] 3.1 Table `upload_failures`; `sync/uploads.rs` with `lasting`, `fail`, `succeeded`, `skip`, `parked`, `release_all`. Files: `db/schema.rs`, `sync/uploads.rs`. Proof: `which_answers_park_at_once`.
- [x] 3.2 One-time move of `refused_uploads` (existing rows replaced). Files: db open path, `sync/uploads.rs`, new fixture `db/fixtures/schema_v26_11_1.sql` from the `v26.11.1` tag. Proof: `a_list_from_the_last_release_stays_parked` (database with 26.11.1's schema).
- [x] 3.3 `push_file` through `uploads.rs`; passing errors go on and fail the sync at the end; network and exhausted 429 stop it uncounted. Proof: `a_temporary_server_error_on_an_upload_is_tried_next_sync`, `a_lasting_refusal_parks_the_upload`, `an_endless_rate_limit_stops_the_sync_without_marking_the_file`, `a_release_during_a_sync_is_kept`; existing `a_file_the_server_refuses_waits_for_retry_and_the_rest_syncs` adapted.
- [x] 3.4 `adopt_account` clears the table before it writes its marker (a reset cut short reruns); `refused_uploads`/`set_refused_uploads`/`clear_refused_uploads` and `KEY_REFUSED_UPLOADS` out. Files: `sync/settings.rs`. Proof: `a_new_account_starts_with_no_parked_files`.
- [x] 3.5 Indicator reads `uploads::parked`. Files: `sync/indicator.rs`. Proof: `refused_uploads_show_by_name_until_retried` still passes.
- [x] 3.6 Sync Now in both apps calls `uploads::release_all`. Files: `meditate-gtk/src/window/imp.rs`, `meditate-android/src/ui.rs`; source tests in `meditate-gtk/src/sync_runner.rs`, `meditate-android/src/app.rs` updated.

## 4. Runner: sync number and network retry
- [x] 4.1 Each app's drain keeps `new_sync`; `run_attempt(.., &mut new_sync, ..)` raises `sync_no` once the database is open and clears it. Files: `sync/runner.rs`, `meditate-gtk/src/application.rs`, `meditate-android/src/ui.rs`, both `sync_runner.rs`. Proof: `a_server_error_in_two_syncs_parks_the_file`, `a_follow_up_pass_is_the_same_sync`.
- [x] 4.2 Network retry 5 s, 10 s in `run_attempt` (waits injectable for tests), each try's `Refresh` handed to a callback at once (Android marks it as today, GTK or-s it), account read per try; Android's loop out; the `app.rs` source test about screens updating before a retry's wait moves to a core test. Proof: `a_network_failure_is_tried_again`, `a_retry_keeps_what_the_first_try_pulled`, `a_retry_stops_when_the_account_is_gone`, `a_lasting_failure_is_not_tried_again`, `a_retry_neither_resends_nor_parks_a_failed_file`, `a_network_failure_does_not_count_against_a_file`.

## 5. One reason map
- [x] 5.1 `SyncFailureKey: From<&WebDavError>` with `LocalFile` and `NotWebDavRoot`; `failure_key` uses it. Files: `sync/indicator.rs`, `sync/runner.rs`. Proof: `each_failure_records_its_reason`, `a_network_failure_records_its_reason`.
- [x] 5.2 `test_connection` returns `Result<(), SyncFailureKey>` and logs its detail; `TestConnectionResult` out; GTK's copied tests out. Files: `sync/credentials.rs`, `meditate-gtk/src/sync_runner.rs`, `meditate-gtk/src/preferences.rs`. Proof: `the_connection_test_names_the_sync_reasons`.
- [x] 5.3 Android parks the typed result in a `static Mutex`, toast from the reason text. Files: `meditate-android/src/ui.rs`. Proof: Android host suite; MANUAL toast.
- [x] 5.4 The new reason text, both apps, nine languages each. Files: `meditate-gtk/src/window/imp.rs`, `meditate-gtk/po/*.po`, `meditate-android/ui/main.slint`, `meditate-android/lang/*/LC_MESSAGES/meditate-android.po`. Proof: `every_language_translates_every_text`, `the_local_file_reason_is_translated`; `msgfmt --check`.

## Notes
- Passed at once (behaviour existed, guards the new code): `a_rate_limit_over_thirty_seconds_fails_at_once`, `a_rate_limited_delete_tries_once` (mutation: retrying DELETE fails it), `a_batch_that_cant_be_deleted_doesnt_stop_compaction`, `an_endless_rate_limit_stops_the_sync_without_marking_the_file`.
- (my call, building) The SQL of `upload_failures` lives in `db/upload_failures.rs` (the `Database` connection is private to `db`); its only caller is `sync/uploads.rs`. The size cap of `push_file` comes from the file's kind, so it needs no eighth argument.
- Passed at once too: `a_lasting_failure_is_not_tried_again` (no retry existed), `a_follow_up_pass_is_the_same_sync` before the sync number (mutation: a new sync per try fails it and `a_retry_neither_resends_nor_parks_a_failed_file`); `the_local_file_reason_is_translated` was written after the strings (mutation: a changed Slint string fails it).
- (my call, building) The connection test logs its own detail in core; both apps toast through their status reason text (`failure_reason_text`). `run_attempt` takes the drain's `new_sync` flag and a per-try `changed` callback; GTK refreshes per try too, like Android.
- (my call, building) `FakeWebDav` stays lenient about folders; `StrictWebDav` answers like Nextcloud through `from_status`.
- Pre-build questions (2026-11-28), my calls: a file skipped as failed in this sync still fails the sync with its status; Android keeps updating screens per try (callback); the push reads the sync number from `sync_state`, `Sync::new` unchanged; the default 429 waits are a pure function; an upload's 404 counts as passing, 401 and redirects stop the sync uncounted; a 26.11.1 fixture is added; the move replaces existing rows; `adopt_account` deletes rows before its marker; `send` needs a `Copy` body to resend.
- After every Android edit: run the Android host suite.
- One `Sync` per sync in tests; two syncs means two sync numbers.

## Review round 1 (2026-11-29: data/sync reviewer, completeness reviewer, /code-review high)
- R1 (important) Android Sync Now dropped a failed release silently: now "Save failed" as on Linux; source test checks it.
- R2 (important, Janek decided) Sync Now on a red status released parked files it didn't show: core `indicator::sync_now` releases only while the status lists them, both apps call it. Test `sync_now_releases_only_the_parked_files_it_shows`.
- R3 (minor, both reviewers) a first pass stopping before `start_sync` left its follow-ups on the old number: the number is raised in `run_with` right after the database opens, before the password or the server can fail. Test `a_first_pass_that_stops_early_still_starts_a_sync`.
- R4 (important) `a_network_failure_does_not_count_against_a_file` couldn't fail: asserts "not parked" after the network sync now (mutation: counting a network error fails it).
- R5 (minor) `a_server_error_in_two_syncs_parks_the_file` now checks Sync Now sends it again.
- R6 (minor) 401/redirect on an upload untested: `a_refused_login_or_a_redirect_on_an_upload_counts_against_no_file` (mutation: mapping them to 401 fails it).
- R7 (minor) the write path of LocalFile untested: `a_pulled_file_that_cant_be_written_names_this_device` (mutation: InvalidEvent fails it).
- R8 (minor) rows of files 26.11.1 uploaded after a downgrade stayed parked: deleted at open. Test `a_file_an_older_release_uploaded_is_no_longer_parked`.
- R9 (nit) a 429 on the leftovers still uploaded the whole log: ends the round. Test `a_rate_limit_on_the_leftovers_stops_the_round`.
- R10 (pre-existing) push-local recovery kept parked files parked: it releases them. Test `prepare_push_local_recovery_releases_parked_files`.
- Docs: design.md 404 vs 409 in the strict double, GTK refresh per try; `SyncFailureKey::Server(None)` doc.
- Set aside: leftovers under the threshold wait until it is passed again (the requirement says "more than the threshold"; deleting them on every sync would read the manifest on every sync). The Test button and pulls waiting out 429 (up to 7x30 s per request) is the approved design ("waits like every request"). #543 (unreadable local file skipped) stays left out as approved; back on OPEN-ISSUES in step 5.
- Round 2 fix reviewer: PASS; one minor (the comment claimed "before anything can fail", but the database open comes first): comment and docs narrowed. A first pass failing at the database open itself still leaves its follow-ups on the old number; nothing is lost, the file waits one sync (set aside).

## Review round 2 (fix reviewer: PASS, one minor; /code-review high)
- R11 (important) a first pass failing at the database open left its follow-ups on the old number: the drain keeps a `new_sync` flag that core clears only once a pass started the sync (the coordinator is back to `drain(FnMut())`). Test `a_pass_that_cant_open_the_database_starts_no_sync`, plus `a_first_pass_that_stops_early_still_starts_a_sync`.
- R12 (nit) `sync_now` swallowed a failed read: reads the parked files itself, so the error reaches "Save failed".
- R13 (nit) docs: `StatusButton::SyncNow`, task 3.4; the compaction log names the leftover deletes on their own line.
- Janek, round 2: a lasting red status keeps parked files parked and unlisted until it turns green ("So lassen").
- Set aside: after a pull error the push's own failure only reaches the log, Janek's earlier decision ("So lassen"); a password revoked shows on the pull already. The push-local recovery isn't one transaction: older than this change, it is #255/#263 (P8, next change).

## Review round 3 (fix reviewer and /code-review: minor findings only, so no further round)
- R14 the apps' `new_sync` placement was unpinned: source tests in both apps check it is set once before `drain(` and handed to each pass.
- R15 `sync_now` decided through reads that swallow errors and released every row: it now checks the last error and the listed files itself, every read with `?`, in one transaction, and releases only the rows of files still here (`uploads::release`; `release_all` is gone). Tests `sync_now_releases_only_the_parked_files_it_shows` (deleted file's row stays), `a_sync_now_that_cant_read_says_so`.
- R16 the open-time cleanup ran before the move of the old list: now after it, in its transaction. `a_list_from_the_last_release_stays_parked` covers an entry already known.
- R17 Android Sync Now without a database said nothing: "Save failed".
- R18 `a_pass_that_cant_open_the_database_starts_no_sync` now also shows the next pass raises the number; its scenario is in the delta; `run_attempt`'s doc says "got past opening the database".
- Passed at once: `a_sync_now_that_cant_read_says_so` (R12 already returned the read error).

## /simplify (2026-11-29, four angles), all applied
- One scripted test double `fake::Scripted` (list and put scripts, `refused` count, `on(inner)`) replaces `PutRule`, `PutAnswers503`, `PutFails` and the runner's own; one `fake::with_audio` with `BELL`/`GUIDE` replaces the two setups; runner tests share `pass(..)`; `status_of` replaces `is_status`; dead test state and stale docs gone.
- `UploadRefusal` deserializes 26.11's list and reads back with `status()`; the migration moved to `uploads::adopt_old_list` and runs only while the key is set; `release_v26_11_1_database` replaces `test_helpers::init`; `break_upload_failures` gone (`test_helpers::sql`).
- `db/upload_failures.rs` uses `query_rows`/`query_one`; one joined query gives the names; rows of known files are filtered when read, not deleted at every open.
- `uploads::listed` is the one rule for "listed": `not_uploaded` and `sync_now` both use it; `uploads::forget_all` for `adopt_account` and the push-local recovery.
- `WebDavError::status()` and `folder_exists()`: the push keeps `Option<u16>`, the reason map uses `status()`, `ensure_dir` and the transport's log share `folder_exists`.
- `SyncCoordinator::drain` holds the `new_sync` flag and hands it to each pass (test `drain_hands_its_passes_one_new_sync_flag`); the apps' flag lines and their source-text tests are gone.
- `run_with` records its outcome in one place.
- Skipped: moving the parked filter into SQL (it would write `lasting` a second time, in SQL).

## Review round 4 (fix review of /simplify, and /code-review: minor findings only, so no further round)
- R19 "Wipe Local" left failed-upload rows that the emptied trackers no longer hid: it forgets them. Test `prepare_wipe_local_recovery_forgets_failed_uploads`.
- R20 `a_list_from_the_last_release_stays_parked` now checks the status lists the moved file by name and Sync Now releases it (passed at once: the behaviour existed).
- R21 the old list was read before the move's write lock: read again inside it.
- R22 a failed audio upload skipped compaction: it runs unless the network is gone. Test `compaction_runs_when_an_audio_upload_fails`.
- R23 the not-uploaded list sorted by uuid: by name now. A failed move of the old list no longer stops the database from opening (logged; the next open tries again). An unreadable parked list is logged. `push`'s doc names its new error.

## Hand-over (2026-11-29)
- Suites: meditate-core 1646 + integration 4/11/3, meditate-android 311, meditate (GTK) 197; clippy host, CI form (-D warnings) and Android target clean; check-specs green.
- Non-test lines: 58,689 -> 58,691 (+2).
- Proposed commit message:

    core, gtk, android: sync errors without the smeared state

    A failed audio upload has one row in a new table, counted by SQLite
    per sync, and a sync number replaces the clock, so a retry or a
    follow-up pass is never "the second sync". A 429 is waited out for
    every verb but DELETE, a network failure is tried again after 5 s
    and 10 s in core (Linux too), and one map turns statuses into errors
    and errors into the reasons the status and the connection test name.
    A full disk names this device. Compaction deletes its leftovers
    first and stops at a rate limit. Sync Now releases only the parked
    files the status shows.

    REFACTORING #252, #256, #257, #260, #403; bugs #264, #266, #267, #544.

    Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
