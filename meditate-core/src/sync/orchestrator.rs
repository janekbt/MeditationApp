//! Pull/push/sync orchestration on top of a `WebDav` transport. Speaks
//! to a personal Nextcloud (or to `FakeWebDav` in tests) and the local
//! `Database`'s event log; the cache is updated as a side effect of
//! `replay_events` calls.
//!
//! Wire layout: every push writes a single bulk file at
//! `<base>/events/<min_lamport:014>__<batch_uuid>.json` containing a
//! JSON array of `Event` objects (length 1+). The two-component
//! filename is unambiguous to parse: lamport is zero-padded digits,
//! batch_uuid is a v4 UUID. Pull lists the directory, dedups against
//! `known_remote_files` (so already-ingested batches aren't re-GET'd),
//! and replays the contents. Per-event dedup still happens via
//! `events.event_uuid UNIQUE` so a peer re-uploading our events is
//! a no-op locally.

use crate::db::{Database, DbError, Event, Known};
use super::uploads::{self, Skip};
use super::webdav::{WebDav, WebDavError};
use std::error::Error;
use std::fmt;

// The import caps, checked on pull too, so a file put on the server
// outside the app (over WebDAV) can't bypass them. Refused files are
// skipped on pull and not marked known, so they retry if replaced.
use crate::sound::MAX_CUSTOM_BELL_BYTES;

/// Per-GET in-memory cap for event-bundle pulls. A bundle is JSON
/// of `Vec<Event>`; a bulk batch (~2700 events) measured around
/// 1.4 MB. 64 MB is ~45× the largest realistic bundle, leaving
/// generous headroom for future event-payload growth without
/// letting a malicious server OOM the client.
const MAX_EVENT_BUNDLE_BYTES: u64 = 64 * 1024 * 1024;

/// Compact the remote events dir once it holds more than this many
/// batch files. Save-triggered sync mints roughly one batch per
/// session per device, so without compaction the dir grows without
/// bound; 50 keeps listings snappy while compacting rarely enough
/// (weeks apart for a daily two-device user) that the extra
/// consolidated upload is negligible.
const COMPACT_THRESHOLD: usize = 50;

/// `<base>/compacted.json` — the batch_uuids that compaction has
/// swallowed into a consolidated file and deleted from `events/`.
/// A peer whose `known_remote_files` all vanished consults this to
/// tell "a device compacted" apart from "the remote was wiped".
/// Lives OUTSIDE `events/` so batch listings stay clean. `BTreeSet`
/// so the serialised form is sorted and diffs deterministically.
#[derive(serde::Serialize, serde::Deserialize, Default)]
struct CompactionManifest {
    swallowed: std::collections::BTreeSet<String>,
}

use crate::sound::MAX_CUSTOM_GUIDED_BYTES;

#[derive(Debug)]
pub enum SyncError {
    WebDav(WebDavError),
    Db(DbError),
    /// A remote event file couldn't be parsed back into a `Vec<Event>`.
    /// String is the underlying serde_json error, plus the filename
    /// for diagnostics.
    InvalidEvent(String),
    /// A folder or file on this device couldn't be created or written
    /// (a full disk); the detail names it.
    LocalFile(String),
    /// The remote folder was previously populated by this device but
    /// is now empty of any file we recognise — likely wiped by the
    /// user (or on the server) since the last successful sync. The
    /// orchestrator stops before push so the shell can ask the user
    /// what to do (push local back up, wipe local to match, or cancel)
    /// rather than silently re-uploading everything.
    RemoteDataLost,
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::WebDav(e) => write!(f, "sync: webdav: {e}"),
            Self::Db(e) => write!(f, "sync: db: {e:?}"),
            Self::InvalidEvent(s) => write!(f, "sync: invalid event: {s}"),
            Self::LocalFile(s) => write!(f, "sync: local file: {s}"),
            Self::RemoteDataLost => write!(
                f, "sync: remote data lost — every batch this device \
                    previously synced is missing from the Nextcloud folder",
            ),
        }
    }
}

impl Error for SyncError {}

impl From<WebDavError> for SyncError {
    fn from(e: WebDavError) -> Self { Self::WebDav(e) }
}

impl From<DbError> for SyncError {
    fn from(e: DbError) -> Self { Self::Db(e) }
}

impl From<std::io::Error> for SyncError {
    fn from(e: std::io::Error) -> Self { Self::LocalFile(e.to_string()) }
}

pub type SyncResult<T> = Result<T, SyncError>;

#[derive(Debug, Default, Clone)]
pub struct PullStats {
    /// Number of NEW events fetched and applied this pull. Excludes
    /// remote files we already had locally.
    pub new_events: usize,
    /// Custom sound and guided audio files downloaded this pull.
    pub files_pulled: usize,
    /// The first audio download that failed without parking its file
    /// (a server error, a lost connection); the sync fails with it once
    /// this device's changes went up.
    pub failed_download: Option<WebDavError>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PushStats {
    /// Number of pending local events successfully PUT to remote.
    pub pushed: usize,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct SyncStats {
    pub pulled: usize,
    pub pushed: usize,
    /// Custom sound and guided audio files downloaded this sync.
    pub files_pulled: usize,
}

pub struct Sync<'a, W: WebDav> {
    db: &'a Database,
    webdav: &'a W,
    /// Path under the WebDAV root that holds this app's data, e.g.
    /// "Meditate". No leading or trailing slash — joined explicitly.
    base_path: String,
    /// Local filesystem dir holding custom-imported audio files, one
    /// per `bell_sounds` row whose `is_bundled` is false. The push
    /// side reads `<sounds_dir>/<uuid>.<ext>` to upload; the pull
    /// side writes downloaded bytes to the same path. Bundled
    /// sounds don't ride sync — they're baked into each device's
    /// binary via GResource.
    sounds_dir: std::path::PathBuf,
    /// Local filesystem dir holding imported guided-meditation OGG
    /// files, one per `guided_files` row. The push side reads
    /// `<guided_dir>/<uuid>.ogg` to upload; the pull side writes
    /// downloaded bytes to the same path. All guided files are
    /// custom (no bundled equivalent).
    guided_dir: std::path::PathBuf,
    /// What the last pass brought, kept when it fails later.
    refresh: std::cell::Cell<crate::db::Refresh>,
}

impl<'a, W: WebDav> Sync<'a, W> {
    pub fn new(
        db: &'a Database,
        webdav: &'a W,
        base_path: &str,
        sounds_dir: std::path::PathBuf,
        guided_dir: std::path::PathBuf,
    ) -> Self {
        Self {
            db,
            webdav,
            base_path: base_path.trim_matches('/').to_string(),
            sounds_dir,
            guided_dir,
            refresh: std::cell::Cell::default(),
        }
    }

    /// The screens the last `pull` (or `sync`) changed, also after it failed.
    pub fn refresh(&self) -> crate::db::Refresh {
        self.refresh.get()
    }

    fn mark(&self, changed: crate::db::Refresh) {
        self.refresh.set(self.refresh.get() | changed);
    }

    fn events_dir(&self) -> String {
        format!("{}/events", self.base_path)
    }

    fn manifest_path(&self) -> String {
        format!("{}/compacted.json", self.base_path)
    }

    /// Build the path for a bulk file. `min_lamport` is the smallest
    /// lamport_ts among the events bundled inside; sorting filenames
    /// alphabetically thus orders them roughly chronologically — useful
    /// when a human browses the remote dir.
    fn batch_path(&self, min_lamport: i64, batch_uuid: &str) -> String {
        format!(
            "{}/{:014}__{}.json",
            self.events_dir(),
            min_lamport,
            batch_uuid,
        )
    }

    /// Pull peer event batches from the remote and apply them locally.
    ///
    /// **What it mutates.** Local `events` table (new rows for any
    /// `event_uuid` we didn't already have), the `known_remote_files`
    /// table (records every parseable batch filename seen on the
    /// remote, regardless of whether it carried new events), and the
    /// cache tables via `apply_event` dispatch on each newly-ingested
    /// event. Settings columns `nextcloud_last_sync_unix_ts` and
    /// `nextcloud_last_sync_error` are NOT touched here — the runner
    /// in `sync_runner.rs` writes those after the whole push/pull
    /// pair completes.
    ///
    /// **Errors.**
    /// - `WebDavError::*` — transport failures (`Network`,
    ///   `Unauthorized`, `RateLimited`, ...). Recoverable: a later
    ///   pull retries. An audio download that fails without parking
    ///   its file is not an error here: it is in
    ///   `PullStats::failed_download`, for `sync_with_progress`.
    /// - `SyncError::RemoteDataLost` — we've previously synced
    ///   (known_remote_files non-empty) but the current listing
    ///   contains zero of those batch_uuids, meaning the user / a
    ///   sync conflict / a manual delete wiped the remote dir. Fires
    ///   BEFORE any local writes so the shell can prompt for recovery
    ///   (`recovery_dialog.rs`) without partial state.
    /// - `SyncError::InvalidEvent` — a remote batch JSON failed to
    ///   parse OR an `event.target_id` failed validation
    ///   (`target_id_is_well_formed_for`). Skipped events are
    ///   recorded but not dispatched.
    ///
    /// **Idempotency.** Re-running `pull` against the same remote
    /// state is a no-op past the listing — `known_remote_files` +
    /// `known_event_uuids` short-circuit each filename and each
    /// event_uuid.
    pub fn pull(&self) -> SyncResult<PullStats> {
        self.refresh.set(crate::db::Refresh::NONE);
        // Per the plan: pull is non-destructive — only adds events.
        // First sync against an empty remote dir is just an empty list.
        let events_dir = self.events_dir();
        let listing: Vec<String> = match self.webdav.list_collection(&events_dir) {
            Ok(names) => names,
            // Treat NotFound as an empty listing so the same code path
            // handles "first sync against an empty Nextcloud" and
            // "remote dir was deleted since last sync". The remote-
            // data-lost check below distinguishes the two via
            // known_remote_files: a non-empty known set is the
            // signal that we've previously synced.
            Err(WebDavError::NotFound) => Vec::new(),
            Err(e) => return Err(e.into()),
        };

        let known_files = self.db.known_remote(Known::Files)?;

        // Remote-data-lost fail-safe. Trigger when this device has
        // previously synced (known set non-empty) but the current
        // listing contains zero of those batch_uuids. Bail BEFORE any
        // local writes so the shell can surface a dialog without us
        // having modified state.
        if !known_files.is_empty() {
            let listing_uuids: std::collections::HashSet<String> = listing
                .iter()
                .filter_map(|n| parse_batch_uuid_from_filename(n))
                .collect();
            let any_match = known_files.iter()
                .any(|uuid| listing_uuids.contains(uuid));
            if !any_match {
                // Every batch we know is gone. Two explanations:
                // a peer compacted them into a consolidated file, or
                // the remote really was wiped. The compaction
                // manifest disambiguates — but only when the listing
                // still holds at least one parseable batch. An empty
                // listing means even the consolidated file is gone,
                // and a surviving manifest must NOT paper over that.
                let compacted = !listing_uuids.is_empty()
                    && self.manifest_vouches_for_any(&known_files)?;
                if !compacted {
                    return Err(SyncError::RemoteDataLost);
                }
                crate::diag::log(
                    "sync.pull",
                    "known batches compacted away per manifest; \
                     continuing",
                );
            }
        }

        let known_events = self.db.known_event_uuids()?;
        let mut new_events: Vec<Event> = Vec::new();
        let mut newly_ingested_files: Vec<String> = Vec::new();
        for name in &listing {
            // Unrecognised filename: skip so a stray file in the dir
            // doesn't block sync; the diag line below names it.
            let Some(batch_uuid) = parse_batch_uuid_from_filename(name) else { continue };
            if known_files.contains(&batch_uuid) { continue; }
            let path = format!("{events_dir}/{name}");
            let body = match self.webdav.get(&path, MAX_EVENT_BUNDLE_BYTES) {
                Ok(body) => body,
                // A peer compacted it since the listing: its events are
                // in the consolidated batch, which a later pull finds.
                Err(WebDavError::NotFound) => continue,
                Err(e) => return Err(e.into()),
            };
            let events: Vec<Event> = serde_json::from_slice(&body)
                .map_err(|e| SyncError::InvalidEvent(format!("{name}: {e}")))?;
            for event in events {
                if !known_events.contains(&event.event_uuid) {
                    new_events.push(event);
                }
            }
            newly_ingested_files.push(batch_uuid);
        }
        let skipped_unparseable = unreadable_names_to_report(&listing);
        if !skipped_unparseable.is_empty() {
            crate::diag::log(
                "sync.pull",
                &format!(
                    "skipped_unparseable={} names={}",
                    skipped_unparseable.len(),
                    skipped_unparseable.join(","),
                ),
            );
        }

        let count = new_events.len();
        if !new_events.is_empty() {
            self.mark(self.db.replay_events(&new_events)?);
            self.remove_files_of_pulled_deletes(&new_events)?;
        }
        // Record ingested batch_uuids only AFTER a successful replay,
        // so a partial replay doesn't leave us thinking we're done with
        // a file we didn't fully process.
        for batch_uuid in newly_ingested_files {
            self.db.record_known_remote(Known::Files, &batch_uuid)?;
        }

        // After event replay, fetch any custom audio binaries
        // referenced by newly-known rows: bell-sound bytes + guided-
        // meditation OGGs ride their own per-uuid transports gated
        // by separate known_remote_* dedup trackers.
        let (files_pulled, failed_download) = self.pull_files()?;

        if count > 0 || files_pulled > 0 {
            crate::diag::log("sync.pull", &format!("ok events={count} files={files_pulled}"));
        }
        Ok(PullStats { new_events: count, files_pulled, failed_download })
    }

    /// Push the local pending event log to the remote as a single
    /// bulk JSON file, then upload any custom bell-sound audio
    /// referenced by those events.
    ///
    /// **What it mutates.** The remote: creates the events directory
    /// if needed (idempotent: `ensure_dir`), PUTs one `<batch_uuid>.json` containing every
    /// pending event, then PUTs each custom sound file. The local DB:
    /// flips `events.synced` to 1 for every event in the batch via
    /// `mark_events_synced` after the PUT returns successfully (NOT
    /// before — a network failure leaves the events pending so the
    /// next push retries them).
    ///
    /// **Errors.**
    /// - `WebDavError::*` — transport failures; a 429 was already
    ///   waited out in `HttpWebDav::send`. Also, after the other files
    ///   went up, the server status of an audio file that failed but
    ///   isn't parked (`uploads`).
    ///
    /// **Idempotency.** Re-running `push` after the bulk PUT
    /// succeeded but the local `mark_events_synced` write failed
    /// would re-upload the same batch under a fresh `batch_uuid`
    /// — wastes remote bytes but doesn't lose events; the peer's
    /// `known_event_uuids` dedup catches it.
    pub fn push(&self) -> SyncResult<PushStats> {
        // Default: no progress reporting. Most callers (tests, the
        // happy path) don't need it. Long-running pushes (batch
        // import) wire `push_with_progress` so the diagnostics log
        // gets a completion event with timing.
        self.push_with_progress(|_, _| {})
    }

    /// Same as `push`, but invokes `progress(pushed, total)` after the
    /// (single) bulk PUT completes. The bulk-file design means there's
    /// just one progress notification per push, fired on success.
    pub fn push_with_progress<F>(&self, mut progress: F) -> SyncResult<PushStats>
    where F: FnMut(usize, usize),
    {
        // Always ensure the collection exists, even when there are
        // zero pending events. Two reasons:
        // - First-sync UX: after the user saves credentials and the
        //   trigger fires, the Meditate folder appears on Nextcloud
        //   even before any sessions have been authored. That's
        //   meaningful confirmation that URL+credentials work.
        // - Recovery: if a peer wiped the folder (or it never
        //   existed), repopulation works on next sync without
        //   requiring a fresh local mutation to wake the MKCOL path.
        self.ensure_dir(&self.base_path)?;
        self.ensure_dir(&self.events_dir())?;

        let pending = self.db.pending_events()?;
        if pending.is_empty() {
            // No events, but custom audio binaries may still need to
            // ride up — try the file pushes and return zero events.
            let files = self.push_files()?;
            if files > 0 {
                crate::diag::log("sync.push", &format!("ok events=0 files={files}"));
            }
            return Ok(PushStats::default());
        }

        // Bundle every pending event into a single Vec<Event>. Mint a
        // fresh batch_uuid for the file's filename. The min lamport
        // becomes the filename prefix so a directory listing browsed
        // by hand sorts chronologically.
        let event_ids: Vec<i64> = pending.iter().map(|(id, _)| *id).collect();
        let events: Vec<Event> = pending.into_iter().map(|(_, e)| e).collect();
        let min_lamport = events.iter().map(|e| e.lamport_ts).min().unwrap_or(0);
        let batch_uuid = uuid::Uuid::new_v4().to_string();
        let path = self.batch_path(min_lamport, &batch_uuid);
        let body = serde_json::to_vec(&events)
            .map_err(|e| SyncError::InvalidEvent(
                format!("can't serialise batch with {} events: {e}", events.len())))?;

        // Single atomic PUT covers the whole batch (uploads to .tmp,
        // MOVEs to canonical name only after the body bytes land). A
        // TCP RST mid-body therefore can't leave a half-written
        // batch file that the next pull would treat as a complete-
        // but-corrupt JSON.
        put_atomic(self.webdav, &path, |tmp| self.webdav.put(tmp, &body))?;

        // Atomically: mark every event in the batch synced, AND
        // record the batch_uuid as known so a future pull doesn't
        // re-GET our own upload. Done via batch + record helpers
        // (each is its own transaction; under WAL+NORMAL these are
        // cheap, and grouping them in one outer transaction would
        // require new plumbing).
        self.db.mark_events_synced(&event_ids)?;
        self.db.record_known_remote(Known::Files, &batch_uuid)?;

        let pushed = events.len();
        progress(pushed, pushed);

        // Custom audio binaries ride up alongside the events batch;
        // each upload is recorded in its known_remote_* table at once.
        let files = self.push_files()?;
        crate::diag::log("sync.push", &format!("ok events={pushed} files={files}"));
        Ok(PushStats { pushed })
    }

