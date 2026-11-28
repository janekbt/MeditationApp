# Lessons from sync-errors (first try, thrown away 2026-11-28)

The first P8 change ("sync-errors": #252, #256, #257, #260, #403; bugs #264, #266, #267) took eleven review rounds and still turned up important problems in the last one. Janek stopped it: "das spricht eindeutig dafuer, dass wir strukturell ein Problem haben". This file holds what that try built, what broke, and how each break was patched, so the redesign rules the classes out instead of patching cases.

The thrown-away code: `~/.cache/meditate-notes/sync-errors-v1.patch` (diff against 654576f) and `~/.cache/meditate-notes/sync-errors-v1-change/` (its change folder with all eleven review rounds). Reference only; nothing from it is to be pasted back.

## What the first try did (and what the user decided)

- Rate limit (429) waited out inside `HttpWebDav::send` for every verb: Retry-After, else 1, 2, 4 ... 30 s, at most eight tries; Retry-After over 30 s fails at once. `backoff.rs` and the PUT-only retry deleted. A DELETE tries once (it is always a best-effort cleanup).
- Network retry moved from Android's UI loop into core's runner (5 s, 10 s), so Linux got it too.
- `WebDavError::Conflict` removed: every status keeps its number; MKCOL treats 405 (and later 409) as "exists"; MKCOL sends a trailing slash (nginx answers 409 without it).
- `SyncError::LocalFile` and `SyncFailureKey::LocalFile`, shown as "A file couldn't be saved on this device" (Janek chose the wording; nine languages, both apps).
- The connection test returns `Result<(), SyncFailureKey>` through the same `From<&WebDavError>` as the sync status; 404 is `NotWebDavRoot`; its English texts and GTK's copied tests went.
- Audio uploads: a lasting status (most 4xx, 507) parks the file; a passing one (5xx, 400, 404, 408, 409, 423) lets the other files go up and fails the sync at the end. Janek: park a file that fails again on a later sync ("Beim 2. Mal parken"). Built as `UploadRefusal::FailedOnce { status, at }` / `FailedTwice(status)` in the refused-uploads JSON list, with "later" meaning at least 10 minutes after the first failure.
- #544 (found in review, Janek: "loesen, nicht aufschreiben"): a Retry tapped during a sync was undone when the sync wrote back the list it read at its start.
- #543 (found before building, put on OPEN-ISSUES): an audio file that can't be read for upload is skipped silently. Lost in the revert; re-add it.
- Janek: after a pull error, the push that still runs reports its own failure only to the log ("So lassen").

## The problems, by class

### 1. Per-file upload state smeared over five places (most rounds)
The refused-uploads list is one JSON blob in `sync_state`, read at the start of `push_files`, changed in memory by `push_file`, written back at the end, read again by the indicator, cleared by both apps' Retry and by `adopt_account`. Each new rule ("park the second time") had to be re-taught to every one of them, and each review found the next place it didn't hold:
- the mark was dropped before the upload, so a timeout between two 504s lost it (fix: replace only on a new outcome);
- a Retry tapped mid-sync was overwritten (fix: write only this pass's diff, in one transaction; then the diff itself needed a transaction);
- Retry cleared the failed-once marks, restarting the clock on every tap (fix: keep marks on Retry);
- `adopt_account` used the Retry helper and so kept the old server's marks (fix: wipe all there);
- marks for deleted files stayed forever and parked the file after Undo (fix 1: forget after a day, which broke daily-sync devices; fix 2: forget marks of missing rows, which then also dropped parked entries during an Undo window; fix 3: forget only failed-once marks of missing rows);
- Sync Now on a server error released parked files the status didn't show (fix: release only while the status lists them);
- the indicator had to filter `FailedOnce`, and both apps had to match a variant they must never show.
Root cause: there is no single owner of a file's upload state and no transaction around "decide and record"; the state is a whole-list blob rewritten from a stale copy.

### 2. "The next sync" has no definition (rounds 2 to 9)
Parking on "the second sync" needed to tell a later sync from: the runner's network retry in the same attempt (5 s later), the coordinator's follow-up pass (a save or resume during a sync), a wrong clock, a device that syncs once a day, an account switch. Patches: an in-memory set on `Sync`, then a wall-clock `at` with a 10-minute window, then clamping a future `at`, then keeping the first `at` on repeats, then an in-memory map again so retries don't resend. Root cause: the code has no notion of a sync attempt or generation; time stood in for it.

### 3. Retries at four layers that don't know each other
HTTP 429 waits inside `send`; network retries in the runner (re-running the whole pass: pull, push, compaction); per-file passing errors across syncs; coordinator follow-up passes. Breaks: the network retry re-uploaded files that had just answered 503; it counted as "the next sync"; it ran against an account the user had changed during the wait (checked before the sleep at first); it lost the first try's pulled refresh (each pass resets `Sync.refresh`); a delete waited out a 429 per batch (an hour for compaction); compaction re-uploaded the whole log every sync when its deletes were rate limited; an early return then stopped compaction for good on one undeletable batch.
Root cause: retry policy is decided in several places, each re-running more than the failed step, with no shared budget or attempt identity.

### 4. Error classification split over types and call sites
`WebDavError` -> `SyncError` -> `RunError` -> `SyncFailureKey`, plus `UploadRefusal::from_status`, plus the connection test, plus MKCOL's own reading of statuses, plus `push_file`'s match. Each status had to be classified in up to four places (400, 404 and 409 each moved during review). Which error wins when two happen (pull vs push) was decided ad hoc. Root cause: no single table "status x verb x step -> outcome".

### 5. Tests that don't model the real thing
`FakeWebDav`/`StrictWebDav` didn't map statuses like `HttpWebDav` (405, 409, 404 -> NotFound), so mapping bugs passed; tests reused one `Sync` across what the app does as separate syncs; tests changed state before the check they meant to cover (account change inside the PUT instead of during the wait); source-text tests in the Android crate broke silently because the Android host suite wasn't rerun after a ui.rs edit; several tests passed at once because the behaviour already existed and needed mutation checks.

### 6. Process
Each fix was code no reviewer had seen, so each round reviewed the last round's patches and found their edge cases. Eleven rounds, 40+ fixes (A to AV), the code got longer every round (from -287 to -195 lines net).

## What the redesign must rule out by construction
- One owner per file's upload state, with "decide and record" in one transaction per file, never a whole-list blob rewritten from a stale copy; Retry, account switch, delete and the indicator go through that owner.
- A sync attempt (or generation) as a first-class value, so "the next sync" and "this attempt's retry" are distinguishable without clocks.
- One place that decides retries (what is retried, how often, which step), and retries re-run only the failed step, not the whole pass.
- One classification table from (verb, status or transport error, step) to an outcome (ok, exists, passing, lasting, fatal, local), used by the push, the status, the connection test and MKCOL.
- Test doubles that go through the same status mapping as `HttpWebDav` (a fake HTTP layer, not a fake `WebDav` trait), and one `Sync` per sync in tests as in the app.
