# Event catalogue

Wire-format spec for the events that flow between MeditationApp
peers over WebDAV sync. Authoritative reference for any peer not
built on meditate-core (a future iOS port, third-party
import/export tools).

For the higher-level model (event-sourced cache, recompute_*
materialisation, migration policy) see `ARCHITECTURE.md`.

## Envelope

Every event, serialised to JSON, has the same outer shape:

```json
{
  "event_uuid": "550e8400-e29b-41d4-a716-446655440000",
  "lamport_ts": 137,
  "device_id":  "00000000-0000-4000-8000-aaaaaaaaaaaa",
  "kind":       "session_insert",
  "target_id":  "550e8400-e29b-41d4-a716-446655440001",
  "payload":    "{\"uuid\":\"550e8400-…\",\"start_iso\":\"…\",…}"
}
```

| Field        | Type                  | Notes                                                                                                      |
| ------------ | --------------------- | ---------------------------------------------------------------------------------------------------------- |
| `event_uuid` | string (v4 uuid)      | Idempotency key. Receiving the same `event_uuid` twice is a no-op on the cache (the events table dedups).  |
| `lamport_ts` | int64                 | Local Lamport clock at the authoring device when the event was emitted. Used for last-write-wins.          |
| `device_id`  | string (v4 uuid)      | Stable identity of the authoring device. Used as tiebreaker for events emitted with the same `lamport_ts`. |
| `kind`       | string discriminant   | One of the kinds catalogued below. Unknown kinds MUST be recorded but not dispatched (forward-compat).     |
| `target_id`  | string                | Cross-device identity of the affected entity. UUID for most; setting key for `setting_changed`; phase name for `box_breath_phase_update`. Denormalised onto the row so replay queries don't have to parse the JSON payload. |
| `payload`    | string (JSON)         | JSON-encoded event body. See per-kind shapes below. The envelope carries the payload as a string (JSON-in-JSON), so SQLite stores it without a JSON-aware projection. |

## Conflict resolution

For each `target_id`, the cache row rebuilt from the log (`rebuild::<R>`
or `recompute_<entity>`)
is determined by:

1. **Tombstone wins on tie or precedence.** If a `<entity>_delete`
   event exists with `lamport_ts ≥ max(lamport_ts)` of all
   `<entity>_insert / _update / _rename` events for the same
   `target_id`, the row is absent.
2. **Otherwise the latest mutate event wins.** Ordering is by
   `(lamport_ts DESC, device_id DESC)`. The lex-larger `device_id`
   wins on ties, the same on every peer, so two devices applying
   the same event set converge on the same outcome.

All fields in the winning mutate's payload are written into the
cache row. There are no per-field-LWW merges; the payload is taken
whole. Exceptions: references are resolved to local ids; a missing field
takes the entity's default (listed per kind below).

A delete is not final. An Undo re-emits `_insert` for the same uuid
with a higher `lamport_ts`, and the row returns with its original
timestamps (`restore_preset`, `restore_guided_file`,
`restore_vibration_pattern`).

`setting_changed` and `box_breath_phase_update` have no tombstone:
the latest event wins.

### Name collisions

Labels, presets, guided files, vibration patterns and bell sounds are
named. A name typed on this device is refused when another item of the
kind holds it, ignoring case (`Duplicate*` errors). Names from a peer
are stored as they are: two devices that each created "Walking" before
they synced both keep two labels "Walking". Nothing is renamed.

Labels raise a merge / keep-both prompt for such a pair
(`list_label_conflicts`, `merge_labels`): the label with the larger
uuid is the duplicate, merged into the one with the smallest uuid of
that name, the same on every device. Keep Both is remembered per
device by the duplicate's uuid.

Releases up to 26.11.x renamed one row of a pair to
`<name> (conflict-<first 8 chars of its uuid>)` in their own cache,
without an event, and later edits of that row sent the suffixed name
in their payloads. This build drops a row's own suffix whenever it
rebuilds the row (`plain_name`), when it restores a backup, and once
in the upgrade for rows with no events.

## Forward compatibility

