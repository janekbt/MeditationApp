# Tasks: sync-requests

Base: 73df0d9b72e251ce96f7d1d8453721479407006f; suites on it: meditate-core 1667 + integration 4, 11, 3 ok, meditate-android 312 ok, meditate (GTK) 197 ok (2026-11-29, run before the commit of this same code; the commit added only spec and doc changes). Base non-test LOC: 58,684.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Android: only `app.rs` and the startup open in `ui.rs`)
- [x] 1 Understand (say-back: Janek "go"; decisions in proposal.md)
- [x] 2 Propose (approved: Janek "go" 2026-11-29, with the base64/percent crates)
- [x] 3 Build (suites: core 1676 + 4, 11, 3; android 312; gtk 196, one source-text test out; clippy host, CI form and Android target clean)
- [x] 4 Review (two reviewers, data/sync and completeness, plus `/code-review`): two rounds, the second minor-only; `/simplify` applied
- [x] 5 Specs, docs, list (check-specs green; ARCHITECTURE sync and open; REFACTORING P8 ticked, #254/#255/#258/#261 out, #262's helper bullet done, two hardware lines; OPEN-ISSUES batch Q ticked, #92/#100/#263/#268 out, #246 and #228 pointed at `check_integrity`)
- [x] 6 Verify and hand over (refactor package: simulated tests; suites core 1680 + 4, 11, 3, android 312, gtk 196; clippy host, CI form and Android target clean; non-test LOC 58,684 -> 58,505; hardware checks in REFACTORING.md)
- [x] 7 Ship (deltas merged, folder archived, check-specs green; committed and pushed on Janek's "go")

## Review Focus
- An old database -> a failure stored by 26.11.1 (`""`, the two bare strings, JSON) reads as before: `an_error_from_before_reasons_shows_no_reason` stays green and the new `kinds_stored_by_the_last_release_still_route` (indicator.rs) pins the two bare strings; no schema change.
- 26.11.1 opening a database this release wrote -> the same formats are written, so it routes the same.
- A second device -> pulled events marked synced: compaction still serialises every event; "Push My Data" flags all; a peer's batch is never forwarded, which no case needs (#92 in OPEN-ISSUES).
- A replayed event that is a duplicate of a pending local one -> it is on the server (its batch was pulled), so it no longer waits for upload (R1.6).
- A database the app hasn't opened yet in this build (the worker first) -> `open_for_sync` is the full open, so it migrates as before.
- A peer that compacts between our pull and our compaction -> the deletes of batches already gone fail and are tolerated, as today; the manifest union keeps them.
- A local import during a sync -> its own write starts the follow-up sync, which builds a new audio list.
- The events folder deleted by a peer mid-sync -> the listing said it existed, the push's PUT fails with 409, the sync fails; the next pull finds no folder while batches are known and shows "remote data lost", as a wiped server does.
- An empty list -> no events, no audio: `a_sync_with_nothing_new_lists_once_and_sends_nothing`.
- Another language -> no text changes.

## 1. Failure state (#254)
- [x] 1.1 `LastFailure`, one writer and reader, each write one transaction; `state_from_db` one query; `derive` out; runner one match. Files: `sync/settings.rs`, `sync/indicator.rs`, `sync/runner.rs`, `db/sync_state.rs`. Proof: the existing indicator, runner and settings tests stay green (refactor); the `derive_*` tests become `state_from_db` tests; `kinds_stored_by_the_last_release_still_route` PASS at once (guard, behaviour exists).

## 2. Reset (#255, #263, #268)
- [x] 2.1 `reset_remote_trackers` in one transaction for adopt and push-local. Proof: `a_push_local_cut_short_changes_nothing`, `a_reset_for_a_new_account_cut_short_changes_nothing` FAIL then PASS (a trigger makes the event update fail).
- [x] 2.2 Normalised account marker. Proof: `the_same_server_written_another_way_is_the_same_account` FAIL then PASS; `a_path_written_another_way_is_another_account` PASS (guards the normalising).

## 3. Pulled events (#92)
- [x] 3.1 Replay stores `synced = 1`. Proof: `a_pulled_event_is_not_uploaded_again` FAIL then PASS; `push_local_after_pulling_uploads_the_pulled_sessions_too` PASS (guards "Push My Data"). Reword `tests/sync_roundtrip.rs:857`.

## 4. Worker open (#100)
- [x] 4.1 `open_for_sync` (the open with the sync busy timeout from the start), `check_integrity` from both startup opens. Proof: `a_sync_starts_while_the_app_holds_a_write` FAIL then PASS.

## 5. Requests per sync (#258)
- [x] 5.1 MKCOL only after a `NotFound` listing (or no pull). Proof: `a_sync_with_nothing_new_lists_once_and_sends_nothing` FAIL then PASS; `a_missing_events_folder_is_created_before_the_upload`, `two_syncs_with_audio_files_work_against_a_strict_server` PASS.
- [x] 5.2 Compaction from the pull's listing plus the pushed batch. Proof: `compaction_uses_the_listing_of_its_sync` FAIL then PASS; the compaction tests stay green.
- [x] 5.3 Lazy event ids, `COUNT(*)` log, audio list and bell set once, two transactions. Proof: existing pull and push tests stay green (no visible change).

## 6. The rest of #261
- [x] 6.1 Helpers for listing, manifest read, batch upload; batch name parse without allocation; progress callback and `push`/`sync` pairs out; coordinator steps private (the two source-text tests out); runner's unreachable arms out (with 1.1); `last_segment` helper; `fake` doc corrected; base64 and percent coding through the crates (Cargo.toml, Janek's go; Cargo.lock only gains the two edges). Proof: suites green.

## Review round 1 (two reviewers, `/code-review`)
- [x] R1.1 Both: a failed "Push My Data" or "Wipe Local" preparation only reached the log. Both apps now show "Save failed" (the existing string), also when the database can't be reached; scenario "The app says ..." (MANUAL).
- [x] R1.2 Both: the account marker was stored normalised, so 26.11.1 after a downgrade would see another account. Stored as typed again; only the comparison normalises.
- [x] R1.3 Stale comments (`sync_with_progress`, the busy timeout, `sent`) and ARCHITECTURE's `sync_with_progress`.
- [x] R1.4 The #268 tests now also assert the events (pending or not), the THEN.
- [x] R1.5 Repro probe after the Cargo.toml change: in REFACTORING.md "Hardware tests after the refactoring", with a real-Nextcloud sync check.
- [x] R1.6 `/code-review` (pre-existing, made reachable by #92): an upload whose local record failed went up again after the next pull. A pull now marks the events of a new batch it already holds as on the server; scenario "An upload whose local record failed", `a_batch_this_device_sent_but_did_not_record_is_not_sent_again` FAIL then PASS.
- [x] R1.7 `/code-review`: a pull failing on an unreadable batch brought both MKCOLs back every sync; the folder counts as seen once the listing succeeds. `a_failed_pull_still_knows_the_folder_is_there` (written after the fix; proved by a mutation: without the early `listed` FAIL, restored PASS).
- [x] R1.8 `/code-review`: the rewritten tests' `assert!(a == b)` became `assert_eq!`, repeated asserts dropped.
- Rejected: `/code-review`'s "a peer compacting between our pull and our compaction compacts again": two devices syncing within seconds of each other past the threshold; one extra consolidated upload, deletes tolerated; sync is one user's backup (no two devices at once).
- Not done here: `/code-review` (pre-existing): a failing integrity check only reaches the log. That is OPEN-ISSUES #246 (P11, with #228); its note now points at `check_integrity`.
- Rejected: a test for `check_integrity` (completeness reviewer): it only logs; a database damaged so that `quick_check` fails but the open succeeds can't be made reliably in a test, and "a clean one logs nothing" would test SQLite.

## Review round 2 (fix review, `/code-review`): minor only, so no further round
- [x] R2.1 Fix review: a test pins the marker as typed (`the_same_server_written_another_way_is_the_same_account`).
- [x] R2.2 Fix review: the audio list's doc moved to `read_audio_files`.
- [x] R2.3 Fix review: Android closes the recovery dialog before the "Save failed" notice, as Sync Now does.
- [x] R2.4 `/code-review`: re-saved another way, the marker kept the old spelling, so a downgrade to 26.11.1 would reset; it now takes the new spelling without a reset. `the_marker_follows_the_spelling_saved_last` FAIL then PASS.
- [x] R2.5 `/code-review` (pre-existing): a failure with an empty text (a keyring error with no message) was recorded as a success. `record_failure` stores "sync failed" for it. `a_failure_without_text_is_still_a_failure` FAIL then PASS.
- [x] R2.6 `/code-review`: two Review Focus lines described the old behaviour; two test names named the deleted `record_sync_error`.
- Rejected: `/code-review`'s "an audio file imported during the pull goes up only in the follow-up sync": the import's own write starts that follow-up right after this pass (the coordinator's drain); a peer counts one quiet 404 at most and parks only after a second sync without it. Proposal (my call) accepted that; one user, devices not at once.
- Not done here (again): the integrity check that only logs is OPEN-ISSUES #246.

## /simplify (four angles)
- Done: `listed` is an argument from `pull_listing` through `push_after_pull` to compaction instead of a field (no call-order rule; the listing is moved, not copied); the pull builds the known batches in its loop (no second filter); "forget the server" has one spelling (`wipe_local_event_log` calls `reset_remote_trackers`; `uploads::forget_all` gone); `state_from_db` uses `settings::account` and `settings::failure`, the rules `nextcloud_account_from_db` and `last_failure` use; `mark_events_on_server` does nothing when nothing waits; `SYNC_BUSY_TIMEOUT` private; `same_account` parses with `split_once`; `audio_gets` counted from the request log; `CountingGet` replaced by `Scripted`; the `no_dirs` helper in all 84 places (#262's helper bullet); `sent` uses `pending_event_count`.
- Skipped: GTK `write_ok` for the recovery failures: it needs an anchor widget and the dialog is closed by then; `show_in_view` is the anchor-free path (as `local_folder.rs`). Saving the URL normalised (altitude): the comparison would still need to normalise markers stored by 26.11.1, so the rewrite of the spelling stays, and the field would show a lowercased host. `sync_states`' SQL string per call: two small allocations, the statement is cached.

## Commit message (proposed)
```
core, gtk, android: sync asks less and resets in one write

The last P8 package (REFACTORING #254, #255, #258, #261) with batch Q
(#92, #100) and bugs #263 and #268:

- The failure state is one reason in 26.11's formats, read with the
  account in one query (the Linux status polls every 2 s).
- A new account and "Push My Data" reset the trackers in one write; a
  reset cut short changes nothing. When "Push My Data" or "Wipe Local"
  can't prepare, both apps say "Save failed".
- The same server written with a trailing slash or another case in its
  host is the same account.
- Pulled events count as on the server and aren't uploaded again; an
  upload whose local record failed isn't sent twice.
- The sync worker's open waits out an app write; the integrity check
  runs once at app start.
- One listing per sync: folders only when missing, compaction reuses
  it; lists read once; a pull's and a push's records are one write.
- base64 and percent coding through the crates ureq already builds
  (two Cargo.lock lines, no new version).

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```

## Notes
- Passed at once, behaviour existed: `a_path_written_another_way_is_another_account` (guards the normalising); `push_local_after_pulling_uploads_the_pulled_sessions_too` (guards "Push My Data" after #92); `kinds_stored_by_the_last_release_still_route`; `a_missing_events_folder_is_created_before_the_upload` (guards the MKCOL after a missing listing).
- #92 changed what four tests read: three checked "recorded" through `pending_events` (now `all_events`); `a_suffixed_preset_starred_here_still_heals` modelled a new device fed by one peer forwarding the other's events, so the new device now exchanges with both, as a server would.
- Two compaction tests called `maybe_compact_events` on a fresh `Sync`; compaction now reads its sync's listing, so they pull first (`compaction_keeps_a_batch_this_device_never_pulled` then pushes B's batch after A's pull, which is its scenario).
- A pull with no new batch opens no write (the replay transaction only when a batch arrived).
- Builder questions (fresh agent, 2026-11-29), settled as my calls: the worker keeps the full open with the sync timeout (the version can't tell a migrated database); Android's coordinator source test keeps its indicator guard; files of pulled deletes go after the commit; one manifest fetch, two policies; `listed` is the known listing after the records plus the committed push; the dropped small items are named in the proposal; #268 without port or percent forms.
