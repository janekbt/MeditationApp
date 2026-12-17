# Architecture

Three crates in one Cargo workspace: a portable logic core, a GTK
shell for Linux and a Slint shell for Android. The split is
structural, not a convention. Rules, commands and the crate map are
in `AGENTS.md`; the reasons behind the standing rules are in
`DECISIONS.md`.

## The crates

- **`meditate-core`** (`meditate-core/`): pure Rust, no GTK imports.
  Session state machine, breath patterns, bell scheduling, stats,
  event-sourced SQLite persistence, WebDAV sync. Its `Cargo.toml`
  does not depend on `gtk4` or `libadwaita`, so an accidental import
  won't compile. This keeps core testable without a display server
  and shared by both shells. Module map: `meditate-core/README.md`.
- **`meditate`** (`meditate-gtk/`): the Linux shell, GTK4 +
  libadwaita. Widgets, gettext strings, `gtk::MediaFile` playback,
  a GStreamer pipeline for guided-file import and duration probing,
  feedbackd haptics over D-Bus, the GLib main loop. It uses core's
  `Database` and `DbError` directly; `meditate-gtk/src/db/` adds only
  `open` (which seeds the bundled bells from GResource) and a session
  row type with i64-unix times and a `note` field. The unix/ISO
  conversion itself lives in core.
- **`meditate-android`** (`meditate-android/`): the Android shell,
  Slint + Material 3 on the same core. `src/app.rs` holds the
  testable logic, `src/ui.rs` the Android-only glue (callbacks and
  the 200 ms tick loop). The UI is `ui/main.slint` with the vendored
  Material components in `material-1.0/`; platform verbs are Kotlin
  (`kotlin/`); `android/` is a hand-maintained Gradle project
  (minSdk 26, target 34, arm64 by default, see BUILDING.md). It is
  published on F-Droid as a reproducible build, so its build
  environment is frozen (see `AGENTS.md`).

GTK translations are in `meditate-gtk/po/*.po`, Android ones in
`meditate-android/lang/<lang>/LC_MESSAGES/meditate-android.po`
(bundled into the binary by Slint at build time). Text that core
hands to a shell is a typed key; see "Typed-key i18n" below.

## Persistence model

Sync works on an event log, not on the database file. Uploading the
`.db` file would be whole-file last-write-wins: when two devices edit
offline, one device's changes are lost. Instead every change is one
self-contained event, and merging events is well defined. Conflicts
are resolved automatically by the rules in `EVENTS.md` ("Conflict
resolution"). There is deliberately no merge UI.

State lives in one SQLite DB owned by core. Every mutation appends a
row to the `events` table:

- `event_uuid`: random v4, the idempotency key
- `lamport_ts`: local Lamport clock at emission time
- `device_id`: this device's stable v4 uuid (assigned on first
  open, stored in the one-row `device` table, which a trigger keeps
  at one row; two rows an older build left become one at open)
- `kind`: string discriminant (`session_insert`, `label_rename`,
  and so on; full catalogue in `EVENTS.md`)
- `target_id`: the affected row's cross-device identity (uuid for
  most entities, the setting key for `setting_changed`, the phase
  name for `box_breath_phase_update`)
- `payload`: JSON with the row's user-meaningful fields

The cache tables (`sessions`, `labels`, `presets`, `bell_sounds`,
`interval_bells`, `vibration_patterns`, `guided_files`,
`box_breath_phases`, `settings`) are a **pure function of the event
log**. Each row is rebuilt from all events with its `target_id`
(`rebuild::<R>` for the uuid-keyed rows, `recompute_*` for the rest): the newest event by `(lamport_ts, device_id)` wins,
and a delete wins a tie with a mutate, so insert and delete arriving
out of order still end deleted. A peer can drop the cache and
rebuild it from the log at any time.

