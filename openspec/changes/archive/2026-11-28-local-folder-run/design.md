# Design: the document id of a Local Folder file

## Schema
- `local_guided_files.doc_id TEXT`, nullable, added through `ADDED_COLUMNS` (`db/schema.rs`), as `star_key` was. No `SCHEMA_VERSION` bump: the last release opens and writes the database and ignores the column.
- Device-local like the whole table: no event, untouched by Wipe Local, never synced (another device has its own documents).
- Written by `apply_local_scan` on every walk (`doc_id = excluded.doc_id` in the upsert), so a file the provider gave a new id carries the new one. Linux walks give NULL.

## Wire (Kotlin to Rust, in memory)
- The `scan` event line becomes `rel_path\tsize\tmtime_secs\tdoc_id`. Rust parses it in `app::parse_local_scan`; a line without the fourth field is skipped (it can't come from this build, events don't outlive the process).
- `readLengths(context, tree, ids, docIds)` and the play call take the document id instead of the relative path.

## Missing
- Android: a row without `doc_id`, or a document whose own query gives no row or throws (gone, moved out of the tree, access revoked), is missing; Refresh on the message then says what is true ("Folder not reachable" for a lost folder). A query with no cursor at all is the provider failing: a failed open. Start reads the id from the row when it starts, never from the pick. The play posts `open_failed\tn\t2` (0 failed, 1 slow, 2 missing); a length read posts 0 (unreadable), as a failed read does today.
- Linux: a local pick whose `root/rel_path` doesn't exist is missing, checked before playbin starts.

## Unfinished refresh
- `sync_state` key `local_guided_refresh_open` (local, never synced): the folder whose refresh didn't end. Choosing a folder and starting a walk set it; a walk that reached the folder and left nothing to read, or the last wanted read, clears it (a failed clear only costs one quiet walk, so only the log hears of it). Absent (a database from the last release) counts as open. At start the apps walk once quietly when it names the chosen folder. No failure is stored: #536 stays out.

## Migration test
`a_database_from_the_last_release_gains_the_document_id`: a database built with the last release's `local_guided_files` (without the column) opens, gains `doc_id` NULL on its rows, keeps stars, plays and lengths.