    /// Pull-then-push, in that order. Per the plan: pull is non-
    /// destructive (only adds events), and push only happens after a
    /// successful pull. The "I've seen everything you have, here's
    /// mine" semantics: every device strictly converges over enough
    /// rounds, regardless of timing.
    pub fn sync(&self) -> SyncResult<SyncStats> {
        self.sync_with_progress(|_, _| {})
    }

    /// Same as `sync`, but the push phase forwards completion progress
    /// via the callback. Pull doesn't report — its time is dominated
    /// by the single PROPFIND.
    pub fn sync_with_progress<F>(&self, progress: F) -> SyncResult<SyncStats>
    where F: FnMut(usize, usize),
    {
        let pull_stats = match self.pull() {
            Ok(stats) => stats,
            // A batch this build can't apply (a newer peer's value, a
            // local write error) must not keep our own sessions from
            // uploading. Events are append-only, so pushing is safe.
            // The pull's reason wins: it is the one to fix first.
            Err(e @ (SyncError::Db(_) | SyncError::InvalidEvent(_) | SyncError::LocalFile(_))) => {
                if let Err(push) = self.push_with_progress(progress) {
                    crate::diag::log("sync.push", &format!("failed after a failed pull: {push}"));
                }
                return Err(e);
            }
            Err(e) => return Err(e),
        };
        let push = self.push_with_progress(progress);
        // Housekeeping, never fatal: a failed compaction just leaves
        // extra batch files for the next sync to retry, while failing
        // the whole sync here would mislabel a successful pull+push
        // as broken in the UI. It runs after a failed audio upload
        // too (the events went up), not when the network is gone.
        if !matches!(push, Err(SyncError::WebDav(WebDavError::Network(_)))) {
            if let Err(e) = self.maybe_compact_events() {
                crate::diag::log("sync.compact", &format!("skipped: {e}"));
            }
        }
        // A failed push wins: it keeps this device's changes off the server.
        if let (Err(_), Some(failed)) = (&push, &pull_stats.failed_download) {
            crate::diag::log("sync.pull", &format!("a download failed too: {failed}"));
        }
        let push_stats = push?;
        if let Some(failed) = pull_stats.failed_download {
            return Err(failed.into());
        }
        Ok(SyncStats {
            pulled: pull_stats.new_events,
            pushed: push_stats.pushed,
            files_pulled: pull_stats.files_pulled,
        })
    }

    /// If the remote events dir has grown past `COMPACT_THRESHOLD`
    /// batch files, replace them all with ONE consolidated batch
    /// holding this device's full event log. Called after a
    /// successful pull+push. Only batches this device pulled or pushed
    /// are swallowed: a peer batch uploaded after our pull is not in
    /// the local log, so it stays until a later round has pulled it.
    /// Ordering is crash-safe: upload the consolidated batch,
    /// merge the swallowed uuids into `<base>/compacted.json`, and
    /// only then delete the old batches (tolerating individual delete
    /// failures — leftovers dedupe by event_uuid on pull and get
    /// retried next round). Returns the number of batches deleted.
    fn maybe_compact_events(&self) -> SyncResult<usize> {
        let events_dir = self.events_dir();
        let listing = match self.webdav.list_collection(&events_dir) {
            Ok(names) => names,
            Err(WebDavError::NotFound) => return Ok(0),
            Err(e) => return Err(e.into()),
        };
        let known = self.db.known_remote(Known::Files)?;
        let batches: Vec<(String, String)> = listing
            .iter()
            .filter_map(|n| {
                parse_batch_uuid_from_filename(n).map(|u| (n.clone(), u))
            })
            .filter(|(_, u)| known.contains(u))
            .collect();
        if batches.len() <= COMPACT_THRESHOLD {
            return Ok(0);
        }
        // Read before uploading anything: a corrupt manifest aborts
        // the round, since overwriting it would forget earlier
        // compactions and give lagging peers a false "data lost".
        let manifest_path = self.manifest_path();
        let mut manifest = match self
            .webdav
            .get(&manifest_path, MAX_EVENT_BUNDLE_BYTES)
        {
            Ok(bytes) => serde_json::from_slice::<CompactionManifest>(
                &bytes,
            )
            .map_err(|e| {
                SyncError::InvalidEvent(format!(
                    "corrupt compaction manifest: {e}"
                ))
            })?,
            Err(WebDavError::NotFound) => CompactionManifest::default(),
            Err(e) => return Err(e.into()),
        };
        // An earlier compaction's leftovers go first and don't count:
        // compacting over them again would upload the whole log on
        // every sync while the server refuses the deletes.
        let (leftovers, batches): (Vec<_>, Vec<_>) =
            batches.into_iter().partition(|(_, u)| manifest.swallowed.contains(u));
        let (deleted, rate_limited) = self.delete_batches(&leftovers);
        if deleted > 0 {
            crate::diag::log("sync.compact", &format!("deleted {deleted} of {} leftovers", leftovers.len()));
        }
        if rate_limited || batches.len() <= COMPACT_THRESHOLD {
            return Ok(deleted);
        }

        let events = self.db.all_events()?;
        if events.is_empty() {
            return Ok(deleted);
        }
        let min_lamport =
            events.iter().map(|e| e.lamport_ts).min().unwrap_or(0);
        let batch_uuid = uuid::Uuid::new_v4().to_string();
        let body = serde_json::to_vec(&events).map_err(|e| {
            SyncError::InvalidEvent(format!(
                "can't serialise consolidated batch with {} events: {e}",
                events.len(),
            ))
        })?;
        put_atomic(self.webdav, &self.batch_path(min_lamport, &batch_uuid), |tmp| self.webdav.put(tmp, &body))?;
        // Known immediately, so our own next pull neither re-GETs the
        // consolidated file nor trips the zero-match fail-safe.
        self.db.record_known_remote(Known::Files, &batch_uuid)?;

        // Merge (not overwrite) the swallowed uuids into the manifest
        // BEFORE any delete: a peer must never observe "batches gone,
        // manifest silent". Read-modify-write union keeps uuids from
        // earlier compactions (possibly by other devices) intact.
        for (_, uuid) in &batches {
            manifest.swallowed.insert(uuid.clone());
        }
        let manifest_body =
            serde_json::to_vec(&manifest).map_err(|e| {
                SyncError::InvalidEvent(format!(
                    "can't serialise compaction manifest: {e}"
                ))
            })?;
        put_atomic(self.webdav, &manifest_path, |tmp| self.webdav.put(tmp, &manifest_body))?;

        let merged = self.delete_batches(&batches).0;
        crate::diag::log(
            "sync.compact",
            &format!(
                "ok merged {} batches into 1 file ({} events), \
                 {merged} deleted",
                batches.len(),
                events.len(),
            ),
        );
        Ok(deleted + merged)
    }

    /// Delete swallowed batch files, tolerating single failures (a
    /// leftover dedupes by event uuid on pull and goes next round) and
    /// stopping at the first rate limit: the rest waits for the next
    /// sync. The count deleted, and whether a rate limit stopped it.
    fn delete_batches(&self, batches: &[(String, String)]) -> (usize, bool) {
        let events_dir = self.events_dir();
        let mut deleted = 0;
        for (name, _) in batches {
            match self.webdav.delete(&format!("{events_dir}/{name}")) {
                Ok(()) => deleted += 1,
                Err(e) => {
                    crate::diag::log("sync.compact", &format!("delete {name} failed (retried next round): {e}"));
                    if matches!(e, WebDavError::RateLimited { .. }) {
                        return (deleted, true);
                    }
                }
            }
        }
        (deleted, false)
    }