Every write runs in `Database::tx()`: the outermost is an IMMEDIATE
transaction (it waits for the sync connection's lock), one started
inside it a savepoint, so several writes (a preset apply, a Box Breath
pattern, a label merge) land as one or not at all. A write rolled back
records no event, and the local-change signal that starts a sync is
counted only when the outermost write commits. A write that would
change nothing takes no lock: `Database::write_if` looks first in one
read snapshot, and only a change opens the write, where it looks again
so a sync's write in between is seen. Settings, every synced row's
edit and delete, the moves, the seeds, crash recovery and a preset
apply (the preset against the stored setup) go through it.
The five uuid-keyed tables with a name or none (guided files, presets,
interval bells, vibration patterns, bell sounds) share one find,
insert, edit and delete through the `SyncedRow` trait
(`db/synced_row.rs`).
Reads that must agree run in `Database::snapshot`, one read
transaction: the Stats page (`insights::stats_page_from_db`) reads the
day totals once and the rest in the same snapshot, so a sync's commit
lands in all of its figures or in none.

One table is not a cache and writes no events: `local_guided_files`,
the Guided Local Folder's files (length, star, play count, and
`star_key`, a starred file's place in Starred Files from the same
text order key as the synced `created_iso`, `db/order_key.rs`, and
`doc_id`, the Android document a walk found it as, which a length read
and a play open directly; NULL on Linux) on this device only, with the chosen folder in the local-only `sync_state`
under `local_guided_folder` (and `local_guided_refresh_open`, the
folder whose refresh didn't end: set when a folder is chosen and
before each walk, cleared once a walk reached the folder and every
length it read is stored; at start a set mark, or none at all from
the last release, walks the folder once). Wipe Local keeps both, and no row is
ever deleted, so a file that goes away for a while keeps its star
and plays.

Device-local tables that never sync: `device`, `sync_state` (account,
cursors, cache version, the mode and Guided file open last), the `known_remote_*` trackers and
`session_in_progress` (see "Crash resilience"). The diagnostics log
is a plain file (`<data>/diagnostics.log`) and does not sync either.

`Database::open` applies the schema, turns on WAL, and sets a 1 s
busy timeout; the sync worker opens with `Database::open_for_sync`,
the same open with an 8 s timeout, so it waits out an app write.
Both apps start through `startup::open_for_app`: open, seed each
bundled set on its own (the bells at the paths the app gives), save a
session a crash left, delete leftover files, in that order. What fails
without stopping comes back as a `StartupNotice` the app shows; a
failed seed is tried again at the next start. Android opens once per
process. After the window shows, each app runs `startup::integrity_ok`
(`PRAGMA quick_check` on its own read-only connection) beside it;
damage opens a dialog that offers the export.
A `Database` wraps a single connection and is not thread-safe.

## Sync

`meditate-core::sync` talks to a folder `Meditate/` on the user's
own WebDAV server (for example Nextcloud). It is eventually
consistent for one person with several devices: not real-time and
not multi-user.

- **Order.** A pass pulls first, then pushes. Exception: when the
  pull fails because this build can't apply a batch or can't save a
  file here (`SyncError::Db`, `InvalidEvent` or `LocalFile`), the
  pass still pushes and returns the pull's error, the push's only
  going to the log, so local sessions keep uploading
  (`sync/orchestrator.rs`, `Sync::sync`). An audio download
  that fails without parking its file (a server error, a lost
  connection) doesn't stop the pull either: it rides out in
  `PullStats::failed_download`, the push runs, and the sync fails
  with it unless the push failed (that error wins).
- **Event batches.** Each push writes one file
  `events/<min_lamport:014>__<batch_uuid>.json` holding a JSON array
  of events. Pull lists `events/`, skips batches recorded in
  `known_remote_files` and replays the rest, in one write with their
  records. Events dedup by `event_uuid`; a pulled event is stored as
  synced, so only this device's own events go up (an event of a new
  batch already here counts as on the server too). A `target_id` with
  path traversal is rejected before dispatch. One sync lists
  `events/` once: the push creates the folders only when that listing
  found none, and compaction reuses it.
