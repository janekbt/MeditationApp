# Sync errors, redesigned

## Why
Second try at the first P8 change; the first took eleven review rounds and still found important problems, because each rule lived in several places (`lessons.md`). The user-side problems are unchanged: a rate limit is only waited out on uploads, and on the rename after an upload it throws the upload away (#267); a brief network drop is tried again only on the phone; a full disk is reported as an unreadable server reply (#266); a 503 during server maintenance parks an audio file until Sync Now (#264); a Sync Now tapped during a sync can be undone by it (#544); the connection test maps errors its own way. REFACTORING #252, #256, #257, #260, #403; bugs #264, #266, #267, #544.

## What Changes
- Every request except a delete waits out a rate limit: Retry-After, else 1, 2, 4 ... 30 s, at most eight tries; a Retry-After over 30 s fails at once (#252, #267).
- A sync that can't reach the server is tried again after 5 and 10 s, in core, so Linux gets it too; Android's own loop goes (#403).
- Every status keeps its number; only creating a folder treats 405 and 409 as "already there", and folder paths end in a slash (#256).
- A local create-folder or write failure shows "A file couldn't be saved on this device" and still lets the push run (#257, #266).
- An audio upload is parked at once only for a lasting refusal (4xx other than 400, 404, 408, 409, 423, 429; and 507). Any other server error lets the other files go up, fails the sync with its status, and parks the file when it fails again in a later sync (#264).
- Each failed file has its own row; a Sync Now tapped during a sync is never undone by it (#544).
- Compaction first deletes the old batches an earlier compaction left behind, stops deleting at the first 429, and compacts again only when the batches it hasn't swallowed yet pass the threshold; so a rate limit on deletes no longer uploads the whole log on every sync, and one batch that can't be deleted doesn't stop compaction (Janek: fix it in this change).
- The connection test shows the same reasons as the sync status, and "Not a WebDAV folder" for a 404 (#260); Android parks its typed result (#403).
- Left out: an unreadable local audio file is skipped silently (#543, back on OPEN-ISSUES for sync-files, which rewrites that read for streaming). The rest of P8 comes in sync-files and sync-requests.

## Decisions
- Janek, 2026-11-28: start over with an architecture that rules the first try's error classes out (`lessons.md`); "go" on the summary.
- Janek: compaction under a lasting rate limit is fixed here, not listed ("fixen").
- Janek: a new table, one row per failed upload; the list the last release stored moves into it once, so parked files stay parked.
- Janek: "the second time" means a new sync start (a save, coming back to the app, Sync Now while none runs), never a retry or a follow-up pass inside the same sync, and no clock.
- Janek (first try, still valid): the reason text "A file couldn't be saved on this device"; a passing error lets the other files go up and fails the sync at the end ("Weiter, Fehler am Ende"); park at the second failure ("Beim 2. Mal parken"); after a pull error the push's own failure only goes to the log ("So lassen").
- Janek, after review round 1: Sync Now releases the parked files only while the status lists them; a red status keeps them parked ("Nur freigeben, was sichtbar ist").
- (my call, review round 1) A failed Sync Now release on Android shows "Save failed" as on Linux; "Push My Data" releases the parked files too; a file an older release uploaded loses its row when this release opens the database; a rate limit on compaction's leftovers ends the round.
- (my call) A network error or an exhausted rate limit on an audio upload stops the sync and never counts against the file.
- (my call) A row stays when its file is deleted: invisible in the status, it shows again with Undo; a new account clears all rows.
- (my call, pre-build questions) A file skipped because it already failed in this sync still fails the sync with its status; an upload's 404 counts as passing, a 401 or a redirect stops the sync and counts against no file; Android still updates the screens after each try, before a retry's wait.
- (my call) After a pull error the pull's reason wins also for a database error or an unreadable batch, where today the push's error wins (follows "So lassen").
- (my call) The connection test waits out a rate limit like every request; the Test button shows busy meanwhile.

## Capabilities
### Modified Capabilities
- `sync`: rate limits, network retries, failed uploads, folders, the local-file reason and the connection test.

## Impact
- Core: `sync/webdav.rs`, `sync/orchestrator.rs`, `sync/runner.rs`, `sync/uploads.rs` (new), `sync/settings.rs`, `sync/indicator.rs`, `sync/credentials.rs`, `sync/fake.rs`, `sync/mod.rs`, `db/schema.rs` and the open path; `sync/backoff.rs` deleted.
- GTK: `application.rs` (drain), `preferences.rs` (test toast), `window/imp.rs` (reason texts, Sync Now), `sync_runner.rs` (copied tests out).
- Android: `ui.rs` (drain without its retry loop, typed test result, reason text, Sync Now), `ui/main.slint` (one `Tr` function), `app.rs` tests.
- Translations: one new string in both apps, nine languages each.
- Data: new table `upload_failures` (additive) and a one-time move of the `refused_uploads` key into it; `sync_state` gains a sync counter. Tested against a database from 26.11.1. No wire-format change.
- Android build environment: untouched.
- Docs: ARCHITECTURE.md (the new table, retry layers, compaction order), REFACTORING.md (#252, #256, #257, #260, #403 out), OPEN-ISSUES.md (#264, #266, #267 out; #543 in).