    /// Does the remote compaction manifest claim at least one of the
    /// batch_uuids this device knows? A missing or corrupt manifest
    /// answers `false`, so the caller falls back to `RemoteDataLost`.
    /// Any other read error is a plain sync error: a network blip must
    /// not raise the dialog whose Wipe Local deletes local data.
    fn manifest_vouches_for_any(
        &self,
        known_files: &std::collections::HashSet<String>,
    ) -> SyncResult<bool> {
        let bytes = match self
            .webdav
            .get(&self.manifest_path(), MAX_EVENT_BUNDLE_BYTES)
        {
            Ok(b) => b,
            Err(WebDavError::NotFound) => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        Ok(serde_json::from_slice::<CompactionManifest>(&bytes)
            .is_ok_and(|m| m.swallowed.iter().any(|u| known_files.contains(u))))
    }

    /// Create a folder unless it exists.
    fn ensure_dir(&self, path: &str) -> SyncResult<()> {
        match self.webdav.mkcol(path) {
            Err(e) if !e.folder_exists() => Err(e.into()),
            _ => Ok(()),
        }
    }

    /// Every custom audio file of a row here: bundled sounds live in
    /// each device's binary, guided files are all custom. A row whose
    /// id can't be a file name has none and is listed as unreadable.
    fn audio_files(&self, sync_no: i64) -> SyncResult<Vec<AudioFile>> {
        let sounds = self.db.list_bell_sounds()?.into_iter().filter(|b| !b.is_bundled).map(|b| {
            let (uuid, ext) = (b.uuid.as_str(), b.extension());
            AudioFile {
                known: Known::Sounds,
                cap: MAX_CUSTOM_BELL_BYTES,
                refresh: crate::db::Refresh::SETUP,
                local: crate::audio_files::custom_sound_path(&self.sounds_dir, uuid, ext),
                remote: format!("{}/sounds/{uuid}.{ext}", self.base_path),
                uuid: uuid.to_string(),
            }
        });
        let guided = crate::db::list_guided_files_from_db(self.db)?.into_iter().map(|f| {
            let uuid = f.uuid.as_str();
            AudioFile {
                known: Known::GuidedFiles,
                cap: MAX_CUSTOM_GUIDED_BYTES,
                refresh: crate::db::Refresh::GUIDED_FILE,
                local: crate::audio_files::guided_file_path(&self.guided_dir, uuid),
                remote: format!("{}/guided/{uuid}.ogg", self.base_path),
                uuid: uuid.to_string(),
            }
        });
        let mut files = Vec::new();
        for file in sounds.chain(guided) {
            // `<id>.<ext>.part` must fit every file system (app ids are
            // UUIDs): a hand-made peer's longer id is listed instead.
            if file.uuid.len() <= 128 {
                files.push(file);
            } else if uploads::skip(self.db, &file.uuid, sync_no)?.is_none() {
                uploads::fail(self.db, &file.uuid, uploads::UNREADABLE, sync_no)?;
            }
        }
        Ok(files)
    }

    /// A delete pulled from a peer takes this device's copy of the
    /// audio too, once the row is really gone (a newer insert can win).
    /// Only pulled events: a local guided delete keeps its file for Undo.
    fn remove_files_of_pulled_deletes(&self, events: &[Event]) -> SyncResult<()> {
        for e in events {
            // The replay skipped these; a `../` target must not become a path.
            if !crate::db::target_id_is_well_formed_for(&e.kind, &e.target_id) {
                continue;
            }
            match e.kind.as_str() {
                "bell_sound_delete"
                    if !self.db.list_bell_sounds()?.iter().any(|b| b.uuid.as_str() == e.target_id) =>
                {
                    crate::audio_files::remove_sound_files(&self.sounds_dir, &e.target_id);
                }
                "guided_file_delete"
                    if crate::db::find_guided_file_by_uuid_from_db(self.db, &e.target_id)?.is_none() =>
                {
                    let _ = std::fs::remove_file(crate::audio_files::guided_file_path(&self.guided_dir, &e.target_id));
                }
                _ => {}
            }
        }
        Ok(())
    }

    /// Download every audio file whose row is here but whose file
    /// isn't. Not filtered by the known set: a file deleted locally
    /// comes back when a peer restores its row. Returns the count and
    /// the status of the first download the server refused: the other
    /// files still come down, and the push still runs.
    fn pull_files(&self) -> SyncResult<(usize, Option<WebDavError>)> {
        let sync_no = uploads::current_sync(self.db)?;
        let (mut pulled, mut failed) = (0, None);
        for file in self.audio_files(sync_no)? {
            // Already here: not marked known, only a confirmed PUT says
            // the server has it (else push would skip its own upload).
            if file.local.exists() {
                continue;
            }
            let fetched = match uploads::skip(self.db, &file.uuid, sync_no)? {
                Some(Skip::Parked) => continue,
                // Failed earlier in this sync: the same outcome, no request.
                // A 404 is asked again, it may have arrived since.
                Some(Skip::FailedThisSync(status)) if status != 404 => Err(uploads::error(status)),
                _ => {
                    // A folder that can't be made fails every file alike: not counted.
                    if let Some(dir) = file.local.parent() {
                        std::fs::create_dir_all(dir).map_err(|e| SyncError::LocalFile(format!("can't create {dir:?}: {e}")))?;
                    }
                    self.fetch(&file)
                }
            };
            // Counting again in the same sync changes nothing (`uploads::fail`).
            match fetched {
                Ok(()) => {
                    self.mark(file.refresh);
                    uploads::succeeded(self.db, file.known, &file.uuid)?;
                    pulled += 1;
                }
                // Quiet at first: the peer's event may have come before its
                // file. A second sync without it parks and lists it.
                Err(SyncError::WebDav(WebDavError::NotFound)) => {
                    uploads::fail(self.db, &file.uuid, 404, sync_no)?;
                }
                Err(SyncError::WebDav(WebDavError::ResponseTooLarge { .. })) => {
                    crate::diag::log("sync.pull.too_large", &format!("uuid={}", file.uuid));
                    uploads::fail(self.db, &file.uuid, uploads::TOO_LARGE_TO_DOWNLOAD, sync_no)?;
                }
                // Counted against the file as on uploads.
                Err(SyncError::WebDav(e @ WebDavError::Server { status, .. })) => {
                    crate::diag::log("sync.pull.refused", &format!("uuid={} status={status}", file.uuid));
                    if !uploads::fail(self.db, &file.uuid, status, sync_no)? {
                        failed.get_or_insert(e);
                    }
                }
                // The rest would fail too; the push may still get through.
                // It wins over a server error: the runner retries it soon.
                Err(SyncError::WebDav(e @ (WebDavError::Network(_) | WebDavError::RateLimited { .. }))) => {
                    failed = Some(e);
                    break;
                }
                // A full disk: named at once (the push still runs); at the
                // second sync it is parked, and smaller files may still fit.
                Err(e @ SyncError::LocalFile(_)) => {
                    if !uploads::fail(self.db, &file.uuid, uploads::NOT_SAVED, sync_no)? {
                        return Err(e);
                    }
                }
                Err(e) => return Err(e),
            }
        }
        Ok((pulled, failed))
    }

    /// Stream one file into `<local>.part`, renamed once whole: a full
    /// disk, a kill or a cut-off body leave at most the `.part`, never
    /// a short file the next push would upload over the server's copy.
    fn fetch(&self, file: &AudioFile) -> SyncResult<()> {
        // The outer error is the server's, the inner one this device's.
        let saved = crate::data_io::write_atomically(&file.local, ".part", |part| Ok(self.webdav.get_to(&file.remote, file.cap, part)??));
        saved.map_err(|e| match e {
            SyncError::LocalFile(e) => SyncError::LocalFile(format!("can't write {:?}: {e}", file.local)),
            e => e,
        })
    }

    /// Push the audio files the server doesn't have yet. A server error
    /// that doesn't park the file lets the others go up and fails the
    /// push at the end with it; any other error stops the push at once.
    /// Each upload is recorded at once, so an interrupted push resumes.
    fn push_files(&self) -> SyncResult<usize> {
        let sync_no = uploads::current_sync(self.db)?;
        // Uuids are unique across both kinds.
        let mut known = self.db.known_remote(Known::Sounds)?;
        known.extend(self.db.known_remote(Known::GuidedFiles)?);
        let (mut pushed, mut failed, mut made) = (0, None, None);
        // A file not here yet came by sync; the puller fetches it (a failed
        // download's row is the pull's to report).
        for file in self.audio_files(sync_no)?.iter().filter(|f| !known.contains(&f.uuid) && f.local.exists()) {
            // Each folder before its first file: sounds go up before the guided folder is made.
            if made != Some(file.known) {
                self.ensure_dir(file.remote.rsplit_once('/').map_or("", |(dir, _)| dir))?;
                made = Some(file.known);
            }
            pushed += usize::from(self.push_file(file, sync_no, &mut failed)?);
        }
        failed.map_or(Ok(pushed), Err)
    }

    /// Upload one audio file of this device unless `uploads` skips it or
    /// it is too big. True when it went up.
    fn push_file(&self, file: &AudioFile, sync_no: i64, failed: &mut Option<SyncError>) -> SyncResult<bool> {
        let uuid = file.uuid.as_str();
        match uploads::skip(self.db, uuid, sync_no)? {
            Some(Skip::Parked) => return Ok(false),
            Some(Skip::FailedThisSync(status)) => {
                failed.get_or_insert(uploads::error(status));
                return Ok(false);
            }
            None => {}
        }
        let (len, local) = match std::fs::File::open(&file.local).and_then(|f| Ok((f.metadata()?.len(), f))) {
            Ok(opened) => opened,
            Err(e) => {
                crate::diag::log("sync.push.unreadable", &format!("uuid={uuid} {e}"));
                uploads::fail(self.db, uuid, uploads::UNREADABLE, sync_no)?;
                return Ok(false);
            }
        };
        // Same caps as the pull side, which lists bigger files.
        if len > file.cap {
            uploads::fail(self.db, uuid, uploads::TOO_LARGE_TO_SYNC, sync_no)?;
            return Ok(false);
        }
        // Atomic upload: PUT to .tmp + MOVE, so a half-uploaded audio
        // file can't show up at the canonical name and crash pull-side
        // gstreamer decoders.
        let refused = match put_atomic(self.webdav, &file.remote, |tmp| self.webdav.put_file(tmp, &local)) {
            Ok(()) => {
                uploads::succeeded(self.db, file.known, uuid)?;
                return Ok(true);
            }
            // The server's answer counts against the file; a lost
            // connection, a rate limit, a refused login or a redirect
            // stop the sync.
            Err(e @ (WebDavError::Server { .. } | WebDavError::NotFound)) => e,
            Err(e) => return Err(e.into()),
        };
        let status = refused.status().expect("an answer has a status");
        // The page itself is already in the log (`sync.http`).
        crate::diag::log("sync.push.refused", &format!("uuid={uuid} status={status}"));
        if !uploads::fail(self.db, uuid, status, sync_no)? {
            failed.get_or_insert(refused.into());
        }
        Ok(false)
    }
}

/// One custom audio file of a row: where it lives here and on the server.
struct AudioFile {
    known: Known,
    /// The size sync carries for this kind.
    cap: u64,
    /// What a download of it changes on screen.
    refresh: crate::db::Refresh,
    uuid: String,
    local: std::path::PathBuf,
    remote: String,
}

/// An upload goes to `<name>.tmp` first and is renamed when complete.
const UPLOAD_SUFFIX: &str = ".tmp";

/// PUT-then-MOVE pattern: upload to `{path}.tmp` first, MOVE to the
/// canonical `path` only on PUT success. A TCP RST mid-body leaves
/// at most a partial `.tmp` file behind, never a half-written file at
/// the canonical name — so pull-side `serde_json::from_slice` and
/// audio decoders never see a corrupt payload masquerading as a
/// complete one. Best-effort cleanup of the stale `.tmp` on MOVE
/// failure; on PUT failure the partial `.tmp` is left in place for
/// the next push to overwrite.
fn put_atomic<W: WebDav>(
    webdav: &W,
    path: &str,
    upload: impl FnOnce(&str) -> Result<(), WebDavError>,
) -> Result<(), WebDavError> {
    let tmp_path = format!("{path}{UPLOAD_SUFFIX}");
    if let Err(e) = upload(&tmp_path) {
        // It may have landed even so (a timeout after the last byte),
        // and the next push picks a new name: don't leave it behind.
        let _ = webdav.delete(&tmp_path);
        return Err(e);
    }
    match webdav.move_to(&tmp_path, path) {
        Ok(()) => Ok(()),
        Err(e) => {
            crate::diag::log(
                "sync.atomic_put",
                &format!(
                    "MOVE failed after PUT ({tmp_path} → {path}): {e}"
                ),
            );
            let _ = webdav.delete(&tmp_path);
            Err(e)
        }
    }
}

/// The listed names a pull can't read and should report. A `.tmp` is
/// an upload some device never finished renaming (see
/// `put_atomic`); it is harmless and would be
/// reported on every pull.
fn unreadable_names_to_report(listing: &[String]) -> Vec<&str> {
    listing.iter().map(String::as_str)
        .filter(|n| parse_batch_uuid_from_filename(n).is_none() && !n.ends_with(UPLOAD_SUFFIX))
        .collect()
}

/// Extract the batch_uuid portion of a remote filename. Returns `None`
/// for files that don't match the expected
/// `<min_lamport:014>__<batch_uuid>.json` shape — strays / future
/// formats / `snapshot.json` / etc are skipped on pull.
fn parse_batch_uuid_from_filename(name: &str) -> Option<String> {
    let stem = name.strip_suffix(".json")?;
    let parts: Vec<&str> = stem.split("__").collect();
    if parts.len() != 2 { return None; }
    Some(parts[1].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{BellSoundCategory, Refresh, Session, SessionMode};
    use crate::sync::fake::{FakeWebDav, Scripted, BELL, GUIDE};
    use crate::sync::webdav::WebDavResult;
    use crate::test_macros::assert_matches;

    /// Convenience: build a fresh DB + fake remote pair, returning
    /// both. Each test sets up its own state.
    fn setup() -> (Database, FakeWebDav) {
        (Database::open_in_memory().unwrap(), FakeWebDav::new())
    }

    #[test]
    fn a_leftover_upload_is_not_reported_as_unreadable() {
        let listing: Vec<String> = [
            "00000000000001__aaaa.json",
            "notes.txt",
            "00000000021265__7b91feb1.json.tmp",
        ].map(String::from).into();
        assert_eq!(unreadable_names_to_report(&listing), vec!["notes.txt"]);
    }

    fn insert_session(db: &Database, start_iso: &str, secs: u32) -> i64 {
        db.insert_session(&Session {
            start_iso: start_iso.into(),
            duration_secs: secs,
            label_id: None,
            notes: None,
            mode: SessionMode::Timer,
            uuid: crate::db::SessionUuid::new(""),
            guided_file_uuid: None,
            guided_file_name: None,
        }).unwrap()
    }

    // ── Filename parser ──────────────────────────────────────────────────

    #[test]
    fn parse_batch_uuid_handles_canonical_name() {
        // The canonical filename is two zero-padded numbers / uuid:
        // <14-digit lamport>__<batch_uuid>.json.
        let name = "00000000000005__abcdef-1234.json";
        assert_eq!(parse_batch_uuid_from_filename(name),
            Some("abcdef-1234".to_string()));
    }

    #[test]
    fn parse_batch_uuid_rejects_non_json() {
        // No .json suffix → not our file. Defensive against, e.g., a
        // user dropping a README into the events dir.
        assert_eq!(parse_batch_uuid_from_filename("snapshot"), None);
    }

    #[test]
    fn parse_batch_uuid_rejects_wrong_field_count() {
        // 1 part, 3 parts: neither matches the 2-part contract.
        assert_eq!(parse_batch_uuid_from_filename("snapshot.json"), None);
        assert_eq!(parse_batch_uuid_from_filename("a__b__c.json"), None);
    }

    #[test]
    fn parse_batch_uuid_handles_real_uuid_shape() {
        // UUIDs contain single dashes; the parser must NOT confuse
        // them with the field separator (which is __).
        let name = "00000000000005__\
            11111111-1111-4111-8111-111111111111.json";
        assert_eq!(
            parse_batch_uuid_from_filename(name),
            Some("11111111-1111-4111-8111-111111111111".to_string()),
        );
    }

    // ── Sync::push — bulk format ─────────────────────────────────────────

    #[test]
    fn push_on_empty_pending_uploads_zero_files_but_creates_events_dir() {
        // First-sync UX: after saving credentials with no sessions yet,
        // push runs with zero pending events. It must still MKCOL the
        // events collection so the Meditate folder visibly appears on
        // the user's Nextcloud.
        let (db, fs) = setup();
        let sync = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new());
        let stats = sync.push().unwrap();
        assert_eq!(stats.pushed, 0,
            "no pending events → zero files uploaded");
        assert!(
            fs.list_collection("/Meditate/events/").unwrap().is_empty(),
            "no event files created on empty pending",
        );
    }

    #[test]
    fn push_leaves_no_tmp_file_behind_after_a_successful_batch() {
        // Atomic-PUT contract: a successful push uploads to .tmp then
        // MOVEs to the canonical name. Post-push, only canonical
        // names must remain — a lingering .tmp would (a) inflate the
        // collection listing and (b) re-appear in the next pull's
        // dedup tracker as garbage.
        let (db, fs) = setup();
        insert_session(&db, "x", 100);
        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();
        let paths = fs.paths();
        assert!(
            paths.iter().all(|p| !p.ends_with(".tmp")),
            "no .tmp stragglers; got paths={paths:?}"
        );
        assert!(
            paths.iter().any(|p| p.ends_with(".json")),
            "canonical .json batch must land; got paths={paths:?}"
        );
    }

    #[test]
    fn push_uploads_all_pending_events_in_a_single_bulk_file() {
        // Three pending events bundle into ONE remote file, not three.
        let (db, fs) = setup();
        for i in 0..3 {
            insert_session(&db, &format!("s-{i}"), 100 + i as u32);
        }
        let stats = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();
        assert_eq!(stats.pushed, 3);
        let listing = fs.list_collection("/Meditate/events/").unwrap();
        assert_eq!(listing.len(), 1,
            "all events bundle into one bulk file, not one per event");
        assert!(listing[0].ends_with(".json"));
    }

    #[test]
    fn push_filename_includes_min_lamport_and_a_batch_uuid() {
        // Filename layout: <min_lamport:014>__<batch_uuid>.json. Verify
        // the lamport prefix matches the lowest lamport_ts among
        // bundled events, and the batch_uuid is parseable.
        let (db, fs) = setup();
        insert_session(&db, "first",  100);
        insert_session(&db, "second", 200);
        insert_session(&db, "third",  300);
        let pending = db.pending_events().unwrap();
        let min_lamport = pending.iter().map(|(_, e)| e.lamport_ts).min().unwrap();

        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();
        let listing = fs.list_collection("/Meditate/events/").unwrap();
        assert_eq!(listing.len(), 1);
        let name = &listing[0];
        // Prefix must be the 14-digit zero-padded min lamport.
        let expected_prefix = format!("{min_lamport:014}__");
        assert!(name.starts_with(&expected_prefix),
            "filename `{name}` must begin with the min lamport prefix `{expected_prefix}`");
        // Suffix portion before .json must be parseable as a batch_uuid.
        let batch_uuid = parse_batch_uuid_from_filename(name).expect(
            "filename must parse as a batch uuid via the canonical parser");
        assert!(!batch_uuid.is_empty());
    }

    #[test]
    fn push_marks_events_synced_so_a_second_push_is_a_noop() {
        // After a successful push, nothing should be in pending. A
        // second push must do zero remote writes.
        let (db, fs) = setup();
        insert_session(&db, "2026-04-30T10:00:00", 600);
        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();
        assert!(db.pending_events().unwrap().is_empty(),
            "successful push must clear the pending queue");
        let count_after_first = fs.file_count();
        let stats = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();
        assert_eq!(stats.pushed, 0);
        assert_eq!(fs.file_count(), count_after_first,
            "second push must not write a new file");
    }

    #[test]
    fn push_records_its_own_batch_uuid_in_known_remote_files() {
        // Self-knowledge: after a successful push, the batch_uuid we
        // just wrote MUST be recorded locally. Otherwise the very next
        // pull on this same device would re-GET its own upload —
        // wasted bandwidth and a confusing trace in the logs.
        let (db, fs) = setup();
        insert_session(&db, "x", 100);
        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();
        let listing = fs.list_collection("/Meditate/events/").unwrap();
        let batch_uuid = parse_batch_uuid_from_filename(&listing[0]).unwrap();
        assert!(db.known_remote(Known::Files).unwrap().contains(&batch_uuid),
            "push must record the freshly-written batch_uuid as known");
    }

    #[test]
    fn push_serialises_events_as_a_json_array() {
        // Wire format is `Vec<Event>`. Pull on the other side parses
        // it as such; if push writes a single `Event` (not wrapped in
        // an array) it'd silently produce an unparseable file. Lock
        // the contract.
        let (db, fs) = setup();
        insert_session(&db, "2026-04-30T10:00:00", 600);
        let original_events: Vec<Event> = db.pending_events().unwrap()
            .into_iter().map(|(_, e)| e).collect();

        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();
        let listing = fs.list_collection("/Meditate/events/").unwrap();
        let body = fs.get(&format!("/Meditate/events/{}", listing[0]), u64::MAX).unwrap();
        // Must parse as Vec<Event>.
        let parsed: Vec<Event> = serde_json::from_slice(&body)
            .expect("body must be a JSON array of events");
        assert_eq!(parsed, original_events);
    }

    #[test]
    fn push_payload_field_round_trips_through_the_wire_format() {
        // Pin the payload field's presence — it carries the actual
        // session/label data that replay_events parses on the
        // receiving side. A future serde(skip) mistake would silently
        // drop it; this catches that.
        let (db, fs) = setup();
        insert_session(&db, "2026-04-30T10:00:00", 600);
        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();
        let listing = fs.list_collection("/Meditate/events/").unwrap();
        let body = fs.get(&format!("/Meditate/events/{}", listing[0]), u64::MAX).unwrap();
        let body_str = String::from_utf8(body).unwrap();
        assert!(body_str.contains("\"payload\""),
            "uploaded JSON must carry the payload field, got: {body_str}");
    }

    // ── Sync::pull — bulk format ─────────────────────────────────────────

    #[test]
    fn pull_against_empty_remote_dir_is_a_noop() {
        // First-ever sync: the remote /Meditate/events/ doesn't exist
        // yet, so PROPFIND returns NotFound. Pull must treat that as
        // "nothing upstream" rather than an error.
        let (db, fs) = setup();
        let stats = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap();
        assert_eq!(stats.new_events, 0);
    }

    #[test]
    fn pull_fetches_events_from_a_peer_bulk_file() {
        // Peer pushes 3 events as a single bulk file. We pull once →
        // we have all 3. The basic shape of cross-device sync.
        let (db_peer, fs) = setup();
        insert_session(&db_peer, "peer-a", 100);
        insert_session(&db_peer, "peer-b", 200);
        insert_session(&db_peer, "peer-c", 300);
        Sync::new(&db_peer, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();

        let (db_us, _) = setup();
        let stats = Sync::new(&db_us, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap();
        assert_eq!(stats.new_events, 3);
        let our_sessions = crate::db::list_sessions_from_db(&db_us).unwrap();
        assert_eq!(our_sessions.len(), 3);
    }

    #[test]
    fn pull_skips_a_remote_file_we_have_already_ingested() {
        // The dedup contract: once we've pulled a batch_uuid, a
        // subsequent pull MUST skip it (no GET, no replay overhead).
        // Verified by counting GETs via a counting fake.
        struct CountingGet {
            inner: FakeWebDav,
            gets: std::sync::atomic::AtomicUsize,
        }
        impl WebDav for CountingGet {
            fn list_collection(&self, p: &str) -> WebDavResult<Vec<String>> {
                self.inner.list_collection(p)
            }
            fn get_to(&self, p: &str, max_bytes: u64, out: &mut dyn std::io::Write) -> WebDavResult<std::io::Result<()>> {
                self.gets.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                self.inner.get_to(p, max_bytes, out)
            }
            fn put(&self, p: &str, b: &[u8]) -> WebDavResult<()> {
                self.inner.put(p, b)
            }
            fn mkcol(&self, p: &str) -> WebDavResult<()> {
                self.inner.mkcol(p)
            }
            fn delete(&self, p: &str) -> WebDavResult<()> {
                self.inner.delete(p)
            }
            fn move_to(&self, from: &str, to: &str) -> WebDavResult<()> {
                self.inner.move_to(from, to)
            }
        }

        let fs = FakeWebDav::new();
        // Peer pushes; we pull once.
        let db_peer = Database::open_in_memory().unwrap();
        insert_session(&db_peer, "from peer", 100);
        Sync::new(&db_peer, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();

        let counting = CountingGet {
            inner: fs.clone(),
            gets: std::sync::atomic::AtomicUsize::new(0),
        };
        let db_us = Database::open_in_memory().unwrap();
        Sync::new(&db_us, &counting, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap();
        assert_eq!(
            counting.gets.load(std::sync::atomic::Ordering::SeqCst), 1,
            "first pull must GET the file");

        // Second pull on the same device: no GETs.
        Sync::new(&db_us, &counting, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap();
        assert_eq!(
            counting.gets.load(std::sync::atomic::Ordering::SeqCst), 1,
            "second pull must skip the already-ingested file via known_remote_files");
    }

    #[test]
    fn pull_dedups_events_inside_a_bulk_file_against_local_known_event_uuids() {
        // Defense-in-depth: even if a forged remote file contains
        // an event whose UUID is already in our local log (e.g. a
        // peer re-uploading data, or a buggy peer), the per-event
        // dedup must prevent double-application.
        //
        // Setup: a peer pushes one event. We pull it. We then forge
        // a SECOND remote file (different batch_uuid) containing the
        // same event the peer published. Our second pull GETs the
        // forged file (different batch_uuid → known_remote_files miss)
        // but per-event dedup must skip the duplicate.
        let (db_peer, fs) = setup();
        insert_session(&db_peer, "shared", 100);
        let original_event = db_peer.pending_events().unwrap()
            .into_iter().map(|(_, e)| e).next().unwrap();
        Sync::new(&db_peer, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();

        let (db_us, _) = setup();
        Sync::new(&db_us, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap();
        assert_eq!(crate::db::list_sessions_from_db(&db_us).unwrap().len(), 1);

        // Forge a second remote file with the same event under a new
        // batch_uuid, bypassing our stored known_remote_files.
        let forged = vec![original_event];
        let body = serde_json::to_vec(&forged).unwrap();
        fs.put("/Meditate/events/00000000000099__forged-batch.json", &body).unwrap();

        let stats = Sync::new(&db_us, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap();
        assert_eq!(stats.new_events, 0,
            "events whose UUIDs we already know must not be reapplied");
        assert_eq!(crate::db::list_sessions_from_db(&db_us).unwrap().len(), 1,
            "row count must not grow under duplicate ingestion");
    }

    #[test]
    fn pull_skips_files_with_unrecognised_filename_shapes() {
        // The events dir might contain a `snapshot.json` (compaction
        // artefact, future) or a stray file someone uploaded by hand.
        // Pull must not bail on these — just skip and move on.
        let (db, fs) = setup();
        fs.put("/Meditate/events/snapshot.json", b"[]").unwrap();
        fs.put("/Meditate/events/random_garbage", b"junk").unwrap();
        let stats = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap();
        assert_eq!(stats.new_events, 0);
    }

    #[test]
    fn pull_propagates_invalid_event_json_as_typed_error() {
        // A correctly-named but corrupt batch file is a legit error
        // signal — surface it so the caller can log/notify, rather
        // than silently dropping events.
        let (db, fs) = setup();
        fs.put(
            "/Meditate/events/00000000000001__some-batch.json",
            b"this is not JSON",
        ).unwrap();
        let err = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap_err();
        assert!(matches!(err, SyncError::InvalidEvent(_)),
            "corrupt remote batch must surface as InvalidEvent, got {err:?}");
    }

    #[test]
    fn pull_after_peer_push_advances_local_lamport() {
        // The Lamport observation rule must fire through the pull path:
        // after pulling a peer's event with lamport=N, any local event
        // we author next must have lamport > N.
        let (db_peer, fs) = setup();
        for _ in 0..20 { db_peer.bump_lamport_clock().unwrap(); }
        insert_session(&db_peer, "peer-session", 100);
        let peer_lamport = db_peer.pending_events().unwrap()
            .iter().map(|(_, e)| e.lamport_ts).max().unwrap();
        Sync::new(&db_peer, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();

        let (db_us, _) = setup();
        Sync::new(&db_us, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap();
        assert!(db_us.lamport_clock().unwrap() > peer_lamport,
            "local clock {} must exceed observed peer lamport {}",
            db_us.lamport_clock().unwrap(), peer_lamport);
    }

    // ── Sync::sync — end-to-end two-device convergence ───────────────────

    #[test]
    fn sync_against_empty_remote_pushes_local_events_first() {
        // First-device-online scenario: nothing upstream yet, we have
        // local writes. sync() should surface them via push.
        let (db, fs) = setup();
        insert_session(&db, "2026-04-30T10:00:00", 600);
        let stats = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        assert_eq!(stats.pulled, 0);
        assert_eq!(stats.pushed, 1);
        assert_eq!(fs.file_count(), 1);
    }

    #[test]
    fn sync_two_devices_via_one_round_each_converges() {
        // Phone authors. Phone syncs (push). Laptop syncs (pull). Both
        // now have the same state.
        let (phone_db, fs) = setup();
        insert_session(&phone_db, "phone-session", 600);
        Sync::new(&phone_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();

        let (laptop_db, _) = setup();
        Sync::new(&laptop_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();

        let phone_sessions = crate::db::list_sessions_from_db(&phone_db).unwrap();
        let laptop_sessions = crate::db::list_sessions_from_db(&laptop_db).unwrap();
        assert_eq!(phone_sessions.len(), 1);
        assert_eq!(laptop_sessions.len(), 1);
        assert_eq!(phone_sessions[0].1.uuid, laptop_sessions[0].1.uuid,
            "the same row uuid must survive the wire round-trip");
    }

    #[test]
    fn sync_concurrent_authoring_converges_after_two_rounds() {
        // Both devices author offline, both sync. After both have
        // synced twice, both have everything.
        let (a_db, fs) = setup();
        let (b_db, _) = setup();
        insert_session(&a_db, "from A", 100);
        insert_session(&b_db, "from B", 200);

        Sync::new(&a_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        Sync::new(&b_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        Sync::new(&a_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        Sync::new(&b_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();

        let starts_a: std::collections::HashSet<String> = crate::db::list_sessions_from_db(&a_db)
            .unwrap().iter().map(|(_, s)| s.start_iso.clone()).collect();
        let starts_b: std::collections::HashSet<String> = crate::db::list_sessions_from_db(&b_db)
            .unwrap().iter().map(|(_, s)| s.start_iso.clone()).collect();
        assert_eq!(starts_a, starts_b, "both devices must converge");
        let expected: std::collections::HashSet<_> =
            ["from A", "from B"].iter().map(std::string::ToString::to_string).collect();
        assert_eq!(starts_a, expected);
    }

    #[test]
    fn sync_propagates_tombstones_across_devices() {
        // A authors, both have the row, A deletes, both sync, B no
        // longer has the row.
        let (a_db, fs) = setup();
        let (b_db, _) = setup();
        let session_id = insert_session(&a_db, "to-be-deleted", 100);
        Sync::new(&a_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        Sync::new(&b_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        assert_eq!(crate::db::list_sessions_from_db(&b_db).unwrap().len(), 1);

        a_db.delete_session(session_id).unwrap();
        Sync::new(&a_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        assert!(crate::db::list_sessions_from_db(&a_db).unwrap().is_empty());

        Sync::new(&b_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        assert!(crate::db::list_sessions_from_db(&b_db).unwrap().is_empty(),
            "tombstone must propagate via pull");
    }

    #[test]
    fn sync_is_idempotent_under_repeated_runs() {
        // Calling sync() N times after the same authoring activity
        // must not duplicate state on either side.
        let (a_db, fs) = setup();
        let (b_db, _) = setup();
        insert_session(&a_db, "from A", 100);
        insert_session(&b_db, "from B", 200);

        for _ in 0..4 {
            Sync::new(&a_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
            Sync::new(&b_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        }
        assert_eq!(crate::db::list_sessions_from_db(&a_db).unwrap().len(), 2);
        assert_eq!(crate::db::list_sessions_from_db(&b_db).unwrap().len(), 2);

        for _ in 0..2 {
            Sync::new(&a_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
            Sync::new(&b_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        }
        assert_eq!(crate::db::list_sessions_from_db(&a_db).unwrap().len(), 2);
        assert_eq!(crate::db::list_sessions_from_db(&b_db).unwrap().len(), 2);
    }

    #[test]
    fn sync_pulls_before_pushing() {
        // Pull-before-push semantics ensure local events authored AFTER
        // observing peer state inherit a lamport that exceeds the peer's.
        let (peer_db, fs) = setup();
        for _ in 0..50 { peer_db.bump_lamport_clock().unwrap(); }
        insert_session(&peer_db, "peer", 100);
        Sync::new(&peer_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        let peer_max_lamport = peer_db.lamport_clock().unwrap();

        let (us_db, _) = setup();
        Sync::new(&us_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        insert_session(&us_db, "ours", 200);
        let our_event_lamport = us_db.pending_events().unwrap()
            .iter()
            .find(|(_, e)| e.kind == "session_insert"
                       && e.device_id == us_db.device_id().unwrap())
            .map(|(_, e)| e.lamport_ts)
            .unwrap();
        assert!(our_event_lamport > peer_max_lamport,
            "post-sync local event at lamport {our_event_lamport} must exceed peer's max {peer_max_lamport}");
    }

    // ── Remote data lost — fail-safe on wiped Nextcloud ──────────────────
    //
    // After a successful sync this device has recorded one or more
    // batch_uuids in `known_remote_files`. If a later sync sees a
    // remote whose listing contains zero of those known uuids, the
    // remote was wiped (intentionally or not). Pushing local state in
    // that situation is a destructive surprise — the user might have
    // wiped the Nextcloud with the intent of also wiping this device.
    // The fail-safe surfaces this via `SyncError::RemoteDataLost` so
    // the shell can put up a "what do you want to do?" dialog.

    #[test]
    fn sync_does_not_trigger_remote_data_lost_on_first_ever_sync() {
        // First-ever sync: known_remote_files is empty, remote is
        // empty. Cannot trigger because the precondition (we've
        // previously synced) isn't met.
        let (db, fs) = setup();
        let result = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync();
        assert!(result.is_ok(),
            "fresh sync against empty remote must not trigger; got {result:?}");
    }

    #[test]
    fn sync_does_not_trigger_remote_data_lost_when_we_pull_a_peer_into_an_empty_local() {
        // Common scenario: laptop already populated Nextcloud, phone
        // is fresh. Phone's known_remote_files is empty (precondition
        // false), so pulling the peer's files must not trigger.
        let (peer_db, fs) = setup();
        insert_session(&peer_db, "peer", 100);
        Sync::new(&peer_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();

        let (us_db, _) = setup();
        let result = Sync::new(&us_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync();
        assert!(result.is_ok(),
            "first-time pull from a populated remote must not trigger");
    }

    #[test]
    fn sync_does_not_trigger_remote_data_lost_when_some_of_our_files_are_still_present() {
        // Partial wipe: known_remote_files has A, B, C; listing has
        // A, B (C deleted). At least one of ours survives → not the
        // "everything got wiped" pattern. Don't trigger.
        let (db, fs) = setup();
        insert_session(&db, "first", 100);
        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        insert_session(&db, "second", 200);
        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        // Now the remote has 2 files; both batch_uuids are in
        // known_remote_files. Manually delete just one.
        let listing: Vec<String> = fs
            .list_collection("/Meditate/events/").unwrap();
        assert_eq!(listing.len(), 2);
        fs.delete(&format!("/Meditate/events/{}", listing[0])).unwrap();

        let result = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync();
        assert!(result.is_ok(),
            "partial wipe must not trigger fail-safe; got {result:?}");
    }

    #[test]
    fn sync_triggers_remote_data_lost_when_every_known_file_is_gone() {
        // Setup: device pushes once → known_remote_files contains the
        // batch_uuid. Wipe the remote folder. Next sync: listing is
        // empty, but known_remote_files isn't → trigger.
        let (db, fs) = setup();
        insert_session(&db, "first", 100);
        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        assert_eq!(db.known_remote(Known::Files).unwrap().len(), 1);
        // Wipe the remote.
        for name in fs.list_collection("/Meditate/events/").unwrap() {
            fs.delete(&format!("/Meditate/events/{name}")).unwrap();
        }

        let err = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap_err();
        assert!(matches!(err, SyncError::RemoteDataLost),
            "wiped remote must surface RemoteDataLost; got {err:?}");
    }

    #[test]
    fn sync_triggers_remote_data_lost_even_when_a_peer_repopulated_with_new_files() {
        // Subtle case: our previous remote was wiped AND a peer wrote
        // new files. The listing is non-empty but contains none of our
        // known_remote_files entries — still a wipe from our point of
        // view. Trigger so the user sees the prompt.
        let (db, fs) = setup();
        insert_session(&db, "ours", 100);
        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        // Wipe the remote.
        for name in fs.list_collection("/Meditate/events/").unwrap() {
            fs.delete(&format!("/Meditate/events/{name}")).unwrap();
        }
        // Peer authors and pushes its own data.
        let (peer_db, _) = setup();
        insert_session(&peer_db, "peer", 200);
        Sync::new(&peer_db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();

        // We sync. Remote has ONE file (the peer's), but it's not one
        // we've previously seen. Our known set has entries → trigger.
        let err = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap_err();
        assert!(matches!(err, SyncError::RemoteDataLost),
            "peer-repopulated wipe must still trigger; got {err:?}");
    }

    #[test]
    fn push_local_recovery_reuploads_every_old_session() {
        // "Push My Data" after a wiped server: the next sync raises no
        // "data lost" and uploads the sessions, sounds and guided files
        // synced before the wipe.
        let (db, fs) = setup();
        let (sounds, guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        insert_session(&db, "2026-01-01T08:00:00", 100);
        let bell = seed_custom_bell_sound(&db, sounds.path(), "Gong", b"RIFF", "wav");
        db.insert_guided_file_with_uuid(GUIDE, "Body scan", "/x/b.ogg", 600, false).unwrap();
        std::fs::write(guided.path().join(format!("{GUIDE}.ogg")), b"OggS").unwrap();
        let sync = Sync::new(&db, &fs, "Meditate", sounds.path().into(), guided.path().into());
        sync.sync().unwrap();
        assert!(db.pending_events().unwrap().is_empty(), "sanity: the first sync uploaded everything");
        for path in fs.paths() {
            fs.delete(&path).unwrap();
        }

        crate::sync::settings::prepare_push_local_recovery(&db).unwrap();
        let result = sync.sync();
        assert!(result.is_ok(), "the sync after the recovery must succeed; got {result:?}");

        let peer = Database::open_in_memory().unwrap();
        let (peer_sounds, peer_guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        Sync::new(&peer, &fs, "Meditate", peer_sounds.path().into(), peer_guided.path().into()).sync().unwrap();
        let sessions = crate::db::list_sessions_from_db(&peer).unwrap();
        assert_eq!(sessions.len(), 1, "a fresh device gets the old session");
        assert_eq!(sessions[0].1.duration_secs, 100);
        assert!(peer_sounds.path().join(format!("{bell}.wav")).exists(), "and the sound");
        assert!(peer_guided.path().join(format!("{GUIDE}.ogg")).exists(), "and the guided file");
    }

    #[test]
    fn sync_remote_data_lost_does_not_modify_local_state() {
        // The fail-safe gates the destructive write. When it fires,
        // pending events must remain pending and known_remote_files
        // must be untouched — the user hasn't decided yet whether to
        // push or wipe, so we leave everything as-is.
        let (db, fs) = setup();
        insert_session(&db, "first", 100);
        Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        // Author a new pending event AFTER the successful sync.
        insert_session(&db, "second", 200);
        let pending_before = db.pending_events().unwrap().len();
        let known_before = db.known_remote(Known::Files).unwrap();

        // Wipe remote.
        for name in fs.list_collection("/Meditate/events/").unwrap() {
            fs.delete(&format!("/Meditate/events/{name}")).unwrap();
        }

        let _ = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap_err();
        let pending_after = db.pending_events().unwrap().len();
        let known_after = db.known_remote(Known::Files).unwrap();
        assert_eq!(pending_after, pending_before,
            "RemoteDataLost must not flip the pending flag on any event");
        assert_eq!(known_after, known_before,
            "RemoteDataLost must not modify known_remote_files");
    }

    #[test]
    fn sync_error_remote_data_lost_displays_a_clear_message() {
        // The Display string flows into the diagnostics log and (later)
        // the user-facing dialog body. Pin the wording so a future copy
        // edit doesn't accidentally make it ambiguous.
        let s = SyncError::RemoteDataLost.to_string();
        assert!(s.contains("remote") || s.contains("Nextcloud"),
            "must mention what was lost (remote/Nextcloud), got: {s}");
        assert!(s.contains("data lost") || s.contains("wiped") || s.contains("missing"),
            "must indicate the loss explicitly, got: {s}");
    }

    // ── Bulk-import scale ────────────────────────────────────────────────

    #[test]
    fn push_2700_events_uploads_a_single_bulk_file() {
        // The motivating use case: a 2700-event Insight Timer import
        // becomes ONE PUT. Without bundling this would have been 2700
        // PUTs, each 3-15 s on a slow Nextcloud — hours of total time.
        // We use 2700 here matching the real import; the assertion is
        // structural (one file regardless of count).
        let (db, fs) = setup();
        for i in 0..2700 {
            insert_session(&db, &format!("import-{i:04}"), 100);
        }
        let stats = Sync::new(&db, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();
        assert_eq!(stats.pushed, 2700);
        assert_eq!(fs.list_collection("/Meditate/events/").unwrap().len(), 1,
            "bulk import must produce exactly one remote file");
        assert!(db.pending_events().unwrap().is_empty());
    }

    #[test]
    fn push_2700_events_then_peer_pull_reconstructs_every_session() {
        // End-to-end bulk-import convergence: 2700 events go up as one
        // file; a fresh peer's pull replays all 2700 sessions locally.
        let (db_a, fs) = setup();
        for i in 0..2700 {
            insert_session(&db_a, &format!("a-{i:04}"), 100);
        }
        Sync::new(&db_a, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();

        let (db_b, _) = setup();
        let stats = Sync::new(&db_b, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).pull().unwrap();
        assert_eq!(stats.new_events, 2700);
        assert_eq!(crate::db::list_sessions_from_db(&db_b).unwrap().len(), 2700);
    }

    // ── Push-side dedup: PUT failure modes ────────────────────────────────

    #[test]
    fn push_propagates_a_non_rate_limit_error() {
        // 401 Unauthorized is unrecoverable from this side — the user
        // needs to fix credentials. Push must surface it as a SyncError
        // so the runner records it on `last_sync_error`.
        let (db, _) = setup();
        for i in 0..5 { insert_session(&db, &format!("e-{i}"), 100); }
        let bad = Scripted::puts(|_| Some(WebDavError::Unauthorized));
        let err = Sync::new(&db, &bad, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap_err();
        assert_matches!(err, SyncError::WebDav(WebDavError::Unauthorized));
        // No events get marked synced after a failure (we didn't reach
        // the post-PUT mark step). Pending stays full so the next sync
        // retries the whole batch.
        assert_eq!(db.pending_events().unwrap().len(), 5);
    }

    /// The bell sound BELL and the guided file GUIDE, both on this device.
    fn a_sound_and_a_guide(db: &Database) -> (tempfile::TempDir, tempfile::TempDir) {
        let (sounds, guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        crate::sync::fake::with_audio(db, sounds.path(), guided.path());
        (sounds, guided)
    }

    fn sync_in<'a, W: WebDav>(db: &'a Database, w: &'a W, dirs: &(tempfile::TempDir, tempfile::TempDir)) -> Sync<'a, W> {
        Sync::new(db, w, "Meditate", dirs.0.path().into(), dirs.1.path().into())
    }

    #[test]
    fn a_temporary_server_error_on_an_upload_is_tried_next_sync() {
        let (db, _) = setup();
        let dirs = a_sound_and_a_guide(&db);
        crate::sync::uploads::start_sync(&db).unwrap();
        let server = Scripted::refusing("/sounds/", 503);
        let err = sync_in(&db, &server, &dirs).sync().unwrap_err();
        assert_matches!(err, SyncError::WebDav(WebDavError::Server { status: 503, .. }));
        assert!(server.inner.paths().iter().any(|p| p.contains(GUIDE)), "the guided file still went up");
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap(), []);

        crate::sync::uploads::start_sync(&db).unwrap();
        let healthy = Scripted::puts(|_| None).on(&server.inner);
        sync_in(&db, &healthy, &dirs).sync().unwrap();
        assert!(healthy.inner.paths().iter().any(|p| p.contains(BELL)), "the next sync uploads it");
    }

    #[test]
    fn a_lasting_refusal_parks_the_upload() {
        let (db, _) = setup();
        let dirs = a_sound_and_a_guide(&db);
        let server = Scripted::refusing("/guided/", 415);
        sync_in(&db, &server, &dirs).sync().unwrap();
        assert_eq!(
            crate::sync::uploads::parked_files(&db).unwrap(),
            [(GUIDE.to_string(), crate::sync::uploads::SyncRefusal::Refused(415))],
        );
    }

    #[test]
    fn an_endless_rate_limit_stops_the_sync_without_marking_the_file() {
        let (db, _) = setup();
        let dirs = a_sound_and_a_guide(&db);
        let server = Scripted::puts(|p: &str| p.contains("/sounds/").then(|| WebDavError::from_status(429, Some(0), "")));
        let err = sync_in(&db, &server, &dirs).sync().unwrap_err();
        assert_matches!(err, SyncError::WebDav(WebDavError::RateLimited { .. }));
        assert_eq!(db.upload_failure(BELL).unwrap(), None);
    }

    #[test]
    fn a_refused_login_or_a_redirect_on_an_upload_counts_against_no_file() {
        for error in [WebDavError::from_status(401, None, ""), WebDavError::from_status(302, None, "")] {
            let (db, _) = setup();
            let dirs = a_sound_and_a_guide(&db);
            let server = Scripted::puts(|p: &str| p.contains("/sounds/").then(|| error.clone()));
            assert!(sync_in(&db, &server, &dirs).sync().is_err(), "{error:?} stops the sync");
            assert_eq!(db.upload_failure(BELL).unwrap(), None, "{error:?}");
        }
    }

    #[test]
    fn a_release_during_a_sync_is_kept() {
        let (db, _) = setup();
        let dirs = a_sound_and_a_guide(&db);
        crate::sync::uploads::start_sync(&db).unwrap();
        // The sound is refused for good, the guided file only for now.
        let first = Scripted::puts(|p: &str| {
            let status = if p.contains("/sounds/") { 413 } else if p.contains("/guided/") { 503 } else { return None };
            Some(WebDavError::from_status(status, None, ""))
        });
        assert!(sync_in(&db, &first, &dirs).sync().is_err());
        assert_eq!(crate::sync::uploads::parked_files(&db).unwrap().len(), 1, "the sound is parked");

        crate::sync::uploads::start_sync(&db).unwrap();
        let server = Scripted::puts(|p: &str| {
            p.contains("/guided/").then(|| {
                crate::sync::indicator::sync_now(&db).unwrap(); // Sync Now, mid-upload
                WebDavError::from_status(415, None, "")
            })
        })
        .on(&first.inner);
        sync_in(&db, &server, &dirs).sync().unwrap();
        assert_eq!(
            crate::sync::uploads::parked_files(&db).unwrap(),
            [(GUIDE.to_string(), crate::sync::uploads::SyncRefusal::Refused(415))],
            "the sound is released, the guided file parked",
        );
    }


    /// Folders as Nextcloud keeps them, unlike `FakeWebDav`: MKCOL on an
    /// existing folder is 405 (`exists`; some servers send 409), and
    /// MKCOL, PUT or MOVE into a missing folder is 409; listing a
    /// missing folder is 404.
    struct StrictWebDav {
        inner: FakeWebDav,
        dirs: std::sync::Mutex<std::collections::HashSet<String>>,
        exists: u16,
    }
    impl StrictWebDav {
        fn new() -> Self {
            Self { inner: FakeWebDav::new(), dirs: std::sync::Mutex::new(std::collections::HashSet::from(["/".to_string()])), exists: 405 }
        }
        fn parent_exists(&self, p: &str) -> bool {
            let p = crate::sync::fake::norm(p);
            let parent = p.rsplit_once('/').map_or("", |(dir, _)| dir);
            self.dirs.lock().unwrap().contains(if parent.is_empty() { "/" } else { parent })
        }
    }
    impl WebDav for StrictWebDav {
        fn list_collection(&self, p: &str) -> WebDavResult<Vec<String>> {
            if !self.dirs.lock().unwrap().contains(&crate::sync::fake::norm(p)) {
                return Err(WebDavError::NotFound);
            }
            self.inner.list_collection(p)
        }
        fn get_to(&self, p: &str, max_bytes: u64, out: &mut dyn std::io::Write) -> WebDavResult<std::io::Result<()>> { self.inner.get_to(p, max_bytes, out) }
        fn put(&self, p: &str, body: &[u8]) -> WebDavResult<()> {
            if !self.parent_exists(p) {
                return Err(WebDavError::from_status(409, None, ""));
            }
            self.inner.put(p, body)
        }
        fn mkcol(&self, p: &str) -> WebDavResult<()> {
            if !self.parent_exists(p) {
                return Err(WebDavError::from_status(409, None, ""));
            }
            if !self.dirs.lock().unwrap().insert(crate::sync::fake::norm(p)) {
                return Err(WebDavError::from_status(self.exists, None, ""));
            }
            Ok(())
        }
        fn delete(&self, p: &str) -> WebDavResult<()> { self.inner.delete(p) }
        fn move_to(&self, from: &str, to: &str) -> WebDavResult<()> {
            if !self.parent_exists(to) {
                return Err(WebDavError::from_status(409, None, ""));
            }
            self.inner.move_to(from, to)
        }
    }

    #[test]
    fn an_existing_folder_is_fine() {
        for exists in [405, 409] {
            let (db, _) = setup();
            let (sounds, guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
            let server = StrictWebDav { exists, ..StrictWebDav::new() };
            for round in 0..2 {
                insert_session(&db, &format!("2026-01-0{}T08:00:00+00:00", round + 1), 60);
                seed_custom_bell_sound(&db, sounds.path(), &format!("Gong {round}"), b"RIFF", "wav");
                let guide = uuid::Uuid::new_v4().to_string();
                db.insert_guided_file_with_uuid(&guide, &format!("Talk {round}"), "/x/t.ogg", 600, false).unwrap();
                std::fs::write(guided.path().join(format!("{guide}.ogg")), b"OggS").unwrap();
                Sync::new(&db, &server, "Meditate", sounds.path().into(), guided.path().into())
                    .sync()
                    .unwrap_or_else(|e| panic!("{exists}, sync {round}: {e:?}"));
            }
        }
    }

    #[test]
    fn two_syncs_with_audio_files_work_against_a_strict_server() {
        // The second sync creates folders that exist already; Nextcloud
        // refuses that, and sync must take it as "already there".
        let (db, _) = setup();
        let (sounds, guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let server = StrictWebDav::new();
        let mut uuids = Vec::new();
        for round in 0..2 {
            insert_session(&db, &format!("2026-01-0{}T08:00:00+00:00", round + 1), 60);
            uuids.push(seed_custom_bell_sound(&db, sounds.path(), &format!("Gong {round}"), b"RIFF", "wav") + ".wav");
            let guide = uuid::Uuid::new_v4().to_string();
            db.insert_guided_file_with_uuid(&guide, &format!("Talk {round}"), "/x/t.ogg", 600, false).unwrap();
            std::fs::write(guided.path().join(format!("{guide}.ogg")), b"OggS").unwrap();
            uuids.push(guide + ".ogg");
            Sync::new(&db, &server, "Meditate", sounds.path().into(), guided.path().into())
                .sync()
                .unwrap_or_else(|e| panic!("sync {round} failed: {e:?}"));
        }

        let peer = Database::open_in_memory().unwrap();
        let (peer_sounds, peer_guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        Sync::new(&peer, &server, "Meditate", peer_sounds.path().into(), peer_guided.path().into())
            .sync()
            .unwrap();
        assert_eq!(crate::db::list_sessions_from_db(&peer).unwrap().len(), 2);
        for name in &uuids {
            let dir = if name.ends_with(".wav") { &peer_sounds } else { &peer_guided };
            assert!(dir.path().join(name).exists(), "{name} reached the new device");
        }
    }

    #[test]
    fn a_file_the_server_refuses_waits_for_retry_and_the_rest_syncs() {
        // One 413 or 507 failed every sync: later files never went up,
        // the status stayed red, and each sync sent the body again.
        use crate::sync::uploads::{self, SyncRefusal};
        let (db, _) = setup();
        let dirs = a_sound_and_a_guide(&db);
        let server = Scripted::refusing("/guided/", 413);
        let sync = sync_in(&db, &server, &dirs);
        sync.sync().expect("the rest of the sync completes");
        assert!(server.inner.paths().iter().any(|p| p.contains(BELL)), "the bell still went up");
        assert_eq!(uploads::parked_files(&db).unwrap(), [(GUIDE.to_string(), SyncRefusal::TooLargeForServer)]);
        let attempts = server.refused();
        sync.sync().unwrap();
        assert_eq!(server.refused(), attempts, "not sent again");
        crate::sync::indicator::sync_now(&db).unwrap(); // the user's Sync Now
        sync.sync().unwrap();
        assert!(server.refused() > attempts, "Sync Now sends it");
    }

    #[test]
    fn a_full_server_and_a_file_over_the_cap_are_named_too() {
        use crate::sync::uploads::{self, SyncRefusal};
        let (db, _) = setup();
        let (sounds, guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        db.insert_guided_file_with_uuid(GUIDE, "Body scan", "/x/b.ogg", 600, false).unwrap();
        std::fs::write(guided.path().join(format!("{GUIDE}.ogg")), b"OggS").unwrap();
        let big = "1a2b3c4d-5e6f-4a7b-8c9d-0e1f2a3b4c5d";
        db.insert_guided_file_with_uuid(big, "Retreat talk", "/x/r.ogg", 9000, false).unwrap();
        std::fs::File::create(guided.path().join(format!("{big}.ogg")))
            .unwrap()
            .set_len(crate::sound::MAX_CUSTOM_GUIDED_BYTES + 1)
            .unwrap();
        let server = Scripted::refusing("/guided/", 507);
        Sync::new(&db, &server, "Meditate", sounds.path().into(), guided.path().into()).sync().unwrap();
        assert_eq!(
            uploads::parked_files(&db).unwrap(),
            [(big.to_string(), SyncRefusal::TooLargeToSync), (GUIDE.to_string(), SyncRefusal::ServerFull)],
        );
        assert_eq!(server.refused(), 1, "the big one was never read or sent");
    }

    /// A PUT that landed on the server but timed out here left a full
    /// `.tmp` behind for good: each push mints a new batch name.
    #[test]
    fn a_failed_upload_removes_its_tmp_file() {
        struct LandsThenTimesOut(FakeWebDav);
        impl WebDav for LandsThenTimesOut {
            fn list_collection(&self, p: &str) -> WebDavResult<Vec<String>> { self.0.list_collection(p) }
            fn get_to(&self, p: &str, max_bytes: u64, out: &mut dyn std::io::Write) -> WebDavResult<std::io::Result<()>> { self.0.get_to(p, max_bytes, out) }
            fn put(&self, p: &str, b: &[u8]) -> WebDavResult<()> {
                self.0.put(p, b)?;
                Err(WebDavError::Network("timed out".into()))
            }
            fn mkcol(&self, p: &str) -> WebDavResult<()> { self.0.mkcol(p) }
            fn delete(&self, p: &str) -> WebDavResult<()> { self.0.delete(p) }
            fn move_to(&self, from: &str, to: &str) -> WebDavResult<()> { self.0.move_to(from, to) }
        }
        let (db, fs) = setup();
        insert_session(&db, "x", 100);
        let server = LandsThenTimesOut(fs.clone());
        Sync::new(&db, &server, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap_err();
        assert!(!fs.paths().iter().any(|p| p.ends_with(".tmp")), "left behind: {:?}", fs.paths());
        assert_eq!(db.pending_events().unwrap().len(), 1);
    }

    /// A peer compacting a batch between our listing and our GET failed
    /// the whole sync, upload included.
    #[test]
    fn a_batch_compacted_away_mid_pull_is_skipped() {
        struct ListsAGhost(FakeWebDav);
        impl WebDav for ListsAGhost {
            fn list_collection(&self, p: &str) -> WebDavResult<Vec<String>> {
                let mut names = self.0.list_collection(p)?;
                names.push("00000000000001__ghost.json".into());
                Ok(names)
            }
            fn get_to(&self, p: &str, max_bytes: u64, out: &mut dyn std::io::Write) -> WebDavResult<std::io::Result<()>> { self.0.get_to(p, max_bytes, out) }
            fn put(&self, p: &str, b: &[u8]) -> WebDavResult<()> { self.0.put(p, b) }
            fn mkcol(&self, p: &str) -> WebDavResult<()> { self.0.mkcol(p) }
            fn delete(&self, p: &str) -> WebDavResult<()> { self.0.delete(p) }
            fn move_to(&self, from: &str, to: &str) -> WebDavResult<()> { self.0.move_to(from, to) }
        }
        let (db_a, fs) = setup();
        insert_session(&db_a, "from-a", 100);
        Sync::new(&db_a, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).push().unwrap();

        let (db_b, _) = setup();
        insert_session(&db_b, "from-b", 100);
        let server = ListsAGhost(fs.clone());
        Sync::new(&db_b, &server, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new()).sync().unwrap();
        assert_eq!(crate::db::list_sessions_from_db(&db_b).unwrap().len(), 2);
        assert!(db_b.pending_events().unwrap().is_empty());
        assert!(!db_b.known_remote(Known::Files).unwrap().contains("ghost"));
    }

    // ── B.6.2: Push side for custom bell-sound audio files ──────────────

    /// Drop a fake audio file at the canonical local path. Returns
    /// the bell-sound row's uuid.
    fn seed_custom_bell_sound(
        db: &Database,
        sounds_dir: &std::path::Path,
        name: &str,
        body: &[u8],
        ext: &str,
    ) -> String {
        let uuid = uuid::Uuid::new_v4().to_string();
        let mime = match ext {
            "ogg" => "audio/ogg",
            "mp3" => "audio/mpeg",
            "opus" => "audio/opus",
            "flac" => "audio/flac",
            "m4a" => "audio/mp4",
            _ => "audio/wav",
        };
        db.insert_bell_sound_with_uuid(
            &uuid,
            name,
            &format!("/some/source/path/{uuid}.{ext}"),
            false,
            mime,
            BellSoundCategory::General,
        ).unwrap();
        std::fs::create_dir_all(sounds_dir).unwrap();
        std::fs::write(sounds_dir.join(format!("{uuid}.{ext}")), body).unwrap();
        uuid
    }

    #[test]
    fn push_uploads_local_only_custom_sound_file() {
        let (db, fs) = setup();
        let tmp = tempfile::tempdir().unwrap();
        let uuid = seed_custom_bell_sound(&db, tmp.path(), "Custom A", b"AUDIO", "ogg");

        let sync = Sync::new(&db, &fs, "Meditate", tmp.path().to_path_buf(), tmp.path().to_path_buf());
        sync.push().unwrap();

        let put = fs.paths();
        assert!(
            put.iter().any(|p| p.ends_with(&format!("Meditate/sounds/{uuid}.ogg"))),
            "expected sounds/{uuid}.ogg in remote, got {put:?}",
        );
        // Body round-trips intact.
        let remote_path = format!("/Meditate/sounds/{uuid}.ogg");
        assert_eq!(fs.get(&remote_path, u64::MAX).unwrap(), b"AUDIO");
        // Recorded as known so a second push doesn't re-PUT.
        assert!(db.known_remote(Known::Sounds).unwrap().contains(&uuid));
    }

    #[test]
    fn push_skips_already_known_remote_sounds() {
        let (db, fs) = setup();
        let tmp = tempfile::tempdir().unwrap();
        let uuid = seed_custom_bell_sound(&db, tmp.path(), "Already up", b"AUDIO", "wav");
        // Pretend a previous sync already uploaded it.
        db.record_known_remote(Known::Sounds, &uuid).unwrap();

        Sync::new(&db, &fs, "Meditate", tmp.path().to_path_buf(), tmp.path().to_path_buf())
            .push().unwrap();

        // Sounds dir on remote stays empty (no PUT issued).
        let put = fs.paths();
        assert!(
            !put.iter().any(|p| p.contains("/sounds/")),
            "expected no sound PUT for already-known row, got {put:?}",
        );
    }

    #[test]
    fn push_skips_bundled_sounds() {
        let (db, fs) = setup();
        let tmp = tempfile::tempdir().unwrap();
        // Bundled rows: file_path is a GResource path, not a local
        // filesystem path, and they shouldn't ride sync at all.
        db.insert_bell_sound_with_uuid(
            "bundled-1",
            "Bowl",
            "/io/github/janekbt/Meditate/sounds/bowl.wav",
            true,
            "audio/wav",
            BellSoundCategory::General,
        ).unwrap();

        Sync::new(&db, &fs, "Meditate", tmp.path().to_path_buf(), tmp.path().to_path_buf())
            .push().unwrap();

        let put = fs.paths();
        assert!(
            !put.iter().any(|p| p.contains("/sounds/")),
            "bundled sounds must not be PUT, got {put:?}",
        );
    }

    #[test]
    fn push_skips_custom_with_missing_local_file() {
        // Row exists but the local file isn't there yet. Typical case:
        // the row arrived via event sync but the audio hasn't been
        // pulled. Push should skip the file silently — the puller
        // will fetch. (The bell_sound_insert event still rides up
        // as part of the events batch, but no /sounds/ PUT.)
        let (db, fs) = setup();
        let tmp = tempfile::tempdir().unwrap();
        let uuid = uuid::Uuid::new_v4().to_string();
        db.insert_bell_sound_with_uuid(
            &uuid,
            "From peer",
            "/peer/path/file.wav",
            false,
            "audio/wav",
            BellSoundCategory::General,
        ).unwrap();

        Sync::new(&db, &fs, "Meditate", tmp.path().to_path_buf(), tmp.path().to_path_buf())
            .push().unwrap();

        let paths = fs.paths();
        assert!(
            !paths.iter().any(|p| p.contains("/sounds/")),
            "no /sounds/ PUT expected when local file is missing, got {paths:?}",
        );
        assert!(!db.known_remote(Known::Sounds).unwrap().contains(&uuid),
            "row must NOT be marked known when its file wasn't actually uploaded");
    }

    // ── B.6.3: Pull side for custom bell-sound audio files ──────────────

    #[test]
    fn pull_downloads_custom_sound_file_referenced_by_replayed_event() {
        // Source device imports a custom sound + pushes events + file.
        // Peer pulls: replays the bell_sound_insert event, then GETs
        // the audio file and saves it to the canonical local path.
        let (db_src, fs) = setup();
        let tmp_src = tempfile::tempdir().unwrap();
        let uuid = seed_custom_bell_sound(&db_src, tmp_src.path(), "Custom A", b"AUDIO", "wav");
        Sync::new(&db_src, &fs, "Meditate", tmp_src.path().to_path_buf(), tmp_src.path().to_path_buf())
            .push().unwrap();

        // Peer side — fresh DB, fresh sounds dir.
        let db_peer = Database::open_in_memory().unwrap();
        let tmp_peer = tempfile::tempdir().unwrap();
        Sync::new(&db_peer, &fs, "Meditate", tmp_peer.path().to_path_buf(), tmp_peer.path().to_path_buf())
            .pull().unwrap();

        // Bell-sound row replicated.
        let peer_sounds = db_peer.list_bell_sounds().unwrap();
        assert_eq!(peer_sounds.len(), 1);
        assert_eq!(peer_sounds[0].uuid, uuid);

        // Audio file landed at the peer's canonical path.
        let local = tmp_peer.path().join(format!("{uuid}.wav"));
        assert!(local.exists(), "expected file at {local:?}");
        assert_eq!(std::fs::read(&local).unwrap(), b"AUDIO");

        // Recorded as known.
        assert!(db_peer.known_remote(Known::Sounds).unwrap().contains(&uuid));
    }

    #[test]
    fn a_pulled_custom_sound_lands_where_the_shells_look_for_it() {
        // The pull writes the file; the shells play it through
        // `audio_files::bell_sound_file`. Both must agree on the place,
        // and neither may follow the source device's stored path.
        let (db_src, fs) = setup();
        let tmp_src = tempfile::tempdir().unwrap();
        let uuid = seed_custom_bell_sound(&db_src, tmp_src.path(), "Custom A", b"AUDIO", "wav");
        Sync::new(&db_src, &fs, "Meditate", tmp_src.path().to_path_buf(), tmp_src.path().to_path_buf())
            .push().unwrap();
        let db_peer = Database::open_in_memory().unwrap();
        let tmp_peer = tempfile::tempdir().unwrap();
        Sync::new(&db_peer, &fs, "Meditate", tmp_peer.path().to_path_buf(), tmp_peer.path().to_path_buf())
            .pull().unwrap();

        let sound = db_peer.list_bell_sounds().unwrap().pop().unwrap();
        assert!(!sound.file_path.starts_with(tmp_peer.path().to_str().unwrap()),
            "the stored path is the source device's");
        let Some(crate::audio_files::BellSoundFile::Local(local)) =
            crate::audio_files::bell_sound_file(&sound, tmp_peer.path(), |_| None::<()>)
        else {
            panic!("a custom sound resolves to a local file");
        };
        assert_eq!(std::fs::read(&local).unwrap(), b"AUDIO", "uuid {uuid}");
    }

    // ── "Did this sync change what the screens show?" ───────────────

    /// The screens a pass of `peer` over `fs` changed.
    fn peer_pass(peer: &Database, fs: &FakeWebDav) -> Refresh {
        let tmp = tempfile::tempdir().unwrap();
        let sync = Sync::new(peer, fs, "Meditate", tmp.path().to_path_buf(), tmp.path().to_path_buf());
        sync.sync().unwrap();
        sync.refresh()
    }

    #[test]
    fn a_pulled_session_refreshes_the_log_and_stats() {
        let (db_src, fs) = setup();
        insert_session(&db_src, "2026-10-01T07:00:00", 600);
        peer_pass(&db_src, &fs);

        let peer = Database::open_in_memory().unwrap();
        assert_eq!(peer_pass(&peer, &fs), Refresh { log: true, stats: true, ..Refresh::NONE });
        assert_eq!(peer_pass(&peer, &fs), Refresh::NONE, "a second sync has nothing new");
    }

    #[test]
    fn a_pulled_setting_refreshes_setup_and_stats() {
        let (db_src, fs) = setup();
        crate::goal::write_daily_goal_mins(&db_src, 45).unwrap();
        peer_pass(&db_src, &fs);

        let peer = Database::open_in_memory().unwrap();
        assert_eq!(peer_pass(&peer, &fs), Refresh { setup: true, stats: true, ..Refresh::NONE }, "Stats shows the goal");

        db_src.set_setting("starting_bell_active", "true").unwrap();
        peer_pass(&db_src, &fs);
        assert_eq!(peer_pass(&peer, &fs), Refresh { setup: true, ..Refresh::NONE }, "Stats shows no other setting");
    }

    #[test]
    fn a_sync_that_only_uploads_refreshes_nothing() {
        let (db, fs) = setup();
        let tmp = tempfile::tempdir().unwrap();
        insert_session(&db, "2026-10-01T07:00:00", 600);
        let sync = Sync::new(&db, &fs, "Meditate", tmp.path().to_path_buf(), tmp.path().to_path_buf());
        assert_eq!(sync.sync().unwrap().pushed, 1);
        assert_eq!(sync.refresh(), Refresh::NONE, "our own edits are already on screen");
    }

    #[test]
    fn a_failed_upload_still_reports_what_the_download_applied() {
        let (db_src, fs) = setup();
        insert_session(&db_src, "2026-10-01T07:00:00", 600);
        peer_pass(&db_src, &fs);

        let peer = Database::open_in_memory().unwrap();
        insert_session(&peer, "2026-10-02T07:00:00", 300);
        let tmp = tempfile::tempdir().unwrap();
        let bad = Scripted::puts(|_| Some(WebDavError::Unauthorized)).on(&fs);
        let sync = Sync::new(&peer, &bad, "Meditate", tmp.path().to_path_buf(), tmp.path().to_path_buf());
        assert!(sync.sync().is_err());
        assert_eq!(sync.refresh(), Refresh { log: true, stats: true, ..Refresh::NONE });
    }

    #[test]
    fn a_downloaded_audio_file_refreshes_the_guided_list_and_setup() {
        // The row came in an earlier sync while its file wasn't on the
        // server yet; the file landing later must still refresh the
        // screens, though no new event comes with it.
        let (db_src, fs) = setup();
        let tmp_src = tempfile::tempdir().unwrap();
        let uuid = uuid::Uuid::new_v4().to_string();
        db_src.insert_bell_sound_with_uuid(
            &uuid, "Late", "/src/late.wav", false, "audio/wav", BellSoundCategory::General,
        ).unwrap();
        Sync::new(&db_src, &fs, "Meditate", tmp_src.path().to_path_buf(), tmp_src.path().to_path_buf())
            .push().unwrap();

        let db_peer = Database::open_in_memory().unwrap();
        let tmp_peer = tempfile::tempdir().unwrap();
        let sync = Sync::new(&db_peer, &fs, "Meditate", tmp_peer.path().to_path_buf(), tmp_peer.path().to_path_buf());
        let first = sync.sync().unwrap();
        assert_eq!((first.pulled, first.files_pulled), (1, 0), "row now, no file yet");

        fs.put(&format!("Meditate/sounds/{uuid}.wav"), b"AUDIO").unwrap();
        let second = sync.sync().unwrap();
        assert_eq!((second.pulled, second.files_pulled), (0, 1));
        assert_eq!(sync.refresh(), Refresh { setup: true, ..Refresh::NONE }, "a bell sound is not on the guided list");

        let guided = uuid::Uuid::new_v4().to_string();
        db_src.insert_guided_file_with_uuid(&guided, "Late talk", "/src/late.ogg", 60, false).unwrap();
        Sync::new(&db_src, &fs, "Meditate", tmp_src.path().to_path_buf(), tmp_src.path().to_path_buf())
            .push().unwrap();
        sync.sync().unwrap();
        fs.put(&format!("Meditate/guided/{guided}.ogg"), b"AUDIO").unwrap();
        assert_eq!(sync.sync().unwrap().files_pulled, 1);
        assert_eq!(sync.refresh(), Refresh { guided: true, setup: true, ..Refresh::NONE });
    }

    #[test]
    fn pull_skips_a_sound_file_already_on_disk() {
        // The steady-state sync loop: a file this device already has
        // is not fetched again.
        let (db_src, fs) = setup();
        let tmp_src = tempfile::tempdir().unwrap();
        let uuid = seed_custom_bell_sound(&db_src, tmp_src.path(), "Custom", b"AUDIO", "wav");
        Sync::new(&db_src, &fs, "Meditate", tmp_src.path().to_path_buf(), tmp_src.path().to_path_buf())
            .push().unwrap();

        let db_peer = Database::open_in_memory().unwrap();
        let tmp_peer = tempfile::tempdir().unwrap();
        let sync_peer = Sync::new(&db_peer, &fs, "Meditate", tmp_peer.path().to_path_buf(), tmp_peer.path().to_path_buf());
        sync_peer.pull().unwrap();
        // Change the remote copy: a second GET would overwrite ours.
        fs.put(&format!("/Meditate/sounds/{uuid}.wav"), b"CHANGED").unwrap();
        sync_peer.pull().unwrap();

        assert_eq!(std::fs::read(tmp_peer.path().join(format!("{uuid}.wav"))).unwrap(), b"AUDIO");
    }

    #[test]
    fn a_pulled_delete_removes_the_audio_file() {
        // Deleting a bell or guided file on one device left the
        // audio on every other device.
        let (db_a, fs) = setup();
        let (a_sounds, a_guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let bell = seed_custom_bell_sound(&db_a, a_sounds.path(), "Mine", b"AUDIO", "wav");
        let guided = uuid::Uuid::new_v4().to_string();
        db_a.insert_guided_file_with_uuid(&guided, "Guide", "/elsewhere/g.ogg", 60, false).unwrap();
        std::fs::write(a_guided.path().join(format!("{guided}.ogg")), b"OGG").unwrap();
        let sync_a = Sync::new(&db_a, &fs, "Meditate", a_sounds.path().to_path_buf(), a_guided.path().to_path_buf());
        sync_a.sync().unwrap();

        let db_b = Database::open_in_memory().unwrap();
        let (b_sounds, b_guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let sync_b = Sync::new(&db_b, &fs, "Meditate", b_sounds.path().to_path_buf(), b_guided.path().to_path_buf());
        sync_b.sync().unwrap();
        let b_bell = b_sounds.path().join(format!("{bell}.wav"));
        let b_guide = b_guided.path().join(format!("{guided}.ogg"));
        assert!(b_bell.exists() && b_guide.exists(), "precondition: B pulled both files");
        std::fs::write(b_sounds.path().join("other.wav"), b"KEEP").unwrap();

        db_a.delete_bell_sound(&bell).unwrap();
        db_a.delete_guided_file(&guided).unwrap();
        sync_a.sync().unwrap();
        sync_b.sync().unwrap();

        assert!(!b_bell.exists(), "the bell's audio goes with its row");
        assert!(!b_guide.exists(), "the guided audio goes with its row");
        assert!(b_sounds.path().join("other.wav").exists(), "other files stay");
    }

    #[test]
    fn pull_skips_bundled_sounds() {
        // Bundled sounds ride the event log (rows replicate) but the
        // audio files live in each device's binary — pull must not
        // try to GET them.
        let (db_src, fs) = setup();
        let tmp_src = tempfile::tempdir().unwrap();
        db_src.insert_bell_sound_with_uuid(
            "bundled-1",
            "Bowl",
            "/io/github/janekbt/Meditate/sounds/bowl.wav",
            true,
            "audio/wav",
            BellSoundCategory::General,
        ).unwrap();
        Sync::new(&db_src, &fs, "Meditate", tmp_src.path().to_path_buf(), tmp_src.path().to_path_buf())
            .push().unwrap();

        let db_peer = Database::open_in_memory().unwrap();
        let tmp_peer = tempfile::tempdir().unwrap();
        Sync::new(&db_peer, &fs, "Meditate", tmp_peer.path().to_path_buf(), tmp_peer.path().to_path_buf())
            .pull().unwrap();

        // No file written for the bundled row.
        assert!(
            !tmp_peer.path().join("bundled-1.wav").exists(),
            "bundled rows must not produce a local file pull",
        );
    }

    /// A device with the rows of BELL ("Gong") and GUIDE ("Body scan")
    /// but not their files, which the server holds.
    fn a_device_missing_its_audio(sound: &[u8], guide: &[u8]) -> (Database, FakeWebDav, (tempfile::TempDir, tempfile::TempDir)) {
        let db = Database::open_in_memory().unwrap();
        let dirs = a_sound_and_a_guide(&db);
        std::fs::remove_file(dirs.0.path().join(format!("{BELL}.wav"))).unwrap();
        std::fs::remove_file(dirs.1.path().join(format!("{GUIDE}.ogg"))).unwrap();
        let fs = FakeWebDav::new();
        fs.put(&format!("/Meditate/sounds/{BELL}.wav"), sound).unwrap();
        fs.put(&format!("/Meditate/guided/{GUIDE}.ogg"), guide).unwrap();
        (db, fs, dirs)
    }

    fn listed(db: &Database) -> Vec<(String, crate::sync::uploads::SyncRefusal)> {
        crate::sync::uploads::listed(db).unwrap().into_iter().map(|(_, name, why)| (name, why)).collect()
    }

    #[test]
    fn a_sound_over_the_limit_is_listed_and_not_requested_again() {
        use crate::sync::uploads::SyncRefusal;
        let (db, fs, dirs) = a_device_missing_its_audio(&vec![0u8; MAX_CUSTOM_BELL_BYTES as usize + 1], b"OggS");
        let server = Scripted::gets(|_| None).on(&fs);
        sync_in(&db, &server, &dirs).sync().expect("the sync succeeds without the file");
        assert!(!dirs.0.path().join(format!("{BELL}.wav")).exists(), "10 MB + 1 byte must not be saved");
        assert_eq!(listed(&db), [("Gong".to_string(), SyncRefusal::TooLargeToDownload)]);
        let gets = server.audio_gets();
        sync_in(&db, &server, &dirs).sync().unwrap();
        assert_eq!(server.audio_gets(), gets, "the next sync doesn't request it");
    }

    #[test]
    fn sync_now_fetches_a_file_that_is_small_enough_now() {
        let (db, fs, dirs) = a_device_missing_its_audio(&vec![0u8; MAX_CUSTOM_BELL_BYTES as usize + 1], b"OggS");
        sync_in(&db, &fs, &dirs).sync().unwrap();
        fs.put(&format!("/Meditate/sounds/{BELL}.wav"), b"SMALL").unwrap();
        crate::sync::indicator::sync_now(&db).unwrap();
        sync_in(&db, &fs, &dirs).sync().unwrap();
        assert_eq!(std::fs::read(dirs.0.path().join(format!("{BELL}.wav"))).unwrap(), b"SMALL");
        assert!(listed(&db).is_empty());
    }

    #[test]
    fn a_guided_file_over_the_limit_is_cut_off_and_listed() {
        use crate::sync::uploads::SyncRefusal;
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", &vec![0u8; MAX_CUSTOM_GUIDED_BYTES as usize + 1]);
        sync_in(&db, &fs, &dirs).sync().expect("the sync succeeds without the file");
        assert_eq!(std::fs::read_dir(dirs.1.path()).unwrap().count(), 0, "no guided file and no part of it");
        assert_eq!(listed(&db), [("Body scan".to_string(), SyncRefusal::TooLargeToDownload)]);
    }

    #[test]
    fn a_server_error_on_one_download_lets_the_rest_sync() {
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
        insert_session(&db, "2026-11-29T08:00:00", 600);
        let failing = Scripted::failing_gets("/sounds/", WebDavError::from_status(500, None, "")).on(&fs);
        crate::sync::uploads::start_sync(&db).unwrap();
        let err = sync_in(&db, &failing, &dirs).sync().unwrap_err();
        assert_matches!(err, SyncError::WebDav(WebDavError::Server { status: 500, .. }));
        assert_eq!(std::fs::read(dirs.1.path().join(format!("{GUIDE}.ogg"))).unwrap(), b"OggS", "the guided file behind it");
        assert!(db.pending_events().unwrap().is_empty(), "the session went up");
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &fs, &dirs).sync().unwrap();
        assert_eq!(std::fs::read(dirs.0.path().join(format!("{BELL}.wav"))).unwrap(), b"RIFF", "the next sync downloads it");
    }

    #[test]
    fn a_server_error_on_a_download_in_two_syncs_parks_the_file() {
        use crate::sync::uploads::SyncRefusal;
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
        let failing = Scripted::failing_gets("/sounds/", WebDavError::from_status(500, None, "")).on(&fs);
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &failing, &dirs).sync().unwrap_err();
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &failing, &dirs).sync().expect("the second failure parks it");
        assert_eq!(listed(&db), [("Gong".to_string(), SyncRefusal::Refused(500))]);
        let gets = failing.audio_gets();
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &failing, &dirs).sync().unwrap();
        assert_eq!(failing.audio_gets(), gets, "not requested until Sync Now");
        crate::sync::indicator::sync_now(&db).unwrap();
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &fs, &dirs).sync().unwrap();
        assert_eq!(std::fs::read(dirs.0.path().join(format!("{BELL}.wav"))).unwrap(), b"RIFF", "Sync Now requests it again");
    }

    #[test]
    fn a_refused_download_of_a_file_known_here_is_listed() {
        use crate::sync::uploads::SyncRefusal;
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
        sync_in(&db, &fs, &dirs).sync().unwrap();
        std::fs::remove_file(dirs.0.path().join(format!("{BELL}.wav"))).unwrap();
        let refusing = Scripted::failing_gets("/sounds/", WebDavError::from_status(403, None, "")).on(&fs);
        sync_in(&db, &refusing, &dirs).sync().unwrap();
        assert_eq!(listed(&db), [("Gong".to_string(), SyncRefusal::Refused(403))]);
        let gets = refusing.audio_gets();
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &refusing, &dirs).sync().unwrap();
        assert_eq!(refusing.audio_gets(), gets, "not requested until Sync Now");
        crate::sync::indicator::sync_now(&db).unwrap();
        sync_in(&db, &fs, &dirs).sync().unwrap();
        assert_eq!(std::fs::read(dirs.0.path().join(format!("{BELL}.wav"))).unwrap(), b"RIFF", "Sync Now requests it again");
    }

    #[test]
    fn a_download_missing_on_the_server_in_two_syncs_is_listed() {
        use crate::sync::uploads::SyncRefusal;
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
        fs.delete(&format!("/Meditate/sounds/{BELL}.wav")).unwrap();
        let server = Scripted::gets(|_| None).on(&fs);
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &server, &dirs).sync().expect("a first 404 is quiet");
        assert!(listed(&db).is_empty());
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &server, &dirs).sync().unwrap();
        assert_eq!(listed(&db), [("Gong".to_string(), SyncRefusal::Refused(404))]);
        let gets = server.audio_gets();
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &server, &dirs).sync().unwrap();
        assert_eq!(server.audio_gets(), gets, "not requested until Sync Now");
    }

    #[test]
    fn a_file_that_cant_be_saved_in_two_syncs_is_listed() {
        use crate::sync::uploads::SyncRefusal;
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
        // A folder where the download's part file goes: it can't be written.
        std::fs::create_dir(dirs.0.path().join(format!("{BELL}.wav.part"))).unwrap();
        let server = Scripted::gets(|_| None).on(&fs);
        crate::sync::uploads::start_sync(&db).unwrap();
        // The first pass, then a follow-up pass of the same sync.
        for _ in 0..2 {
            let err = sync_in(&db, &server, &dirs).sync().unwrap_err();
            assert_matches!(err, SyncError::LocalFile(_));
        }
        assert_eq!(server.audio_gets(), 0, "nothing comes down while the sound can't be saved");
        crate::sync::uploads::start_sync(&db).unwrap();
        sync_in(&db, &fs, &dirs).sync().expect("the second failure parks it");
        assert_eq!(std::fs::read(dirs.1.path().join(format!("{GUIDE}.ogg"))).unwrap(), b"OggS", "the guided file behind it");
        assert_eq!(listed(&db), [("Gong".to_string(), SyncRefusal::NotSaved)]);
    }

    #[test]
    fn a_lasting_refusal_parks_the_download() {
        use crate::sync::uploads::SyncRefusal;
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
        let refusing = Scripted::failing_gets("/sounds/", WebDavError::from_status(403, None, "")).on(&fs);
        sync_in(&db, &refusing, &dirs).sync().expect("a lasting refusal parks the file");
        assert_eq!(listed(&db), [("Gong".to_string(), SyncRefusal::Refused(403))]);
    }

    #[test]
    fn a_lost_connection_on_a_download_still_uploads() {
        for gone in [WebDavError::Network("reset".into()), WebDavError::RateLimited { retry_after: None }] {
            let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
            insert_session(&db, "2026-11-29T08:00:00", 600);
            let dropping = Scripted::failing_gets("/sounds/", gone.clone()).on(&fs);
            let err = sync_in(&db, &dropping, &dirs).sync().unwrap_err();
            assert_eq!(err.to_string(), SyncError::from(gone).to_string());
            assert_eq!(dropping.audio_gets(), 1, "the guided file behind it is not requested");
            assert!(db.pending_events().unwrap().is_empty(), "the session went up");
            assert!(listed(&db).is_empty() && db.upload_failure(BELL).unwrap().is_none(), "not counted against the sound");
        }
        // After a server error on the sound, the guided file loses the connection.
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
        insert_session(&db, "2026-11-29T08:00:00", 600);
        let server = Scripted::gets(|p| {
            if p.contains("/guided/") {
                Some(WebDavError::Network("reset".into()))
            } else {
                p.contains("/sounds/").then(|| WebDavError::from_status(500, None, ""))
            }
        })
        .on(&fs);
        let err = sync_in(&db, &server, &dirs).sync().unwrap_err();
        assert_matches!(err, SyncError::WebDav(WebDavError::Network(_))); // the runner retries it soon
        assert!(db.pending_events().unwrap().is_empty(), "the session went up");
    }

    #[test]
    fn a_failed_upload_wins_over_a_failed_download() {
        for put in [WebDavError::from_status(507, None, ""), WebDavError::Network("reset".into())] {
            let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
            insert_session(&db, "2026-11-29T08:00:00", 600);
            let server = Scripted::failing_gets("/sounds/", WebDavError::from_status(500, None, "")).failing_puts(put.clone()).on(&fs);
            let err = sync_in(&db, &server, &dirs).sync().unwrap_err();
            assert_eq!(err.to_string(), SyncError::from(put).to_string());
        }
    }

    #[test]
    fn a_row_with_an_id_too_long_for_a_file_name_is_skipped() {
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
        let long = "s".repeat(300);
        db.insert_bell_sound_with_uuid(&long, "Long", "/x/l.wav", false, "audio/wav", BellSoundCategory::General).unwrap();
        fs.put(&format!("/Meditate/sounds/{long}.wav"), b"RIFF").unwrap();
        db.record_known_remote(Known::Sounds, &long).unwrap(); // an older build uploaded it
        sync_in(&db, &fs, &dirs).sync().unwrap();
        assert_eq!(std::fs::read(dirs.1.path().join(format!("{GUIDE}.ogg"))).unwrap(), b"OggS");
        assert_eq!(listed(&db), [("Long".to_string(), crate::sync::uploads::SyncRefusal::Unreadable)]);
    }

    #[test]
    fn a_refused_login_on_a_download_stops_the_sync() {
        let (db, fs, dirs) = a_device_missing_its_audio(b"RIFF", b"OggS");
        let refusing = Scripted::failing_gets("/sounds/", WebDavError::Unauthorized).on(&fs);
        let err = sync_in(&db, &refusing, &dirs).sync().unwrap_err();
        assert_matches!(err, SyncError::WebDav(WebDavError::Unauthorized));
        assert_eq!(refusing.audio_gets(), 1, "no later file is requested");
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_file_is_listed_and_the_rest_syncs() {
        use crate::sync::uploads::SyncRefusal;
        use std::os::unix::fs::PermissionsExt;
        let db = Database::open_in_memory().unwrap();
        let dirs = a_sound_and_a_guide(&db);
        let sound = dirs.0.path().join(format!("{BELL}.wav"));
        std::fs::set_permissions(&sound, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::File::open(&sound).is_ok() {
            return; // root reads it anyway
        }
        let fs = FakeWebDav::new();
        sync_in(&db, &fs, &dirs).sync().unwrap();
        assert_eq!(fs.get(&format!("/Meditate/guided/{GUIDE}.ogg"), u64::MAX).unwrap(), b"OggS");
        assert_eq!(listed(&db), [("Gong".to_string(), SyncRefusal::Unreadable)]);
        std::fs::set_permissions(&sound, std::fs::Permissions::from_mode(0o644)).unwrap();
        sync_in(&db, &fs, &dirs).sync().unwrap();
        assert!(fs.get(&format!("/Meditate/sounds/{BELL}.wav"), u64::MAX).is_err(), "parked until Sync Now");
        crate::sync::indicator::sync_now(&db).unwrap();
        sync_in(&db, &fs, &dirs).sync().unwrap();
        assert_eq!(fs.get(&format!("/Meditate/sounds/{BELL}.wav"), u64::MAX).unwrap(), b"RIFF");
    }

    #[test]
    fn sync_pull_then_push_uploads_locally_authored_sound_file() {
        // Regression for a bug where pull's "I have this file
        // locally, skip the GET" branch ALSO marked the uuid as
        // known. Push then filtered it out and the file never
        // went up to remote. Ground truth: importing on the source
        // device + sync should land both the row AND the audio
        // file on the remote, so the peer can pull both.
        let (db, fs) = setup();
        let tmp = tempfile::tempdir().unwrap();
        let uuid = seed_custom_bell_sound(&db, tmp.path(), "Custom A", b"AUDIO", "wav");

        // Full sync = pull THEN push, just like sync_with_progress.
        Sync::new(&db, &fs, "Meditate", tmp.path().to_path_buf(), tmp.path().to_path_buf())
            .sync().unwrap();

        // File landed on remote.
        let put = fs.paths();
        assert!(
            put.iter().any(|p| p.ends_with(&format!("Meditate/sounds/{uuid}.wav"))),
            "expected sounds/{uuid}.wav on remote after sync, got {put:?}",
        );
        // Body intact.
        assert_eq!(fs.get(&format!("/Meditate/sounds/{uuid}.wav"), u64::MAX).unwrap(), b"AUDIO");
        // Known set marks it now (post-PUT).
        assert!(db.known_remote(Known::Sounds).unwrap().contains(&uuid));
    }

    #[test]
    fn push_uploads_sound_alongside_pending_events() {
        // The mainline path: user has both pending events AND custom
        // sound files. Both go up in one push. Events get their
        // batch file at /events/, sound gets PUT at /sounds/.
        let (db, fs) = setup();
        let tmp = tempfile::tempdir().unwrap();
        insert_session(&db, "2026-05-04T08:00:00", 600);
        let uuid = seed_custom_bell_sound(&db, tmp.path(), "Custom", b"AUDIO", "wav");

        Sync::new(&db, &fs, "Meditate", tmp.path().to_path_buf(), tmp.path().to_path_buf())
            .push().unwrap();

        let paths = fs.paths();
        assert!(paths.iter().any(|p| p.contains("/events/") && p.ends_with(".json")),
            "events file missing from remote: {paths:?}");
        assert!(paths.iter().any(|p| p.ends_with(&format!("/sounds/{uuid}.wav"))),
            "sound file missing from remote: {paths:?}");
    }

    // ── Compaction (events-dir file-count bound) ─────────────────────────

    /// Push `n` single-session batches through `sync` so the events
    /// dir accumulates one file per call, mimicking save-triggered
    /// sync minting one batch per session.
    fn push_n_batches(db: &Database, fs: &FakeWebDav, n: usize) {
        let sync = Sync::new(db, fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new());
        for i in 0..n {
            insert_session(db, &format!("2026-01-01T00:{:02}:00", i % 60), 60);
            sync.push().unwrap();
        }
    }

    fn events_listing(fs: &FakeWebDav) -> Vec<String> {
        fs.list_collection("/Meditate/events/").unwrap()
    }

    #[test]
    fn sync_below_threshold_does_not_compact() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, 3);
        Sync::new(&db, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();
        assert_eq!(events_listing(&fs).len(), 3,
            "3 batches ≤ threshold must stay untouched");
        assert!(
            !fs.paths().iter().any(|p| p.ends_with("compacted.json")),
            "no manifest may appear before the first compaction",
        );
    }

    #[test]
    fn sync_over_threshold_compacts_to_one_file_plus_manifest() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        assert_eq!(events_listing(&fs).len(), COMPACT_THRESHOLD + 1);

        Sync::new(&db, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();

        let listing = events_listing(&fs);
        assert_eq!(listing.len(), 1,
            "all batches must merge into one consolidated file, \
             got {listing:?}");
        let manifest: CompactionManifest = serde_json::from_slice(
            &fs.get("/Meditate/compacted.json", u64::MAX).unwrap(),
        ).unwrap();
        assert_eq!(manifest.swallowed.len(), COMPACT_THRESHOLD + 1,
            "every swallowed batch_uuid must be recorded");
        // The survivor is the consolidated file, not a swallowed one.
        let survivor = parse_batch_uuid_from_filename(&listing[0]).unwrap();
        assert!(!manifest.swallowed.contains(&survivor));
    }

    #[test]
    fn fresh_peer_converges_from_consolidated_file() {
        let (db_a, fs) = setup();
        push_n_batches(&db_a, &fs, COMPACT_THRESHOLD + 1);
        Sync::new(&db_a, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();

        let db_b = Database::open_in_memory().unwrap();
        Sync::new(&db_b, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();
        assert_eq!(
            db_b.known_event_uuids().unwrap(),
            db_a.known_event_uuids().unwrap(),
            "a fresh device pulling only the consolidated file must \
             end with device A's full event log",
        );
    }

    #[test]
    fn peer_knowing_only_swallowed_batches_survives_compaction() {
        // Device B synced before compaction, so its known_remote_files
        // are exactly the batches compaction later deletes. Its next
        // pull must consult the manifest and NOT fire RemoteDataLost.
        let (db_a, fs) = setup();
        push_n_batches(&db_a, &fs, COMPACT_THRESHOLD + 1);

        let db_b = Database::open_in_memory().unwrap();
        let sync_b = Sync::new(&db_b, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new());
        // pull, not sync: pull never compacts, so B ends up knowing
        // exactly the soon-to-be-swallowed batches and nothing else.
        sync_b.pull().unwrap();

        // A compacts them all away.
        Sync::new(&db_a, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();
        assert_eq!(events_listing(&fs).len(), 1, "compaction ran");

        // B's pull: zero of its known batches remain, but the
        // manifest vouches for them → normal pull, no data-lost.
        let stats = sync_b.pull().expect(
            "manifest must suppress the false RemoteDataLost");
        assert_eq!(stats.new_events, 0,
            "consolidated file carries nothing B doesn't have");
        // And B recorded the consolidated file, so the next pull is
        // an ordinary any_match=true round.
        sync_b.pull().unwrap();
    }

    #[test]
    fn genuine_full_wipe_still_fires_remote_data_lost() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        let sync = Sync::new(&db, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new());
        sync.sync().unwrap(); // compacted: 1 batch + manifest

        // User deletes the whole Meditate folder — manifest included.
        for p in fs.paths() { let _ = fs.delete(&p); }

        let err = sync.pull().unwrap_err();
        assert_matches!(err, SyncError::RemoteDataLost);
    }

    #[test]
    fn surviving_manifest_does_not_mask_a_batch_wipe() {
        // Partial wipe: every batch file is gone but compacted.json
        // survived. The manifest alone must NOT vouch — an empty
        // events listing is still data loss.
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        let sync = Sync::new(&db, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new());
        sync.sync().unwrap();

        for p in fs.paths() {
            if p.contains("/events/") { fs.delete(&p).unwrap(); }
        }
        assert!(fs.get("/Meditate/compacted.json", u64::MAX).is_ok(),
            "precondition: manifest survives the partial wipe");

        let err = sync.pull().unwrap_err();
        assert_matches!(err, SyncError::RemoteDataLost);
    }

    #[test]
    fn compaction_records_consolidated_batch_as_known() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        let sync = Sync::new(&db, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new());
        sync.sync().unwrap();

        let survivor = parse_batch_uuid_from_filename(
            &events_listing(&fs)[0]).unwrap();
        assert!(
            db.known_remote(Known::Files).unwrap().contains(&survivor),
            "compacting device must know its own consolidated file",
        );
        // Follow-up sync: ordinary round, nothing re-ingested, no
        // second compaction (1 file ≤ threshold).
        let stats = sync.sync().unwrap();
        assert_eq!(stats.pulled, 0);
        assert_eq!(events_listing(&fs).len(), 1);
    }

    #[test]
    fn duplicate_consolidated_files_dedupe_on_pull() {
        // Two devices racing the same compaction can each upload a
        // consolidated file before seeing the other's deletes. A
        // fresh peer must still converge without duplicate events.
        let (db_a, fs) = setup();
        push_n_batches(&db_a, &fs, COMPACT_THRESHOLD + 1);
        let sync_a = Sync::new(&db_a, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new());
        sync_a.sync().unwrap();
        // Simulate the loser's upload: a second consolidated file
        // with the same event payload under a fresh uuid.
        let body = fs.get(
            &format!("/Meditate/events/{}", events_listing(&fs)[0]),
            u64::MAX,
        ).unwrap();
        fs.put(
            "/Meditate/events/00000000000001__racing-device.json",
            &body,
        ).unwrap();

        let db_b = Database::open_in_memory().unwrap();
        Sync::new(&db_b, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new())
            .pull().unwrap();
        assert_eq!(
            db_b.known_event_uuids().unwrap(),
            db_a.known_event_uuids().unwrap(),
            "event_uuid dedup must collapse the racing duplicates",
        );
    }

    /// Deletes answer 429 while `rate_limited` is set, and one name
    /// always answers 403.
    struct RefusesDeletes {
        inner: FakeWebDav,
        rate_limited: std::sync::atomic::AtomicBool,
        forbidden: std::sync::Mutex<Option<String>>,
        deletes: std::sync::atomic::AtomicUsize,
    }
    impl RefusesDeletes {
        fn new(inner: &FakeWebDav) -> Self {
            Self { inner: inner.clone(), rate_limited: true.into(), forbidden: Default::default(), deletes: Default::default() }
        }
    }
    impl WebDav for RefusesDeletes {
        fn list_collection(&self, p: &str) -> WebDavResult<Vec<String>> { self.inner.list_collection(p) }
        fn get_to(&self, p: &str, max_bytes: u64, out: &mut dyn std::io::Write) -> WebDavResult<std::io::Result<()>> { self.inner.get_to(p, max_bytes, out) }
        fn put(&self, p: &str, b: &[u8]) -> WebDavResult<()> { self.inner.put(p, b) }
        fn mkcol(&self, p: &str) -> WebDavResult<()> { self.inner.mkcol(p) }
        fn delete(&self, p: &str) -> WebDavResult<()> {
            use std::sync::atomic::Ordering;
            self.deletes.fetch_add(1, Ordering::SeqCst);
            if self.forbidden.lock().unwrap().as_deref().is_some_and(|name| p.ends_with(name)) {
                return Err(WebDavError::from_status(403, None, ""));
            }
            if self.rate_limited.load(Ordering::SeqCst) {
                return Err(WebDavError::from_status(429, Some(0), ""));
            }
            self.inner.delete(p)
        }
        fn move_to(&self, from: &str, to: &str) -> WebDavResult<()> { self.inner.move_to(from, to) }
    }

    fn swallowed(fs: &FakeWebDav) -> std::collections::BTreeSet<String> {
        serde_json::from_slice::<CompactionManifest>(&fs.get("/Meditate/compacted.json", u64::MAX).unwrap())
            .unwrap()
            .swallowed
    }

    #[test]
    fn compaction_stops_deleting_at_a_rate_limit() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        let server = RefusesDeletes::new(&fs);
        Sync::new(&db, &server, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();
        assert_eq!(server.deletes.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(events_listing(&fs).len(), COMPACT_THRESHOLD + 2, "the old batches and the new one");
    }

    #[test]
    fn compaction_finishes_its_deletes_before_compacting_again() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        let server = RefusesDeletes::new(&fs);
        Sync::new(&db, &server, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();
        let merged = swallowed(&fs);
        let consolidated: Vec<String> = events_listing(&fs)
            .into_iter()
            .filter(|n| !merged.contains(&parse_batch_uuid_from_filename(n).unwrap()))
            .collect();

        server.rate_limited.store(false, std::sync::atomic::Ordering::SeqCst);
        Sync::new(&db, &server, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();
        assert_eq!(events_listing(&fs), consolidated, "the old batches went, no second copy of the log came");
    }

    #[test]
    fn a_rate_limit_on_the_leftovers_stops_the_round() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        let server = RefusesDeletes::new(&fs);
        let sync = || Sync::new(&db, &server, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();
        sync();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD);
        let before = events_listing(&fs).len();
        let deletes = server.deletes.load(std::sync::atomic::Ordering::SeqCst);
        sync();
        assert_eq!(server.deletes.load(std::sync::atomic::Ordering::SeqCst), deletes + 1, "one delete, then stop");
        assert_eq!(events_listing(&fs).len(), before, "no second copy of the log while the server refuses");
    }

    #[test]
    fn compaction_runs_when_an_audio_upload_fails() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        let dirs = a_sound_and_a_guide(&db);
        let err = sync_in(&db, &Scripted::refusing("/sounds/", 503).on(&fs), &dirs).sync().unwrap_err();
        assert_matches!(err, SyncError::WebDav(WebDavError::Server { status: 503, .. }));
        assert_eq!(events_listing(&fs).len(), 1, "the batches merged though the sound failed");
    }

    #[test]
    fn a_batch_that_cant_be_deleted_doesnt_stop_compaction() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        let stuck = events_listing(&fs).remove(0);
        let server = RefusesDeletes::new(&fs);
        server.rate_limited.store(false, std::sync::atomic::Ordering::SeqCst);
        *server.forbidden.lock().unwrap() = Some(stuck.clone());
        let sync = || Sync::new(&db, &server, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();
        sync();
        assert_eq!(events_listing(&fs).len(), 2, "the stuck batch and the consolidated one");

        push_n_batches(&db, &fs, COMPACT_THRESHOLD);
        sync();
        let listing = events_listing(&fs);
        assert_eq!(listing.len(), 2, "the new batches merged; got {listing:?}");
        assert!(listing.contains(&stuck));
    }

    #[test]
    fn second_compaction_unions_manifest_with_first() {
        // Round 2 (threshold crossed again later) must keep round 1's
        // swallowed uuids in the manifest — a peer can lag arbitrarily
        // many compactions behind.
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        let sync = Sync::new(&db, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new());
        sync.sync().unwrap();
        let round1: CompactionManifest = serde_json::from_slice(
            &fs.get("/Meditate/compacted.json", u64::MAX).unwrap(),
        ).unwrap();

        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        sync.sync().unwrap();
        let round2: CompactionManifest = serde_json::from_slice(
            &fs.get("/Meditate/compacted.json", u64::MAX).unwrap(),
        ).unwrap();
        assert!(round1.swallowed.is_subset(&round2.swallowed),
            "manifest merge must be a union, not an overwrite");
        assert!(round2.swallowed.len() > round1.swallowed.len());
        assert_eq!(events_listing(&fs).len(), 1);
    }

    #[test]
    fn compaction_keeps_a_batch_this_device_never_pulled() {
        // Peer B pushes between A's pull and A's compaction. A's
        // consolidated file lacks B's events, so B's batch must stay.
        let (db_a, fs) = setup();
        push_n_batches(&db_a, &fs, COMPACT_THRESHOLD + 1);
        let db_b = Database::open_in_memory().unwrap();
        push_n_batches(&db_b, &fs, 1);
        let b_batch = events_listing(&fs).into_iter()
            .find(|n| !db_a.known_remote(Known::Files).unwrap()
                .contains(&parse_batch_uuid_from_filename(n).unwrap()))
            .unwrap();

        Sync::new(&db_a, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new())
            .maybe_compact_events().unwrap();

        assert!(events_listing(&fs).contains(&b_batch),
            "an unpulled peer batch must survive compaction");
        let manifest: CompactionManifest = serde_json::from_slice(
            &fs.get("/Meditate/compacted.json", u64::MAX).unwrap(),
        ).unwrap();
        assert!(!manifest.swallowed
            .contains(&parse_batch_uuid_from_filename(&b_batch).unwrap()));

        let db_c = Database::open_in_memory().unwrap();
        Sync::new(&db_c, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new())
            .pull().unwrap();
        assert!(db_b.known_event_uuids().unwrap()
            .is_subset(&db_c.known_event_uuids().unwrap()),
            "a fresh peer must still receive B's events");
    }

    #[test]
    fn corrupt_manifest_aborts_compaction_untouched() {
        let (db, fs) = setup();
        push_n_batches(&db, &fs, COMPACT_THRESHOLD + 1);
        fs.put("/Meditate/compacted.json", b"not json").unwrap();

        let sync = Sync::new(&db, &fs, "Meditate",
            std::path::PathBuf::new(), std::path::PathBuf::new());
        assert!(sync.maybe_compact_events().is_err());

        assert_eq!(fs.get("/Meditate/compacted.json", u64::MAX).unwrap(),
            b"not json", "a corrupt manifest must not be overwritten");
        assert_eq!(events_listing(&fs).len(), COMPACT_THRESHOLD + 1,
            "no batch may be uploaded or deleted");
    }

    /// Device A with one custom bell and one guided file, synced; then a
    /// fresh device B synced once. Returns B's pieces and both file paths.
    fn b_with_pulled_bell_and_guide(
        fs: &FakeWebDav,
    ) -> (Database, tempfile::TempDir, tempfile::TempDir, std::path::PathBuf, std::path::PathBuf) {
        let db_a = Database::open_in_memory().unwrap();
        let (a_sounds, a_guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let bell = seed_custom_bell_sound(&db_a, a_sounds.path(), "Mine", b"AUDIO", "wav");
        let guided = uuid::Uuid::new_v4().to_string();
        db_a.insert_guided_file_with_uuid(&guided, "Guide", "/elsewhere/g.ogg", 60, false).unwrap();
        std::fs::write(a_guided.path().join(format!("{guided}.ogg")), b"OGG").unwrap();
        Sync::new(&db_a, fs, "Meditate", a_sounds.path().to_path_buf(), a_guided.path().to_path_buf())
            .sync().unwrap();

        let db_b = Database::open_in_memory().unwrap();
        let (b_sounds, b_guided) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let b_bell = b_sounds.path().join(format!("{bell}.wav"));
        let b_guide = b_guided.path().join(format!("{guided}.ogg"));
        (db_b, b_sounds, b_guided, b_bell, b_guide)
    }

    #[test]
    fn a_leftover_part_file_does_not_stop_a_full_download() {
        // An interrupted download must never sit under the real name,
        // or the next push uploads the cut-off file over the good one.
        let (_, fs) = setup();
        let (db_b, b_sounds, b_guided, b_bell, b_guide) = b_with_pulled_bell_and_guide(&fs);
        let part = |p: &std::path::Path| {
            let mut s = p.as_os_str().to_owned();
            s.push(".part");
            std::path::PathBuf::from(s)
        };
        std::fs::write(part(&b_bell), b"AU").unwrap();
        std::fs::write(part(&b_guide), b"O").unwrap();

        Sync::new(&db_b, &fs, "Meditate", b_sounds.path().to_path_buf(), b_guided.path().to_path_buf())
            .sync().unwrap();

        assert_eq!(std::fs::read(&b_bell).unwrap(), b"AUDIO");
        assert_eq!(std::fs::read(&b_guide).unwrap(), b"OGG");
        assert!(!part(&b_bell).exists() && !part(&b_guide).exists());
    }

    #[test]
    fn a_known_file_missing_on_disk_is_downloaded_again() {
        // A delete removes the local audio; if a peer then brings the
        // row back, the audio must come back too.
        let (_, fs) = setup();
        let (db_b, b_sounds, b_guided, b_bell, b_guide) = b_with_pulled_bell_and_guide(&fs);
        let sync_b = Sync::new(&db_b, &fs, "Meditate", b_sounds.path().to_path_buf(), b_guided.path().to_path_buf());
        sync_b.sync().unwrap();
        std::fs::remove_file(&b_bell).unwrap();
        std::fs::remove_file(&b_guide).unwrap();

        sync_b.sync().unwrap();

        assert!(b_bell.exists() && b_guide.exists());
    }

    #[test]
    fn a_pulled_guided_delete_cannot_reach_outside_the_guided_dir() {
        let (db, fs) = setup();
        let root = tempfile::tempdir().unwrap();
        let guided_dir = root.path().join("guided");
        std::fs::create_dir_all(&guided_dir).unwrap();
        std::fs::create_dir_all(root.path().join("outside")).unwrap();
        let victim = root.path().join("outside/talk.ogg");
        std::fs::write(&victim, b"KEEP").unwrap();
        let evil = Event {
            event_uuid: uuid::Uuid::new_v4().to_string(),
            lamport_ts: 1,
            device_id: "peer".into(),
            kind: "guided_file_delete".into(),
            target_id: "../outside/talk".into(),
            payload: "{}".into(),
        };
        fs.put("/Meditate/events/00000000000001__evil.json", &serde_json::to_vec(&[evil]).unwrap()).unwrap();

        Sync::new(&db, &fs, "Meditate", root.path().join("sounds"), guided_dir).pull().unwrap();

        assert!(victim.exists(), "a pulled delete must not escape the guided dir");
    }

    #[test]
    fn a_failed_manifest_read_is_a_sync_error_not_remote_data_lost() {
        // A timeout on compacted.json said "not vouched", which raised
        // the remote-data-lost dialog and its destructive Wipe Local.
        struct ManifestGetFails<'a>(&'a FakeWebDav);
        impl WebDav for ManifestGetFails<'_> {
            fn list_collection(&self, p: &str) -> WebDavResult<Vec<String>> { self.0.list_collection(p) }
            fn get_to(&self, p: &str, max_bytes: u64, out: &mut dyn std::io::Write) -> WebDavResult<std::io::Result<()>> {
                if p.ends_with("compacted.json") {
                    return Err(WebDavError::Network("timed out".into()));
                }
                self.0.get_to(p, max_bytes, out)
            }
            fn put(&self, p: &str, b: &[u8]) -> WebDavResult<()> { self.0.put(p, b) }
            fn mkcol(&self, p: &str) -> WebDavResult<()> { self.0.mkcol(p) }
            fn delete(&self, p: &str) -> WebDavResult<()> { self.0.delete(p) }
            fn move_to(&self, from: &str, to: &str) -> WebDavResult<()> { self.0.move_to(from, to) }
        }
        let (db_a, fs) = setup();
        push_n_batches(&db_a, &fs, COMPACT_THRESHOLD + 1);
        let db_b = Database::open_in_memory().unwrap();
        Sync::new(&db_b, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new())
            .pull().unwrap();
        Sync::new(&db_a, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap();
        assert_eq!(events_listing(&fs).len(), 1, "compaction ran");

        let flaky = ManifestGetFails(&fs);
        let err = Sync::new(&db_b, &flaky, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new())
            .pull().unwrap_err();

        assert_matches!(err, SyncError::WebDav(WebDavError::Network(_)));
    }

    #[test]
    fn a_pull_the_database_rejects_still_lets_local_sessions_upload() {
        // A newer peer can send a value this build's schema rejects
        // (version skew). This device's own sessions must still upload.
        let (db_a, fs) = setup();
        insert_session(&db_a, "2026-10-09T07:00:00", 600);
        let (_, mut ev) = db_a.pending_events().unwrap().remove(0);
        ev.payload = ev.payload.replace("\"timer\"", "\"a_future_mode\"");
        fs.put("/Meditate/events/00000000000001__peer.json", &serde_json::to_vec(&[ev]).unwrap()).unwrap();

        let db_b = Database::open_in_memory().unwrap();
        insert_session(&db_b, "2026-10-09T08:00:00", 600);
        let err = Sync::new(&db_b, &fs, "Meditate", std::path::PathBuf::new(), std::path::PathBuf::new())
            .sync().unwrap_err();

        assert_matches!(err, SyncError::Db(_));
        assert!(db_b.pending_events().unwrap().is_empty(), "B's own session still uploads");
    }

    /// A device whose guided folder can't be created, with a guided
    /// file and its own session waiting.
    fn a_device_that_cant_save_a_pulled_file() -> (Database, FakeWebDav, tempfile::TempDir) {
        let (db, fs, blocked, _) = a_device_with_a_guided_file_to_pull();
        std::fs::write(blocked.path().join("guided"), b"a file, not a folder").unwrap();
        (db, fs, blocked)
    }

    /// A device with its own session waiting, and a peer's guided file
    /// (its uuid last) on the server.
    fn a_device_with_a_guided_file_to_pull() -> (Database, FakeWebDav, tempfile::TempDir, String) {
        let (db_src, fs) = setup();
        let src_dir = tempfile::tempdir().unwrap();
        let guide = uuid::Uuid::new_v4().to_string();
        db_src.insert_guided_file_with_uuid(&guide, "Talk", "/x/t.ogg", 600, false).unwrap();
        std::fs::write(src_dir.path().join(format!("{guide}.ogg")), b"OggS").unwrap();
        Sync::new(&db_src, &fs, "Meditate", src_dir.path().into(), src_dir.path().into()).sync().unwrap();

        let db = Database::open_in_memory().unwrap();
        insert_session(&db, "2026-10-09T08:00:00", 600);
        (db, fs, tempfile::tempdir().unwrap(), guide)
    }

    #[test]
    fn a_pulled_file_that_cant_be_written_names_this_device() {
        let (db, fs, dir, guide) = a_device_with_a_guided_file_to_pull();
        std::fs::create_dir_all(dir.path().join(format!("guided/{guide}.ogg.part"))).unwrap();
        let err = Sync::new(&db, &fs, "Meditate", dir.path().into(), dir.path().join("guided"))
            .sync().unwrap_err();
        assert_matches!(err, SyncError::LocalFile(_));
    }

    #[test]
    fn a_file_that_cant_be_saved_names_this_device_and_still_pushes() {
        let (db, fs, blocked) = a_device_that_cant_save_a_pulled_file();
        let err = Sync::new(&db, &fs, "Meditate", blocked.path().into(), blocked.path().join("guided"))
            .sync().unwrap_err();
        assert_matches!(err, SyncError::LocalFile(_));
        assert!(db.pending_events().unwrap().is_empty(), "this device's session still uploads");
        assert!(db.upload_failures().unwrap().is_empty(), "a folder that can't be made counts against no file");
    }

    #[test]
    fn a_file_that_cant_be_saved_is_named_over_a_failed_upload() {
        let (db, fs, blocked) = a_device_that_cant_save_a_pulled_file();
        let err = Sync::new(&db, &Scripted::puts(|_| Some(WebDavError::from_status(503, None, ""))).on(&fs), "Meditate", blocked.path().into(), blocked.path().join("guided"))
            .sync().unwrap_err();
        assert_matches!(err, SyncError::LocalFile(_));
    }
}