- **Audio files.** Custom bell sounds go to `sounds/<uuid>.<ext>`
  and guided files to `guided/<uuid>.ogg`, each its own file,
  tracked in `known_remote_sounds` and `known_remote_guided_files`.
  The rows themselves travel as events. Both ways stream: an upload
  is sent from the open file (`WebDav::put_file`), a download is
  written into `<name>.part` as it arrives (`WebDav::get_to`, cut off
  past the cap of its kind) and renamed once whole
  (`data_io::write_atomically`, which the CSV export and the log trim
  use too). A file whose upload or download failed has one row in
  `upload_failures` (local), owned by `sync/uploads.rs`: a lasting
  refusal, a file over the cap or one this device can't open parks it
  at once, any other server answer when it fails in a second sync;
  recording a failure drops the file from its known tracker. The
  status lists the parked files and Sync Now releases them.
- **Errors and retries.** `WebDavError::from_status` is the one map
  from an HTTP answer to an error (test doubles use it too), and
  `SyncFailureKey::from(&WebDavError)` the one map to the reason the
  status and the connection test name. A 429 is waited out inside
  `HttpWebDav::send` for every verb but DELETE; a network failure
  re-runs the pass after 5 s and 10 s in `sync::runner`. Nothing else
  retries. One sync is one coordinator drain: its passes and retries
  share `sync_state.sync_no`, which is what "a second sync" counts.
  The last failure is two `sync_state` keys (`sync/settings.rs`,
  `LastFailure`): the English text for the log and its kind, written
  together; the status reads them with the account in one query.
- **Account and recovery.** `tracked_account` names the account the
  trackers belong to, compared without trailing slashes and with the
  scheme and host in any case. A different account and "Push My Data"
  reset the trackers in one write (`Database::reset_remote_trackers`):
  forget the known batches and files, flag every event for upload and
  drop the failed-upload rows.
- **Atomic upload.** Every PUT goes to `<path>.tmp` and is then
  MOVEd to its name, so a partial body never sits under a real name.
- **Compaction.** Once more than 50 batch files this device has
  already pulled or pushed sit in `events/` (this sync's listing plus
  its own upload), the device first
  deletes the ones `compacted.json` already lists; when the others
  still pass 50, it writes one consolidated batch (its full
  post-pull log), records their uuids in `compacted.json` and
  deletes them. Deleting stops at the first 429. A peer whose known batches all vanished checks
  that manifest to tell compaction apart from a wiped remote. An
  empty `events/` still raises the recovery dialog.
- **Plaintext.** Batches are plain JSON on the user's own server.
  Encryption is deliberately deferred. Adding it changes the wire
  format, so it needs a migration (`DECISIONS.md` rule 3).
- **Who runs it.** `sync::runner` is the one pass both apps run. It
  runs on a worker thread with its own DB connection, so a long sync
  never holds the UI's connection. Every committed local write that
  recorded an event bumps a `LocalChanges` counter
  (`db/local_changes.rs`) and adds the screens it touches to
  `Database::take_committed` (`Refresh::of`, as for a sync). Android
  polls a `LocalChangeWatch` each tick; GTK's `with_db` takes what the
  write committed and, when anything, starts a sync, marks Log and
  Stats stale and queues the starred-preset rebuild. A write that
  records no event (an unchanged value, a failed write) starts no
  sync. `sync::coordinator` keeps at most one pass in flight and
  collapses a burst of triggers into one follow-up.
- **What the screens re-read.** A pass records which screens its
  pulled events and downloaded files change (`db::Refresh`: Log,
  Stats, Setup, guided list, label lists; `Refresh::of` maps each
  kind), also when it fails after applying them; a pass that fails
  before applying anything records nothing. `run_attempt` hands it to
  the app after each try, before a retry's wait. GTK's `data_changed` marks Log or Stats stale
  and re-reads only the shown page; Android's `refresh_after_pull`
  re-reads the named screens once each.

