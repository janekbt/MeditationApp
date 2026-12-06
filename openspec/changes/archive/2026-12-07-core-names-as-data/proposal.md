# Core: names as data (P15 part 2b)

## Why
Two places in core let a synced row differ from what its events say, and
every bug of P15 part 2's first attempt came from them (`lessons.md` in
the archived `2026-12-06-core-sync-statements`):
- When a peer's label, preset, guided file or vibration pattern has a
  name already in use, core renames one of them in the row, without an
  event (`claim_name`), and later tries to take it back
  (`reclaim_suffixed_names`).
- Wipe Local deletes every event but keeps the bundled bell sounds and
  vibration patterns, so those rows have no events.

Meditate is one person's practice with a server as backup, so two
devices picking one name before they sync is rare and harmless. This
change stores each row exactly as its events say. The rebuild work that
waits for this (generic rebuild, #227, #238, the rest of #223) comes
after it, as part 2c.

## What Changes
- Names from a sync are stored as they are. Two devices that both
  create "Walking" end up with two labels "Walking". The same goes for
  presets, guided files and vibration patterns, as for bell sounds
  already. Nothing is renamed and no "(conflict-…)" suffix is written.
- Naming something here still refuses a taken name, ignoring case.
  Labels get the same check the other kinds have; until now they relied
  on the UNIQUE constraint.
- The Duplicate Label dialog finds two labels with the same name and
  says "Two labels are named '{label}'. One was created independently
  on another device." Merge and Keep Both stay; the duplicate is the one
  with the larger uuid, the same on every device.
- Upgrade: the four tables lose UNIQUE on `name` (it stays COLLATE
  NOCASE). Stored suffixes go back to the name their events carry, and
  sessions keep their labels.
- Wipe Local keeps the events of the rows it keeps (the bundled sounds
  and patterns). After a wipe the clock starts at their newest event.
- An import that matches a label by name, when two labels share it,
  takes the one with the smaller uuid. A backup with two labels of one
  name restores both.
- Left out, for part 2c: the generic serde rebuild, #227, #238, #223's
  `winning_mutate` kinds and its two passes. Bell sounds are untouched:
  they already allow two of a name.

## Decisions
- Direction (Janek 2026-12-06, "go"): same names from a sync stay, and
  there is no stored or read-time suffix.
- Dialog text (Janek): "Two labels are named '{label}'. One was created
  independently on another device." plus the existing count sentence,
  Merge and Keep Both.
- (my call) Keep Both is remembered by the duplicate's uuid, the same
  device-local key as before. A pair the user already kept stays kept
  after the upgrade, because the old suffixed label was the larger
  uuid.
- (my call) Three or more labels with one name: each one with a larger
  uuid is asked about in turn, merging into the one with the smallest
  uuid.
- (my call) The upgrade removes each row's own "(conflict-…)" suffix in
  SQL during the table rebuild. That is the name its events carry, so
  no replay is needed. `SCHEMA_VERSION` stays 1, so 26.11.x can still
  open the database (design.md).
- (my call) A backup file's labels are told apart by uuid, not only by
  name, so a backup with two "Walking" labels restores both. Today they
  differ by the suffix; without this they would merge on restore.
- (my call) Wipe Local sets the clock to the newest kept event, not to
  0. Otherwise a later local edit of a bundled pattern could carry an
  older clock than the pattern's kept events, and would lose to them.

## Capabilities
### Modified Capabilities
- `labels`: same names stay; the dialog finds and words them anew; an
  import picks one of two.
- `sync`: same names from a sync are kept for every kind; Wipe Local
  keeps the bundled rows whole; "a name conflict is settled once" goes.
- `names`: a label's name check no longer depends on the database; the
  three rename-refused scenarios move here from sync.

## Impact
- Core: `db/schema.rs` (four tables, upgrade, cache version),
  `db/events.rs` (`claim_name`, `reclaim_suffixed_names`, suffix
  stripping on emit, Wipe Local), `db/error.rs` (suffix helpers),
  `db/labels.rs` (name check, conflict listing, import lookup),
  `db/presets.rs`, `db/guided_files.rs`, `db/vibration_patterns.rs`
  (recompute without `claim_name`), `test_helpers.rs`, `data_io.rs` (`Labels::index`), `sessions.rs` (`insert_imported`).
- GTK: `meditate-gtk/src/labels.rs` (dialog text, one name).
- Android: `meditate-android/ui/main.slint` (`conflict-body` takes one
  name; the suffixed-name property goes), `src/ui.rs`
  (`check_label_conflicts`), `src/app.rs` (its source tests).
- Translations: one new string per app, replacing the old body string,
  in all nine languages (de, es, fr, it, nl, pl, pt_BR, ru, zh_CN).
- Data: a table rebuild of labels, presets, guided_files and
  vibration_patterns that also strips the stored suffixes, tested
  against the 26.11.1 fixture. The wire format is unchanged.
- Android build environment: untouched.
- Docs: EVENTS.md (Name collisions), ENTITIES.md (reclaim steps),
  ARCHITECTURE.md (error.rs line, upgrade), REFACTORING.md (#221's rest
  and #238's reclaim item are done by deletion).
