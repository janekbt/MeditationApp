# Tasks: sync-files

Base: 9095f7756d0859fc00f106c6b4d46f8e85a5ec2f; suites on it: meditate-core 1646 + integration 4, 11, 3 ok, meditate-android 311 ok, meditate (GTK) 197 ok (2026-11-29, run before the commit of this same tree). Base non-test LOC: 58,691.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (Android UI: `ui.rs`, `main.slint`)
- [x] 1 Understand (say-back: Janek "go"; decisions in proposal.md)
- [x] 2 Propose (approved: Janek "go" 2026-11-29)
- [x] 3 Build (suites: core 1657 + 4, 11, 3; android 312; gtk 197; clippy host, CI form and Android target clean)
- [x] 4 Review (two reviewers, data/sync and completeness, plus `/code-review`), then `/simplify` after the last review: five rounds, the fifth minor-only; `/simplify` applied
- [x] 5 Specs, docs, list (check-specs: only the living spec's two replaced test names, which the MODIFIED requirement replaces at archive; ARCHITECTURE, ENTITIES, REFACTORING with #253/#259/#298/#87 and two #261 bullets out and two hardware checks, OPEN-ISSUES with #165/#265/#543 out)
- [x] 6 Verify and hand over (refactor package: simulated tests; hardware checks in REFACTORING.md "Hardware tests after the refactoring"; non-test LOC 58,691 -> 58,684)
- [x] 7 Ship (deltas merged, folder archived, check-specs green; committed and pushed on Janek's "go")

## Review Focus
- A second device -> nothing new on the wire; a peer only sees that a file isn't there yet, as before.
- An old database -> the table is new in this unreleased beta; 26.11.1 has none; two new status values only.
- A deleted file with a parked download row -> the list shows only files still here (existing filter); Sync Now releases it.
- A file deleted locally while it uploads -> the open handle keeps its bytes; the row's delete event wins on peers, as today.
- A file that changes while it uploads -> Content-Length is the size at open; a longer or shorter file fails that PUT as a network error and the next sync sends it (no partial file at the real name: `.tmp` then MOVE).
- A kill or a full disk mid-download -> only `<name>.part` is left; the orphan sweep removes it; `a_file_that_cant_be_saved_names_this_device_and_still_pushes` still holds.
- A 429 on an upload after part of the body was sent -> the body is rebuilt and rewound per try: "The upload is rate limited first".
- The network retry a few seconds later -> a parked download is skipped in the retry (same skip rule as uploads).
- A server error on a download, then the network retry -> the retry shares the sync number: the file is not requested again and the sync keeps failing with its status (`FailedThisSync`), as for uploads.
- Another language -> the two translation scenarios.
- An empty list -> the status shows no list (existing indicator tests).

## 1. Transport streams
- [x] 1.1 `WebDav::get_to(path, max, out: &mut dyn Write)`; `get` a provided method over a `Vec`; Content-Length over the cap -> `ResponseTooLarge` before the body. Files: `sync/webdav.rs`, `sync/fake.rs`, test doubles in `sync/orchestrator.rs`. Proof: `get_to_writes_a_body_over_ten_megabytes`, `a_body_announced_over_the_cap_is_not_read` FAIL then PASS.
- [x] 1.2 `WebDav::put_file(path, &File)`; `send` builds the body per try (a file rewound). Proof: `put_file_sends_the_file`, `a_rate_limited_file_upload_is_sent_again_whole`.

## 2. One atomic write
- [x] 2.1 `write_atomically(path, suffix, write)` in core; `data_io::replace_file` and the sync download use it; diag's trim uses it with 0600. Proof: `trimming_keeps_the_log_private` FAIL then PASS; data_io's and the sync's existing write tests stay green.

## 3. Orchestrator
- [x] 3.1 One list of audio files (kind, uuid, local, remote, cap) for pull and push; one pull loop streaming into `.part`; caps `MAX_CUSTOM_*`; no second check. Proof: existing pull tests stay green.
- [x] 3.2 Too large to download: parked at once, listed, skipped until released; success clears the row. Files: `sync/uploads.rs`, `sync/orchestrator.rs`, `sync/indicator.rs`. Proof: `a_sound_over_the_limit_is_listed_and_not_requested_again`, `sync_now_fetches_a_file_that_is_small_enough_now`, `a_guided_file_over_the_limit_is_cut_off_and_listed` (replace `pull_drops_a_sound_just_over_the_cap`, `pull_skips_a_sound_too_large_to_download`).
- [x] 3.3 A server error on one download: the rest goes on, push runs, the sync fails with it. Proof: `a_server_error_on_one_download_lets_the_rest_sync`, `a_refused_login_on_a_download_stops_the_sync`.
- [x] 3.4 Upload from the open file; open fails (not NotFound) -> parked as unreadable. Proof: `an_unreadable_file_is_listed_and_the_rest_syncs`.
- [x] 3.5 Id cap 128 bytes on the audio file (see R4.1). Files: `sync/orchestrator.rs`. Proof: `a_row_with_an_id_too_long_for_a_file_name_is_skipped`.

## 4. Apps
- [x] 4.1 GTK: heading "Some files weren't synced", two lines; po via `build-aux/update-translations.sh`, nine languages. Proof: `every_language_translates_every_text`; `msgfmt --check`.
- [x] 4.2 Android: `Tr` functions, `ui.rs` lines, nine `.po`. Proof: `the_file_lines_are_translated`; `msgfmt --check`; Android target clippy.

## Notes
- Builder questions (fresh agent, 2026-11-29), settled as my calls:
  - Which download errors go on: only `Server { .. }` (and `NotFound`, skipped as today). A 429 that outlasts its waits, a redirect, a refused login, a lost connection or an unreadable reply stop the sync, as on uploads.
  - Only audio downloads defer their error: `pull()` carries it out, push runs, the sync then fails with it (the pull's reason wins, as today). An event batch answering 500 still stops the pull as today.
  - Unreadable: any open error except `NotFound` parks at once (Janek's "sofort geparkt"; the list and Sync Now show it).
  - Id cap 128 only for the file kinds (`bell_sound_*`, `guided_file_*`), the only ones that become file names; other kinds unchanged.
  - The "known as uploaded" filter applies to upload rows only; a "too large to download" row shows even for a file once uploaded from here.
  - Pseudo-statuses: 1 = too large to download, 2 = unreadable, beside 0 = too large to sync; all three lasting.
  - `a_body_announced_over_the_cap_is_not_read`: a raw server that announces a big Content-Length and then stays silent; the call must return `ResponseTooLarge` well within the read timeout.
- Passed at once, behaviour existed: `put_file_sends_the_file` and `get_to_writes_a_body_over_ten_megabytes` (they test the new methods' plain path, which the stub already was); `a_refused_login_on_a_download_stops_the_sync` (a 401 stopped the pull before; it now guards the new go-on rule); `sync_now_fetches_a_file_that_is_small_enough_now` (an oversized file was retried every sync before; with parking it now needs Sync Now).
- `a_download_too_large_shows_for_a_file_uploaded_from_here` (uploads.rs, my call from the builder questions) was written after its filter: proved by a mutation (status 99 in the filter: FAIL; restored: PASS).
- The orchestrator's old `pull_drops_a_sound_just_over_the_cap` and `pull_skips_a_sound_too_large_to_download` are replaced by the three new size scenarios (the delta MODIFIES their requirement).
- The trait's `get` is now a provided method over `get_to`; test doubles implement `get_to` and `put_file`.
- Also done here: #261's "`if pushed > 0 || ...` is always true" (the push log line), and its `write_whole_file` bullet (through #298).

## Review round 1 (two reviewers, data/sync and completeness, plus `/code-review` high)
Janek's decisions on two findings (2026-11-29): a server error on a download counts and parks as on uploads; a lost connection on a download still lets the push run.
Fixes:
- R1.1 A server error on a download goes through `uploads::fail` (lasting parks at once, else after a second sync, listed as "refused by the server"); `FailedThisSync` in the same sync fails it again without a request. Proof: `a_server_error_on_a_download_in_two_syncs_parks_the_file`, `a_lasting_refusal_parks_the_download` (FAIL then PASS); `a_server_error_on_one_download_lets_the_rest_sync` now starts a new sync between its two.
- R1.2 A lost connection on a download ends the downloads, the push runs, the sync fails with it (`PullStats::failed_download` holds the error). Proof: `a_lost_connection_on_a_download_still_uploads` (FAIL then PASS).
- R1.3 After a failed download, a push that loses the connection wins (the runner retries); any other push error is logged. Proof: `a_lost_connection_on_the_push_wins_over_a_failed_download` (FAIL then PASS).
- R1.4 The log trim sets 0600 itself (a log an older trim left at 0644). Proof: `trimming_keeps_the_log_private` now starts from 0644 (FAIL then PASS).
- R1.5 A chunked body over the cap: test for the streaming cut-off. Proof: `a_chunked_body_over_the_cap_stops_one_byte_past_it` (passed at once; mutation without the `copied > max_bytes` check: FAIL).
- R1.6 A row already holding an id over 128 bytes has no audio file (`fits_a_file_name`, shared with the event check). Proof: `a_row_with_an_id_too_long_for_a_file_name_is_skipped` (mutation without the filter: FAIL).
- R1.7 The cap counts bytes: test renamed `an_id_over_128_bytes_is_not_well_formed`, scenario says bytes.
- R1.8 `write_atomically` copies the old mode only as a courtesy (a refused chmod no longer fails the CSV export).
- R1.9 `KeepWriteError` ignores `Interrupted`, which `write_all` retries.
- R1.10 Doc comments in `indicator.rs` and `db/upload_failures.rs` say "synced"; the unreadable test also checks Sync Now releases the file; the size scenario's WHEN says the row is on this device.
Rejected:
- A local write error on one download stops the other downloads (`/code-review`, pre-existing): a full disk or a refused folder hits every file the same way, the push still runs and the status names this device; the one per-file case (a name too long) is now filtered (R1.6).

## Review round 2 (fix reviewer plus `/code-review` high)
Fixes:
- R2.1 A failed download drops the file from its known tracker in the same transaction (`uploads::fail_download`, `Database::forget_known_remote`), so a file this device had before is listed and skipped like any other; the status-1 exception in the `UNKNOWN` filter is gone. Proof: `a_refused_download_of_a_file_known_here_is_listed` (FAIL then PASS); `a_download_too_large_shows_for_a_file_uploaded_from_here` now goes through `fail_download`.
- R2.2 A failed push wins over a failed download (the download error is logged). Proof: `a_failed_upload_wins_over_a_failed_download` (507 and a lost connection; FAIL then PASS), replacing `a_lost_connection_on_the_push_wins_over_a_failed_download`.
- R2.3 A rate limit that outlasts its waits on a download is handled like a lost connection, and either replaces an earlier server error (the runner retries it). Proof: `a_lost_connection_on_a_download_still_uploads` now runs both (FAIL then PASS for the rate limit).
- R2.4 The id cap applies to inserts only: an existing long-id item still takes its updates and delete. Proof: `an_id_over_128_bytes_is_not_well_formed` (FAIL then PASS).
- R2.5 The long-id test uses a sound with a guided file behind it.
- R2.6 The two-syncs test also checks that Sync Now requests the file again.
- R2.7 The log trim's 0600 is best effort (a file system that refuses chmod still gets its log trimmed).
- R2.8 Each remote audio folder is made just before its first file (sounds go up even if the guided folder is refused), as before the change.
- R2.9 The unreadable test returns early when run as root.
Rejected:
- A 413 or 507 answering a GET is listed with the upload wording ("too large for the server", "the server is full") (`/code-review`, nit): servers send these to uploads; on a GET the line still names the file and Sync Now retries it. A new wording would be a new string in 18 files for a case not seen.

## Review round 3 (fix reviewer plus `/code-review` high)
Fixes:
- R3.1 The id cap covers inserts and updates of bell sounds and guided files; only a delete passes (an update would recreate a skipped insert's row through the recompute). Proof: `an_id_over_128_bytes_is_not_well_formed` with an update (FAIL then PASS).
- R3.2 A lost connection after a server error on an earlier download ends the sync with the network error. Its test case exposed that `push_file` reported a failed download's row (`FailedThisSync`) for a file not on this device, which made the push fail with the download's status; `push_file` now looks for the local file first. Proof: `a_lost_connection_on_a_download_still_uploads`, its third case (FAIL then PASS).
- R3.3 `a_refused_download_of_a_file_known_here_is_listed` also checks that Sync Now requests the file again.
- R3.4 The scenario "The upload fails too" says it is the upload of this device's sessions (an audio upload's lasting refusal parks the file instead).
- R3.5 (`/code-review`) A row whose id can't be a file name is logged (`sync.files`) when its file is left out; `pull()`'s doc names `failed_download`; `write_atomically` removes a killed write's leftover before it creates the temporary file (a read-only copied mode no longer blocks the next export); EVENTS.md states the id cap.
Rejected (`/code-review` round 3):
- A redirect on one audio download stops the sync before the push (important): Janek's approved rule, "a refused login or a redirect stop the sync at once"; a redirect is about the server's address, so the push would be redirected too.
- A full cache rebuild skips the insert of a row an old peer gave an id over 128 bytes: no build mints such ids (all are UUIDs, 36 bytes); only a hand-made peer can, and its file could never be relied on.
- A read error from the local file in the middle of an upload shows as a network error: it is shown and retried, not lost; telling it apart needs a reader wrapper ureq's sealed body trait doesn't allow without dropping the per-try rewind.
- A chunked download over the cap on a nearly full phone shows "couldn't be saved" instead of "too large": both name the problem on this device; a server announcing the size (Nextcloud does) is refused before any byte.

## Review round 4 (fix reviewer plus `/code-review` high)
Fixes:
- R4.1 The event-level id cap (R1.6, R1.7, R2.4, R3.1) is gone: a delete it let through recomputed the row from the skipped insert, so the rule kept being bypassed for a case no build produces (all ids are UUIDs). What #165 needs stays: an item whose id is over 128 bytes gets no audio file (logged), so its name can't fail every sync. `db/error.rs`, `db/mod.rs`, EVENTS.md are back to the base. Proof: `a_row_with_an_id_too_long_for_a_file_name_is_skipped` (mutation earlier: FAIL); the scenario was reworded to match.
- R4.2 `write_atomically`'s removal of a leftover temporary file has its test. Proof: `a_read_only_leftover_does_not_block_the_next_write` (mutation without the removal: FAIL).
- R4.3 The third case of `a_lost_connection_on_a_download_still_uploads` also checks the session went up.
Set aside (fix reviewer round 4, minor): the long-id log line is written in pull and in push of each sync; such ids only come from a hand-made peer.
- R4.4 (`/code-review`) An item whose id is over 128 bytes is listed as unreadable (once, then parked) instead of a log line. Proof: `a_row_with_an_id_too_long_for_a_file_name_is_skipped` asserts the list (FAIL then PASS).
- R4.5 proposal.md and the Review Focus say what the code does since round 1 (downloads count and park; the network retry doesn't request a failed file again).
Rejected (`/code-review` round 4):
- One download that keeps losing the connection keeps the files after it from coming (pre-existing): Janek chose that a lost connection ends the downloads of that sync; the push still runs, the status says "Network error".
- 413/507 on a GET use the upload wording: as rejected in round 2.
- The push log line on every push: it is only reached when events went up (the empty path returns before it), as the old always-true condition was.

## Review round 5 (fix reviewer plus `/code-review` high), the last
Fixes:
- R5.1 A long-id item that an older build recorded as uploaded is dropped from its tracker when listed (`fail_download`), so the known row can't hide it. Proof: `a_row_with_an_id_too_long_for_a_file_name_is_skipped` records it known first (FAIL then PASS).
Set aside (fix reviewer, minor): a long-id item on a device without its file reads "can't be read on this device"; a reason of its own would be a new string in 18 files for hand-made peers only.
- R5.2 (`/code-review`) A download that parks or counts its file writes a log line (`sync.pull.too_large`, `sync.pull.refused`); three comments say what the code does now.
Set aside (`/code-review` round 5, all minor or pre-existing; no sixth round):
- A file the server answers 404 for (a peer parked its upload) is requested every sync and never listed (pre-existing): counting a 404 is a behaviour change beyond the approved proposal, a question for Janek at the hand-over.
- A full disk on one download stops the downloads after it and repeats every sync (pre-existing): the status names this device; counting it is the same question.
- A download that always loses its connection is never counted: Janek's rule from round 1.
- The long-id wording: as in round 5 above.
- A failed push hides a counted download failure for that sync: the download is counted and listed at its second failing sync.
- The push log line: only reached when events went up.

## /simplify (four angles), applied
- `get_to` returns the server's result around `out`'s: the copy loop tells a write error from a network one, so `KeepWriteError` and `fetch`'s remapping are gone; it never writes past the cap and writes in 64 KiB pieces. Proof: `a_write_error_is_the_callers` (mutation reporting it as network: FAIL), `a_chunked_body_over_the_cap_is_cut_off` (now asserts nothing past the cap is written; mutation without the check: FAIL).
- `put_file` is a provided trait method (read and `put`); only the real client streams. The doubles lost their `put_file`, `Scripted::refuse` and the second 409 check are gone.
- `uploads::fail` drops the file from the trackers itself; `fail_download` is gone; `forget_known_remote` takes the uuid only.
- `AudioFile` carries its kind's cap and refresh, so the kind is decided once; the push filters one known set; folders are made per kind.
- The push keeps its first failure as a `WebDavError`, as the pull does.
- `FakeWebDav::get_to` writes from the stored body without a copy; the big test bodies are temporaries.
- One test double: `Scripted` gained a download script and an audio-download counter (`gets`, `failing_gets`, `failing_puts`, `audio_gets`); `AudioGets`, `ThenDrops` and `sync_at` are gone, the new tests use `a_sound_and_a_guide` and `sync_in`.
- The data_io test sits after the module's `use` lines.
Suites after: core 1665 + 4, 11, 3; gtk 197; android 312; clippy host, CI form and Android target clean.


## Added after the hand-over (Janek: "in diesem Paket mitmachen", 2026-11-29), review round 6
- A6.1 A download that answers 404 counts against its file without failing the sync; at the second sync it is parked and listed as refused by the server (404). Inside one sync it is asked again (a follow-up pass may find it), counted once. Proof: `a_download_missing_on_the_server_in_two_syncs_is_listed` (FAIL then PASS); `a_downloaded_audio_file_refreshes_the_guided_list_and_setup` still passes.
- A6.2 A download this device can't save (`LocalFile` from the write) counts against its file (`uploads::NOT_SAVED`, not lasting): the first sync fails with "A file couldn't be saved on this device" as before, the second parks it, lists it as "{name}: couldn't be saved on this device", and the files after it come down. A local folder that can't be made is not counted (it fails every file alike) and stops the pull as before. Proof: `a_file_that_cant_be_saved_in_two_syncs_is_listed` (FAIL then PASS); `a_file_that_cant_be_saved_names_this_device_and_still_pushes`, `a_pulled_file_that_cant_be_written_names_this_device` still pass.
- A6.3 The new line in both apps, nine languages each (wording my call, after the sync reason "A file couldn't be saved on this device"). Proof: `the_file_lines_are_translated`, `every_language_translates_every_text`; `msgfmt --check`.
Suites: core 1667 + 4, 11, 3; gtk 197; android 312; clippy host, CI form and Android target clean.
Review round 6 (fix reviewer plus `/code-review` high), fixes:
- R6.1 `a_file_that_cant_be_saved_in_two_syncs_is_listed` also runs a follow-up pass of the same sync (it must fail with the local error again, nothing comes down). Mutation of the `NOT_SAVED` follow-up branch: FAIL.
- R6.2 `a_file_that_cant_be_saved_names_this_device_and_still_pushes` asserts a folder that can't be made counts against no file. It exposed that `push_file` parked a missing file as unreadable when its folder was a file (ENOTDIR, not NotFound); the push now leaves out every file not on this device (`exists()`), before it makes a remote folder, so a parked download costs no MKCOL either.
- R6.3 A push of audio files without events logs its line too.
Rejected (round 6):
- A 404 parks a file whose peer is still uploading it (`/code-review` important, fix reviewer minor), and its wording "refused by the server (404)": Janek, 2026-11-29: one user, devices don't work at the same time; an own "not on the server yet" reason was built and taken out again.
- An open error other than NotFound parks at once: Janek's rule. A read error mid-upload shows as a network error: as rejected in round 3. A download that keeps losing the connection, and Sync Now releasing only after a good sync: Janek's rules.
- The living spec names the two replaced tests: merged at archive.
No seventh round: round 6's fixes are a test, a filter moved before the folder, a log line.
Suites: core 1667 + 4, 11, 3; gtk 197; android 312; clippy host, CI form and Android target clean.

## /simplify after round 6, applied
- `uploads::error(status)`: what a failure recorded earlier in this sync stands for; pull and push both use it, so a pseudo-status can't show as "Server error (3)". The pull runs a replayed failure through its one match (counting again in the same sync changes nothing) instead of its own per-status arms; only the 404 is asked again. The push keeps its first failure as a `SyncError`.
- Names say "synced" where both directions are meant: `SyncRefusal`, `SyncIndicatorState::NotSynced`, `NotSynced`, `not_synced_line` (both apps), Android `not-synced()` and `file-*` Tr functions; the `Skip` doc covers pull and push. The table keeps its name (renaming it needs a migration).
- Skipped: folding `the_local_file_reason_is_translated` into `the_file_lines_are_translated`: the living spec names the first.
Suites after: core 1667 + 4, 11, 3; gtk 197; android 312; clippy host, CI form and Android target clean.

## Commit message (proposed)
```
core, gtk, android: audio files stream, and one bad file no longer stops the sync

A 100 MB guided file went through memory whole, both ways. Uploads now
stream from the file and downloads into a .part file, cut off at the
cap of their kind; one write-through-a-temporary-file helper serves the
sync, the CSV export and the log trim, which keeps the log at 0600.

One failing download no longer stops everything: the other files still
come down and this device's sessions still go up. A download counts
against its file as an upload does: parked at once for a lasting
refusal or a file over the cap, else at its second failing sync, also
for a file missing on the server or one a full disk can't take. The
status lists them under "Some files weren't synced", with three new
lines (too large to download, unreadable here, couldn't be saved here)
in nine languages in both apps.

P8 package sync-files: REFACTORING #253, #259, #298, #87 and part of
#261; OPEN-ISSUES #165, #265, #543.

Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>
```