## Migrations

The rule (`AGENTS.md` hard rules, `DECISIONS.md` rule 3): a change
older data can't be read under ships a migration in the same commit,
tested against a database written by the last release. Prefer
additive changes. A fresh DB only exercises first-time init, not
the upgrade path.

The mechanisms in `db/schema.rs`:

- **`SCHEMA_VERSION`** is stamped into `PRAGMA user_version` on open
  when it differs (the stamp takes the write lock).
  A DB with a higher version is refused (`DbError::SchemaVersionTooNew`),
  because a downgrade could silently drop data it doesn't know.
  Bump it only for changes an older build cannot read.
- **`ADDED_COLUMNS`**: additive, defaulted columns.
  `add_missing_columns` adds them on open, to older and fresh
  databases alike (they are not in `CREATE TABLE`).
  `SCHEMA_VERSION` stays put, so the previous release can still open
  the DB.
- **Start-up rebuild** (`rebuild_events_from_older_builds`): the
  `sync_state` key `last_applied_event_id` holds the highest event id
  this build applied; `emit_event` and `replay_events` move it. On
  open, the targets of every event above it are rebuilt from the log:
  those an older build appended and stored without the fields it
  didn't know (a session's file name, a bell's seconds). With no
  marker (a database from before it), one past the last event, or an
  old cache version, everything is rebuilt once (about 0.6 s for 10k
  sessions on the laptop).
- **`CACHE_SCHEMA_VERSION`**: bump it when `apply_event_record_only`
  learns a new event kind or changes the columns a kind fills. On
  open, a lower stored value rebuilds every target once. Unknown kinds are
  recorded but not applied until then.