A peer MUST record events it does not understand. When a future
build adds dispatch for the new kind, it bumps `CACHE_SCHEMA_VERSION`
(`meditate-core/src/db/schema.rs`). `Database::init` sees the stored
value is lower, replays the whole event log and so picks up the
newly-understood kinds.

The recorded row keeps its `event_uuid`, so the future build's
re-pull is also idempotent.

## target_id validation

A receiving peer rejects any event whose `target_id` contains a
path separator (`/`, `\`), a null byte, or is empty. For
`box_breath_phase_update`, `target_id` must be one of `in`,
`holdin`, `out`, `holdout`. Rejected events are still recorded
(forwards-compat), but skip dispatch. This prevents a peer from
shipping a `bell_sound_insert` with
`target_id = "../../../etc/passwd"` and getting the puller to
write attacker-chosen bytes outside the sounds dir.

An event whose `lamport_ts` is negative or above i64::MAX/2 is not
even recorded.

## Atomicity on the wire

Each push uploads one file
`Meditate/events/<min_lamport, 14-digit zero-padded>__<batch_uuid>.json`
holding a JSON array of events. The upload goes to `.tmp` and is
MOVEd to the final name, so a partial body can't appear at the
final path. A file whose name doesn't split into exactly two parts
on `__` is skipped. The puller records the `batch_uuid` in
`known_remote_files` only after a successful replay, so the same
file is never replayed twice on the same peer.

Compaction: past 50 known batches, a device uploads its full log as
one batch, adds the swallowed batch_uuids to `Meditate/compacted.json`,
then deletes those batches. The event log itself is never pruned.

Audio files go to `Meditate/sounds/<uuid>.<ext>` and
`Meditate/guided/<uuid>.ogg`.

---

# Kind catalogue

Seven insert/update/delete families plus two update-only kinds
(`setting_changed`, `box_breath_phase_update`). `EventKind::entity()`
maps each kind to its table and `recompute_for` dispatches to it
(`meditate-core/src/db/events.rs`); `replay_events` and the start-up
rebuild call both.

## Sessions

Recompute: `recompute_session`. `target_id` is the session uuid.

### `session_insert` / `session_update`

Same payload shape for both. `session_update` overrides every
field with the new value. There is no "patch" semantics.

```json
{
  "uuid":             "550e8400-e29b-41d4-a716-446655440001",
  "start_iso":        "2026-05-13T07:30:00",
  "duration_secs":    1500,
  "label_uuid":       "550e8400-e29b-41d4-a716-446655440002",
  "notes":            "Morning sit before standup",
  "mode":             "timer",
  "guided_file_uuid": null,
  "guided_file_name": null
}
```

- `start_iso`: local wall-clock at session start (note: local, not
  UTC; the shell that authored it stamped its local zone).
- `duration_secs`: non-negative `u32` cast to JSON number.
- `label_uuid`: uuid of the label row, or `null`. Resolved to a
  local `label_id` at apply time via the `labels` cache; if the
  label hasn't arrived yet the session materialises with
  `label_id = NULL` and gets re-linked when its `label_insert`
  later arrives (the `labels_link_sessions` trigger links them when the
  label row is made). A writer
  whose label is gone locally saves the session with `null`
  instead of failing (`session_label`).
- `notes`: string or `null`. Writers send `null` for an empty or
  whitespace-only note.
- `mode`: one of `timer`, `box_breath`, `guided` (missing means
  `timer`). Any other value fails the CHECK constraint; see
  [Version skew](#version-skew).
- `guided_file_uuid`: uuid of the guided file row when
  `mode == "guided"`, else `null`. Carried in the payload so
  per-file stats stay consistent across devices. Also `null` for a
  guided file played without importing it. Once a file is deleted,
  its name for the Log comes from the last `guided_file_insert` /
  `_update` event that carried `name`.
- `guided_file_name`: title of the file a guided session played, as
  the Guided page showed it (library, Local Folder or Open File), else
  `null`. The Log shows the library name when `guided_file_uuid`
  resolves, otherwise this. Optional: older writers omit it.
  The one exception to full overwrite: when the winning event has no
  `guided_file_name` key (a release before file names), the newest
  event of the session that has the key supplies it, so an older
  peer's edit doesn't erase it. A `null` clears the name (26.11.0 and
  26.11.1 read it as missing and keep their old name).

### `session_delete`

Tombstone. Payload carries the uuid for replay correctness:

```json
{ "uuid": "550e8400-e29b-41d4-a716-446655440001" }
```

## Labels

Recompute: `rebuild::<Label>` (`Label::from_payload`); a row that is made, also back after a delete, links the sessions whose newest event names it (the `labels_link_sessions` trigger in `schema.rs`). `target_id` is the label uuid.

### `label_insert`

```json
{
  "uuid": "550e8400-e29b-41d4-a716-446655440002",
  "name": "Morning"
}
```

- `name`: case-insensitive UNIQUE; see
  [Name collisions](#name-collisions).

### `label_rename`

```json
{
  "uuid": "550e8400-e29b-41d4-a716-446655440002",
  "name": "Focus"
}
```

Same shape and same effect as `label_insert`: both are mutates, and
the latest one sets the name.

### `label_delete`

```json
{ "uuid": "550e8400-e29b-41d4-a716-446655440002" }
```

Sessions that referenced this label survive with `label_id = NULL`
(FK is `ON DELETE SET NULL`).

`merge_labels` emits one `session_update` per re-tagged session, a
`setting_changed` for any `default_label_uuid_*` key that pointed at
the merged label, and then `label_delete`, all in one transaction.

## Presets

Recompute: `rebuild::<Preset>` (`Preset::from_payload`). `target_id` is the preset uuid.

### `preset_insert` / `preset_update`

```json
{
  "uuid":         "550e8400-e29b-41d4-a716-446655440003",
  "name":         "Morning sit",
  "mode":         "timer",
  "is_starred":   true,
  "config_json":  "{\"duration_secs\":900, …}",
  "created_iso":  "2026-05-13T07:30:00.123456789+00:00",
  "updated_iso":  "2026-05-13T07:30:00.123456789+00:00"
}
```

- `name`: case-insensitive UNIQUE; see
  [Name collisions](#name-collisions).
- `mode`: one of `timer`, `box_breath`, `guided` (missing means
  `timer`).
- `config_json`: JSON string stored as given; the schema is
  `PresetConfig` in `meditate-core/src/preset_config.rs`. Missing
  means `{}`.
- `is_starred`: bool. Whether the preset appears in the Setup
  page's preset list above the Save / Manage buttons.
- `created_iso` / `updated_iso`: RFC 3339 in UTC, written by
  chrono as `+00:00` with fractional seconds; a moved preset's
  `created_iso` is a sort key instead (below). `updated_iso` bumps on
  rename / config-change / star-toggle / move.
- `created_iso` is also the preset's place: every list of a mode's
  presets sorts by it as text (then uuid), and nothing reads it as a
  time. Moving a preset rewrites only its own `created_iso`, one
  `preset_update`, so it sorts between its new neighbours:
  - to the top: the first preset's text up to its first digit above
    0, that digit lowered, then a 9;
  - to the end: now; while the clock is behind the last preset's
    text, that text counted up by one in its last digits (the last
    digit below 9 raised, the digits after it set to 0), which sit in
    its own 16-digit tail or a plain time's offset, so the time before
    them stays; a second tail on top is dropped first;
  - between two presets: the upper one's text, cut where one digit
    can be raised (or with digits appended when the lower one starts
    with it).
  Then 16 digits follow, the last 8 hex digits of the uuid one to
  one, so moves on two devices into one gap don't meet unless two ids
  share those digits. Only foreign data (equal neighbours, a first
  preset with no digit above 0, a lower neighbour that extends the
  upper one with more than digits) or such ids make the move respace
  the whole mode 1 ms apart from now.

### `preset_delete`

```json
{ "uuid": "550e8400-e29b-41d4-a716-446655440003" }
```

## Bell sounds

Recompute: `rebuild::<BellSound>` (`BellSound::from_payload`). `target_id` is the sound uuid.

### `bell_sound_insert` / `bell_sound_update`

```json
{
  "uuid":        "550e8400-e29b-41d4-a716-446655440004",
  "name":        "Tibetan bowl",
  "file_path":   "/var/.../meditate/sounds/550e8400-….ogg",
  "is_bundled":  false,
  "mime_type":   "audio/ogg",
  "category":    "general",
  "created_iso": "2026-05-13T07:30:00.123456789+00:00"
}
```

`bell_sound_update` is emitted only by a rename.

The bundled bell `f0c2e8a1-…0007` is stored as "Kansho" when its
event says "Kanshō" (Linux seeded that spelling in 26.11.1 and before; the
phone's font lacks the macron). Every device maps it the same way and
no event is sent for it.

- `is_bundled`: bundled sounds ship with the app and are seeded
  at first launch; the UI gates `is_bundled = true` rows from
  delete to keep them from being removed by mistake. Wipe Local
  keeps the bundled rows of sounds and patterns together with their
  events, and the clock at the newest of them.
- `mime_type`: `"audio/wav"` or `"audio/ogg"` (the importer
  transcodes everything else to OGG on import). Missing means
  `audio/wav`.
- `category`: `general` (starting/interval/end bells) or
  `box_breath` (phase cues). Missing means `general`. In and Out list
  the `box_breath` sounds; the holds list the user's own `box_breath`
  sounds and the bundled Woodblock. A phase whose stored sound isn't
  in its list plays Air (In, Out) or Woodblock (holds); nothing is
  written for that. An imported sound takes its category from the
  chooser it was imported from.
- The five bundled breath sounds (`…0101` Air to `…0105` Natural) are
  `box_breath` rows with an empty `file_path` and `audio/wav`: the app
  makes their audio, so an older version lists them and
  plays nothing for them.
- `file_path`: the authoring device's path. Peers store it but
  never use it. Custom audio lives at `<sounds_dir>/<uuid>.<ext>`
  on every device and is fetched by uuid; bundled audio comes from
  the shell's built-in table.

### `bell_sound_delete`

```json
{ "uuid": "550e8400-e29b-41d4-a716-446655440004" }
```

## Interval bells

Recompute: `rebuild::<IntervalBell>` (`IntervalBell::from_payload`). `target_id` is the bell uuid.

### `interval_bell_insert` / `interval_bell_update`

```json
{
  "uuid":                    "550e8400-e29b-41d4-a716-446655440005",
  "kind":                    "interval",
  "minutes":                 2,
  "jitter_pct":              33,
  "secs":                    90,
  "secs_unit":               "s",
  "jitter_secs":             30,
  "jitter_unit":             "s",
  "step_secs":               0,
  "step_unit":               "s",
  "sound_uuid":              "550e8400-e29b-41d4-a716-446655440004",
  "vibration_pattern_uuid":  "550e8400-e29b-41d4-a716-446655440006",
  "signal_mode":             "sound",
  "enabled":                 true,
  "created_iso":             "2026-05-13T07:30:00.123456789+00:00",
  "volume":                  50
}
```

- `kind`: one of `"interval"`, `"fixed_from_start"`,
  `"fixed_from_end"`. Missing means `interval`.
- `secs`: fire cadence (interval) or offset (fixed-from-*), in
  seconds. `jitter_secs`: an interval ring lands up to this many
  seconds before or after its planned time (capped at half of `secs`
  when it rings).
  `step_secs`: each interval gap is the previous one plus this.
  Each has a `*_unit` (`secs_unit`, `jitter_unit`, `step_unit`),
  `"s"` or `"min"`, the unit it was set in and shows in; in
  `"min"` the value is a whole number of minutes.
- `minutes` and `jitter_pct`: what builds before seconds read,
  still written for them: `secs` in whole minutes rounded half up
  (at least 1), and `jitter_secs` as a percent of `secs` rounded
  half up (at most 50). A payload whose seconds fields are missing,
  or no longer round to these two (a build before seconds changed
  the bell), applies from `minutes` and `jitter_pct`, with no step.
  So a build before seconds that edits a bell, switches it on or
  off or applies a preset to it resets its step and rounds its
  time to whole minutes.
- `sound_uuid`: `bell_sounds.uuid`. Missing or `null` applies as
  the bundled singing bowl.
- `vibration_pattern_uuid`: `vibration_patterns.uuid`. Missing or
  `null` applies as the bundled Pulse pattern.
- `signal_mode`: one of `"sound"`, `"vibration"`, `"both"`. Any
  other value fails the table's CHECK constraint (see
  [Version skew](#version-skew)).
- `enabled`: bool. Disabled bells stay in the row set but are
  filtered out of scheduling. Missing means true.
- `volume`: the bell's volume in percent, 0-100 in steps of 5
  (`meditate_core::bell_volume`). Other numbers are clamped to
  0-100 and rounded to the nearest step; a missing or non-numeric
  value applies as 50. A new bell is always inserted at 50. A
  build that doesn't know the field drops it when editing, so the
  volume falls back to 50.

### `interval_bell_delete`

```json
{ "uuid": "550e8400-e29b-41d4-a716-446655440005" }
```

## Vibration patterns

Recompute: `rebuild::<VibrationPattern>`
(`VibrationPattern::from_payload`; each point is clamped to 0..1).
`target_id` is the pattern uuid.

### `vibration_pattern_insert` / `vibration_pattern_update`

```json
{
  "uuid":              "550e8400-e29b-41d4-a716-446655440006",
  "name":              "Slow pulse",
  "duration_ms":       2000,
  "intensities_json":  "[0.0,1.0,0.0,1.0,0.0]",
  "chart_kind":        "bar",
  "is_bundled":        false,
  "created_iso":       "2026-05-13T07:30:00.123456789+00:00",
  "updated_iso":       "2026-05-13T07:30:00.123456789+00:00"
}
```

- `name`: case-insensitive UNIQUE; see
  [Name collisions](#name-collisions).
- `intensities_json`: JSON-encoded `[f32; N]`, values in `[0.0,
  1.0]`. Sampled at uniform time intervals across `duration_ms`.
- `chart_kind`: `line` (linear interpolation) or `bar`
  (sample-and-hold). It changes the playback curve. Missing means
  `line`.
- `is_bundled`: true for seeded patterns; UI gates them from
  delete.

### `vibration_pattern_delete`

```json
{ "uuid": "550e8400-e29b-41d4-a716-446655440006" }
```

## Guided files

Recompute: `rebuild::<GuidedFile>` (`GuidedFile::from_payload`). `target_id` is the file uuid.

Files in a Guided Local Folder are not guided files and write no
event: their stars, lengths and play counts stay on the device. A
session played from one syncs with `guided_file_uuid` null and the
file's title in `guided_file_name`, like an Open File pick.

### `guided_file_insert` / `guided_file_update`

```json
{
  "uuid":          "550e8400-e29b-41d4-a716-446655440007",
  "name":          "Body scan, 20 min",
  "file_path":     "/var/.../meditate/guided/550e8400-….ogg",
  "duration_secs": 1200,
  "is_starred":    true,
  "created_iso":   "2026-05-13T07:30:00.123456789+00:00",
  "updated_iso":   "2026-05-13T07:30:00.123456789+00:00"
}
```

- `name`: case-insensitive UNIQUE; see
  [Name collisions](#name-collisions).
- `file_path`: same as bell sounds. Peers store it but never use
  it; the audio lives at `<guided_dir>/<uuid>.ogg` and is fetched by
  uuid.
- `duration_secs`: decoded once at import; cached so the Setup
  view doesn't re-decode on every render.
- `is_starred`: starred files are listed directly on the Setup
  Guided list; unstarred ones appear only in Manage Imports.
- `created_iso` is the file's place, as a preset's is (above): Manage
  Imports and Starred Files sort by it as text (then uuid), and
  nothing reads it as a time. A move rewrites only the moved file's
  `created_iso`, one `guided_file_update`, with the same key rules;
  only when two neighbours leave no room does every library file get a
  fresh time, one event each, as for presets.
  Starred Files also holds Local Folder files, whose places are
  device-local keys in the same text order (`local_guided_files`
  `star_key`), never synced; a move that leaves the library files'
  order among themselves as it was writes no event, except in the
  no-room case above.

### `guided_file_delete`

```json
{ "uuid": "550e8400-e29b-41d4-a716-446655440007" }
```

## Box-breath phases

Recompute: `recompute_box_breath_phase`. `target_id` is the phase
name (one of `in`, `holdin`, `out`, `holdout`).

### `box_breath_phase_update`

There is no `_insert` or `_delete`. The four rows are seeded at
app start (`startup::open_for_app`) and persist for the life
of the DB; `wipe_local_event_log` re-seeds them. Seeding emits no
events. With no event, a row keeps its seeded defaults. Applying
an event for a phase that has no row yet creates it. Per-phase
configuration changes (which sound plays, which vibration fires,
whether the phase emits a signal at all) ride this event.

```json
{
  "phase":        "in",
  "enabled":      true,
  "signal_mode":  "both",
  "sound_uuid":   "550e8400-e29b-41d4-a716-446655440004",
  "pattern_uuid": "550e8400-e29b-41d4-a716-446655440006",
  "volume":       50
}
```

- `phase`: one of `in`, `holdin`, `out`, `holdout`.
- `enabled`: bool. Missing means false.
- `signal_mode`: one of `"sound"`, `"vibration"`, `"both"`, as
  for interval bells.
- `sound_uuid` / `pattern_uuid`: uuids of bell_sound /
  vibration_pattern rows. Missing or `null` applies as the bundled
  singing bowl / Pulse pattern.
- `volume`: the cue's volume in percent; same rules as
  `interval_bell_*`'s `volume`.

## Settings

Recompute: `recompute_setting`. `target_id` is the setting key.

### `setting_changed`

```json
{
  "key":   "daily_goal_mins",
  "value": "20"
}
```

- `key`: most keys are defined in meditate-core
  (`settings_keys.rs`, `goal.rs`), e.g. `daily_goal_mins`,
  `timer_session_secs`, `breathing_in`, `default_label_uuid_timer`.
- `value`: string. Numbers are stringified by the writer; the
  reader (e.g. `Database::get_setting("daily_goal_mins", "0")`)
  parses on demand with a caller-supplied default.

There is no `setting_delete`. Writing the value a key already holds
emits nothing. The one-shot seed flags (`default_labels_seeded`,
`bundled_bell_sounds_seeded`, `default_presets_seeded`,
`bundled_vibration_patterns_seeded`) are ordinary synced settings.

---

# Implementation pointers

If you're writing a peer shell:

- **Cache as pure function of events.** A local change appends its
  event and builds its cache row with the same rebuild in one
  transaction, so the row is what every peer builds from the log. A
  save that changes nothing emits nothing, because it would override
  a newer peer edit. Known limit: a label merge rewrites
  the presets pinned to the merged-away label as full rows, so a
  preset edit made on another device before the merge syncs can be
  lost (one person on one device at a time makes this unlikely).
- **Clamp peers' numbers.** A length or time that is negative, too
  large or not whole is stored as the nearest `u32` (`peer_u32`).
- **Idempotency on `event_uuid`.** Your local `events` table
  should have `UNIQUE(event_uuid)`. `INSERT OR IGNORE` on
  conflict.
- **Bump local Lamport on receive.** When applying a foreign
  event, advance your local clock to `max(local, remote) + 1`
  before any subsequent local authorship.
- **Skip dispatch on unknown kind.** Record the row; the next
  cache-schema bump's start-up rebuild picks it up when your build
  understands the kind.
- **Skip dispatch on malformed `target_id`.** Apply the path-
  traversal / phase-string validator from `target_id_is_well_formed_for`
  (`meditate-core/src/db/error.rs`).

Reference Rust implementation lives in
`meditate-core/src/db/events.rs` (`replay_events`,
`rebuild_events_from_older_builds`), `rebuild` in `synced_row.rs` with each
row type's `from_payload`, and the other `recompute_*` functions
(`sessions.rs`, `box_breath_phases.rs`, `settings.rs`).

## Version skew

Events are applied with last-write-wins semantics and unknown
*fields* in a payload are ignored, but an event whose enum-like
value (mode, category, kind, signal_mode, chart_kind) is one
this build doesn't know (refused by `from_payload`, or by the
table's CHECK constraint) fails to apply on that device: sync surfaces an error and stops ingesting until
the app updates. A payload that isn't valid JSON fails the batch
the same way. This is the intended failure mode: fail loudly
rather than materialise rows the old build can't interpret.
Nothing is lost: the batch stays on the remote and applies cleanly
after the update.
