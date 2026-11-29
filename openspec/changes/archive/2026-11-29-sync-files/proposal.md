# sync-files

## Why
Audio files travel whole through memory: a 100 MB guided file needs about 100 MB of RAM on the phone, both ways (#259). The pull rules for bells and guided files are written twice, with two caps that can drift (#253). One file that fails to download stops the whole sync, so the device's new sessions never go up (#165). A file on the server over the cap is downloaded again on every sync and dropped without a word (#265); a local file that can't be read is skipped on every sync without a word (#543). Three copies of "write through a temporary file and rename" have drifted; the log trim loses its 0600 mode (#298, #87). P8 refactor package with batch W.

## What Changes
- Audio uploads stream from the file, downloads stream into a `.part` file; a size the server announces over the cap is refused before the body is read.
- One pull loop and one push loop for both kinds of audio file, one cap per kind (`MAX_CUSTOM_BELL_BYTES`, `MAX_CUSTOM_GUIDED_BYTES`), no second size check.
- A download that answers a server error counts against the file as on uploads (parked at once for a lasting refusal, else at a second failing sync, then listed); the other files download and the push runs. A lost connection or an outlasting rate limit ends the downloads, the push still runs. A refused login or a redirect still stop at once (Janek, after review round 1).
- A server file over the cap is parked at once and listed as "too large to download"; syncs don't request it until Sync Now on that list.
- A local audio file that exists but can't be opened is parked at once and listed as "can't be read on this device".
- The status heading for the list becomes "Some files weren't synced" (both apps).
- A bell sound or guided file whose id is over 128 bytes gets no audio file and is listed as unreadable, so its too-long file name no longer fails every sync; the item itself syncs as before.
- One `write_atomically(path, suffix, write)` in core for the sync download, the data export and the log trim; the trimmed log keeps 0600.
- Left out: the rest of #261 and #258/#254/#255 (sync-requests, the next package); #164 (needs a decision on version skew).

## Decisions
- A server file over the cap: listed with the other files, parked until Sync Now; heading "Some files weren't synced" (Janek, 2026-11-29).
- An unreadable local file: listed, parked at once until Sync Now (Janek, 2026-11-29).
- Download failures share the `upload_failures` table and its parking rules (new pseudo-statuses beside "too large to sync"); no schema change, the table is not in a release yet (my call).
- A server error on a download counts and parks as on uploads; a lost connection on a download still lets the push run (Janek, 2026-11-29, after review round 1).
- Id length cap 128 bytes, on the audio file only, not on the events (my call, from #165; after review round 4 an event-level cap kept being bypassed through the recompute).
- Rewinding the file between 429 retries; a rewind that fails ends that try as a network error (my call).

## Capabilities
### Modified Capabilities
- `sync`: audio file transfer, its failures and the status list.

## Impact
- Core: `sync/webdav.rs` (`get_to`, `put_file`, Content-Length check, body built per try), `sync/fake.rs`, `sync/orchestrator.rs` (one pull and one push loop, `put_atomic` with an upload closure), `sync/uploads.rs` (two new reasons), `sync/indicator.rs`, new `atomic_file.rs` or a fn in an existing module for `write_atomically`, `data_io.rs`, `diag.rs`.
- GTK: `window/imp.rs` (two lines, heading).
- Android: `ui.rs` (two lines), `ui/main.slint` (three `Tr` functions).
- Translations: "Some files weren't synced", "{name}: too large to download", "{name}: can't be read on this device"; both apps, nine languages each; the old heading goes.
- Data: none (two new status values in an unreleased local table; nothing on the wire).
- Android build environment: untouched (ureq streams from a `File` already; no new crate).
- Docs: ARCHITECTURE.md (sync section), REFACTORING.md (#253, #259, #298, #87, the `write_whole_file` bullet of #261; hardware checks), OPEN-ISSUES.md (#165, #265, #543 out).