- **A table rebuilt** (`drop_unique_names`): labels, presets, guided
  files and vibration patterns lost UNIQUE on `name` (2b, 2026-12). On
  open, before `schema()`, a table that still has it is rebuilt with
  foreign keys off (dropping `labels` would otherwise clear every
  session's label), keeping ids, and each row loses its own
  "(conflict-…)" suffix. The previous release still opens the file.
- **Additive schema objects** (an index, a trigger such as
  `labels_link_sessions`, which links sessions to a label row when it
  is made) are `IF NOT EXISTS` in `schema()` and run on every open; an index they
  replace goes with `DROP INDEX IF EXISTS` (the previous release
  creates its own again when it opens the file).
- **Upgrade tests** start from a frozen schema of an earlier release
  in `db/fixtures/` (`schema_v26_8_5.sql` in `db/mod.rs`,
  `schema_v26_10_1.sql` through `test_helpers::release_v26_10_1_database`,
  `schema_v26_11_1.sql` through `release_v26_11_1_database`);
  add the last release's schema when a change needs it.

## Decisions in core, mechanisms in shell

New behaviour goes into `meditate-core` by default. Rule and reasons:
`DECISIONS.md` rule 1. Decisions reach a shell as a
`session::Effect`, a typed return value or a core function. The
shell only does the platform mechanism.

## Session, SessionSettings, Effect

Three types in `meditate-core/src/session/` carry one meditation
session from Start to Save or Discard:

```
SessionShape + DB  ->  SessionSettings  ->  Session  ->  Effect
 (user's setup)          (frozen plan)    (decisions)   (output)
```

The shell calls `SessionSettings::start_from_db(db, mode, guided)`:
core builds the shape from what is stored (`SessionShape::from_db`: the
mode's Stopwatch switch, length and breath pattern; Guided's from its
`GuidedChoice`: the file's length and the Duration set for it, never
below), `None` when there is nothing to count down, then reads the
rest (`SessionSettings::from_db`). The shell starts a `Session`, then calls
`tick(now)` on a repeating timer (1 s on GTK, 200 ms for GTK Box Breath and on Android) and
dispatches the effects that come back.

### SessionSettings: the frozen plan

Everything a session needs, captured when the user presses Start and
unchanged for the session's lifetime. Changing something in the Setup
view mid-session affects only the next session.

Fields: `shape` (one of `TimerCountdown`, `TimerStopwatch`,
`BoxBreathCountdown`, `BoxBreathStopwatch`,
`Guided { duration_secs, track_secs, stopwatch }`, carrying the target and
breath pattern), `prep_secs`, the interval-bell schedule `bells` with
its `bell_rng_seed`, the per-mode `signal_mode_override`,
`starting_bell`, `end_bell` and `box_breath_cues`.

The shell hands over only the mode (and the Guided choice); the
Setup page is display only, so nothing on it decides what starts. Both
shells call `start_from_db` exactly once (tests in each shell enforce
that). A failed read is an error, and the shell starts nothing and says
so. The Setup page itself loads through `preset_config::SetupValues::from_db`
in both apps; a failed load says "Settings can't be read" and keeps what
the page shows. It is plain data:
clonable, with no Database, clock or shell reference.

### Session: the in-flight state machine

Exists from Start until Save or Discard on the running page. It owns a `SessionPhase`
(Prep, Running, Overtime, Stopped with the length to save), a
pause-aware `Stopwatch` phase clock (a pause lives only there), the bell schedule with its fired state, and for Box Breath
the current breath phase.

Each `tick(now)` moves the machine forward and returns a
`Vec<Effect>`. The shell never asks "is it time for a bell?"; it
hands over `now` and reads the answers. Session never reads a clock,
plays audio, vibrates, draws or touches the database. The same
inputs always give the same effects, so a 40-minute session can be
driven through every boundary in a test in microseconds.

Public surface: `Session::start(settings, now)` (returns the session
plus its start effects, so a starting bell can't be lost), `tick`,
`pause` / `resume`, the terminators `stop`,
`finish_overtime` and `add_overtime_and_finish`, `enter_overtime`
(a guided track ended on its own), `ui_state()`, `end_buttons()`
(which buttons the running page shows, and whether the note field
is shown; there is no separate Done page, and `EndButtons::ENDED` is
what a stopped but unsaved session shows), `display_secs(now)` (the
time; once ended, the length saved), `overtime(now)` (the Add
button) and `toggle_action()` (the play key). The apps redraw from
these after every call; effects only carry what can't be read back.
A pause lives in the session's clock, never in its phase.

A countdown's end (Timer, Guided Duration, or the track's end when the
Duration is the file's length, Box Breath target) skips every bell due by the planned length, emits
`Completed` and the end bell, and then goes to overtime, or ends at
the planned length: Box Breath always, the others with
`SessionSettings::auto_finish` on.

### Effect: the output instruction set

Each variant is one thing the shell should do this tick. All in
`session/effect.rs`:

- `StopGuidedAudio`: Guided reached its planned length; stop the
  track now, before the end bell. Emitted first at the end.
- `Completed { planned_secs }`: the session reached its planned end
  by itself; "Meditation complete" while the app is not in front.
- `Fire { channel, phase, cue }`: ring a bell or a Box Breath phase
  cue. `channel` is the slot it plays on (Starting, End, or Interval
  for interval and fixed bells and phase cues, which stack); `phase`
  is set for a phase cue, with the phase's length, the length the
  shell makes a bundled breath sound at (`breath_sound::made`: made
  once per style and length into the app's cache, which keeps one
  file per direction);
  `cue` is a `BellCue` whose `signal_mode` is
  already the effective mode (see below), so the shell dispatches with
  no extra gating. `FireChannel::log_tag(phase)` names it in the log.
- `Ended { duration_secs, save_now }`: the session is over (any
  path); `duration_secs` is what the saved row records. `save_now`
  is Auto-Finish: save at once (with the note) and offer Undo; the
  end bell follows in the same list and is not cut.
- `StopActiveSignals`: cut any bell or vibration in flight. Emitted
  on Pause, Stop, Finish and Add.

A bell the mode's signal setting mutes never rings: `Session` drops
it at the start, so it shows no bead and the counter doesn't count
it. After a time jump only the latest due fixed bell rings, as a
repeating bell rings once. Whether a Timer bell can ring at all (its
signal and the Timer's length) is `bells::RingLimits`, which the Bells
count, the Manage Bells switches and the preset subtitle share.

**Signal mode has two levels.** Each bell and cue has its own
`signal_mode` (Sound, Vibration or Both; stored default Sound). Each
mode has a "what plays" override on the Setup view (default Both).
`bells::effective_signal_mode` ANDs the two per channel, and Session puts
the result into the Fire effect. The override defaults to Both
because it is a cap: Both means "no extra cap", so each bell's own
choice decides. On a device without a vibration motor the stored
value is never rewritten. Vibration is just skipped at dispatch, and
the shell shows a note under the row saying what still plays
(`bells::no_vibration_note`).

Effects are typed values, not side effects, so tests assert on the
exact stream, and the shells are pure routers: if the Android shell
shouldn't have to think about something, it belongs in core.

## Typed-key i18n

Core never calls `gettext`. Helpers that produce user-visible text
return a typed `*Key` enum (or a struct of them), and each shell maps
every variant to its own catalogue: GTK via gettext, Android via its
Slint `.po` files. Rule and reasons: `DECISIONS.md` rule 2.

## Testing

Strict TDD and the test commands: see `AGENTS.md`. New core logic
lands with tests for the happy path, every state-machine back-edge
and the boundaries (zero, empty, max, mid-cycle).

## Lifecycle and timing rules

Both shells run on phones, where the OS suspends the device or kills
the process.

### 1. Crash resilience

A running session must survive a crash, an OOM kill or a dead
battery. The shell snapshots it into the device-local
`session_in_progress` row (start time, accumulated seconds, mode,
label and the guided file, its title in the `mode_payload` JSON) at start and then about once a minute. The row is
outside the event log, so sync sees nothing while a session runs. On
the next launch core's `finalize_session_in_progress` saves what was
done as an ordinary session and clears the row. When that save fails,
the row stays and the app says so; the next launch tries again, and a
new session's first snapshot saves the kept row first instead of
overwriting it. The row's start text is the session's identity: each
app makes it once at Start and uses it for every snapshot, Save and
Discard, so a time zone change mid-session can't make the same
session look like a kept one. Both apps build the snapshot and the
saved session from core's `session::Started`, fixed at Start. A write
or clear that fails is kept by core's `session::BackupRetry` and tried
again every 5 s, clears first, without a message; Save drops a kept
write, and the database writes no snapshot for a session already
saved (DECISIONS.md 7).

No `std::time::Instant` in any persisted state: it means nothing
after a restart. Persist a wall-clock start and an accumulated
`Duration` instead.

### 2. Timing takes `now` as input, not from a clock

Core functions that answer "where are we in time", such as
`BreathPattern::phase_at(elapsed)`, `Stopwatch::elapsed(now)` and
`Session::tick(now)`, take the time as a parameter and never read a
clock themselves.

The shells own the clock, and both read
`meditate_core::time::boot_time_now()`, a wrapper around
`clock_gettime(CLOCK_BOOTTIME)`. `std::time::Instant` is
CLOCK_MONOTONIC on Linux and on Android and stops during suspend, so
never use it for session time (`DECISIONS.md` rule 6). The shell
passes `now` on each tick; the pause-aware `Stopwatch` in core turns
it into elapsed time.

## Module layout

The full module map is in `meditate-core/README.md`. The three
subtrees that hold the architecture:

```
meditate-core/src/
├── db/              SQLite, event log, row rebuilds
│   ├── mod.rs                 Database, open/init, cache-upgrade walk
│   ├── schema.rs              SCHEMA, SCHEMA_VERSION, CACHE_SCHEMA_VERSION, ADDED_COLUMNS
│   ├── fixtures/              last release's schema for upgrade tests
│   ├── error.rs               DbError, target_id validator
│   ├── events.rs              event log, replay_events, start-up rebuild, winning_mutate
│   ├── device.rs              device_id, Lamport clock, observe_remote
│   ├── uuids.rs               seven typed entity UUID newtypes
│   ├── local_changes.rs       local-change counter + LocalChangeWatch
│   ├── session_in_progress.rs crash-safe running-session snapshot
│   ├── sessions.rs            sessions CRUD, stats queries, recompute
│   ├── synced_row.rs          the shared find, insert, edit, delete and rebuild of the uuid-keyed rows
│   ├── labels.rs              labels CRUD, sync edge cases
│   ├── presets.rs             presets, from_payload
│   ├── bell_sounds.rs, interval_bells.rs, vibration_patterns.rs,
│   ├── guided_files.rs        per-entity CRUD + from_payload
│   ├── box_breath_phases.rs   Box Breath phases, recompute
│   ├── settings.rs            key/value settings, recompute
│   ├── sync_state.rs          device-local sync KV
│   ├── known_remote.rs        batch files, sounds, guided files seen on the remote
│   ├── upload_failures.rs     SQL of failed audio uploads (sync/uploads.rs)
│   ├── seeds.rs               bundled-row seeders
│   └── test_helpers.rs        #[cfg(test)] helpers
├── sync/            WebDAV push/pull
│   ├── mod.rs                 REMOTE_BASE_PATH, re-exports
│   ├── orchestrator.rs        pull/push/compaction, audio files
│   ├── runner.rs              one sync pass, shared by both apps
│   ├── webdav.rs              HTTP layer (ureq + roxmltree)
│   ├── coordinator.rs         one pass in flight, bursts collapse
│   ├── uploads.rs             failed audio uploads, the sync number
│   ├── settings.rs            persisted account + sync status
│   ├── credentials.rs         credential validation, connection test
│   ├── indicator.rs           sync-indicator state
│   └── fake.rs                in-memory WebDav for tests
└── session/         the session state machine
    ├── mod.rs                 Session, SessionPhase, UiState
    ├── effect.rs              Effect, FireChannel
    └── settings.rs            SessionShape, SessionSettings::start_from_db / from_db
```

`meditate-gtk/src/` is GTK glue only: widget bindings, file choosers,
`gtk::MediaFile` playback, the GStreamer import and probe pipeline,
feedbackd haptics, gettext lookups.

`meditate-android/src/` is glue only too. Android-specific patterns
worth knowing before reading it:

- **One path for every session transition.** `AppState` (`app.rs`)
  keeps the running page's session, live or ended until Save or
  Discard as on Linux, together with what Start fixed (`Started`:
  start time, guided file, title, Local Folder row). Its transitions
  return core's effects; `apply` in `ui.rs` runs each one and carries
  out what follows (effects, the notice, the service and wake lock
  across a start, pause or end, the recovery snapshot, Auto-Finish's
  save, the redraw), like GTK's `react`. Save writes the row from
  `Started::record`, never from the Guided tab's selection.

- **One JNI path, both ways.** Every Kotlin method Rust calls is one
  entry (class, name, signature) in `kotlin.rs`; `jni_call::call`
  loads the class once through the activity's class loader (a native
  thread only sees the system one), builds the arguments and logs a
  failure, and a test checks each entry against its `@JvmStatic fun`.
  One Rust module per Kotlin object (`audio.rs`, `haptics.rs`,
  `keychain.rs`, …), each call one line. Decisions Kotlin needs while
  it runs (a bell's stream step, the Void-Controls gestures) are Rust
  functions (`alarm_volume.rs`, `void_controls.rs`) tested on the host;
  `jni_call::register_natives` registers them for Kotlin's `external
  fun`s at startup, since NativeActivity loads the library with
  `dlopen`. Notification texts come translated from Rust too.
- **Drop-file + tick-poll.** `NativeActivity` never forwards
  `onActivityResult` or `onNewIntent` to native code. So whatever a
  Kotlin activity or receiver produces (SAF picks, transcode results,
  widget deep links, audio end or focus loss) is written to a small
  file under the app's internal `meditate/` folder and picked up once
  by the 200 ms tick loop.
- **Foreground service + wake lock.** `MeditateSessionService`
  (mediaPlayback foreground service, MediaSession, partial wake lock)
  keeps the process alive and the CPU awake for the session, so bells
  ring on time under Doze. The Rust tick loop stays the only timer that
  moves the session; the bell ring has its own one-shot timer that only
  redraws it, set to core's next pixel (`look_at_ring`) when that comes
  before the next tick, in front only. The Linux app wakes its ring the
  same way, with a GLib timeout instead of the frame clock, for pixels
  due before its quarter-second look, while the page shows.
  The Linux app does the same with a GTK suspend inhibit (plus an
  idle inhibit with "Keep screen awake"). On both, a pause releases
  the lock and the screen-on hold, and resume takes them back.
- **Legacy back, on purpose.** Back arrives as `Key.Back`, caught by
  the root `FocusScope` in `main.slint` and routed to the
  `back-pressed` callback (`ui.rs`, `on_back_pressed`). The manifest
  does not set `enableOnBackInvokedCallback`: with it, Android hands
  back to the predictive-back callback instead of a key event, and
  this path would stop working.
- **Vibration without amplitude control.** Some phones (the
  Fairphone 5, for example) can only switch the motor on or off. When
  `haptics::has_amplitude_control` is false, the pattern editor
  offers only the Bar style and snaps points to on/off
  (`vibration::binarize`). Amplitude is not emulated.
- **Guided import format.** Android converts imports to Opus in Ogg,
  because MediaCodec can't encode Vorbis, and conversion needs
  Android 10 (API 29) or later. GTK converts to Ogg/Vorbis. Both apps
  play both, so synced files work either way.
- **Colours.** The Material palette comes from the picked accent
  (`theme.rs`): Blue is the shipped scheme, the other fixed accents
  are Material's tonal-spot scheme from their seed (crate
  `material-colors`), and System (Android 14+) reads the phone's own
  roles. The layout uses Material roles only (guarded by
  `the_layout_uses_only_material_roles`). The home-screen widget takes
  the system colours on Android 12+ (`res/values-v31`).

Reading order for a new contributor: `lib.rs` → `session/` →
`db/events.rs` → `sync/orchestrator.rs`.

## What is not tested

GTK widgets, signal wiring, dialogs, cairo drawing, GStreamer
pipelines, feedbackd calls and glib-dependent locale rendering; on
Android the Slint UI, Kotlin services, audio and vibration. These are
tested by hand on devices (a Linux laptop or Librem 5, an Android
phone). Android logic that admits a unit test lives in
`meditate-android/src/app.rs`.

TDD applies to **everything in `meditate-core`**, including sync,
which is tested against `FakeWebDav` (`sync/fake.rs`).

## See also

- `EVENTS.md`: per-kind JSON payloads and conflict rules; the
  wire-format spec for any peer.
- `ENTITIES.md`: how to add a new synced kind of item.
- `DECISIONS.md`: the standing design rules and why.
- Vibration pipeline: `meditate-core/src/vibration.rs` (pattern math,
  envelopes, the motor profile per device) and
  `meditate-gtk/src/vibration.rs` (feedbackd playback; picks the Librem 5
  profile from `/sys/devices/soc0/machine`).
