# Box Breath gets its own breathing sounds

## Why
GitHub #26: the sound chooser of a Box Breath phase is empty; the only
entry is "Choose your own…". Meanwhile every phase plays the Singing
Bowl, a sound the chooser can't show or pick. The maintainer wants
breath sounds for In and Out that last exactly as long as the phase, so
the user can breathe along by ear.

## What Changes
- Five bundled breath sounds, Air, Ocean, Whisper, Wind and Natural, made by
  the app at the length of the phase they play in: rising over In,
  falling over Out. A 4 s In plays a 4 s swell, an 8 s Out an 8 s fall.
- The In chooser lists the five breath sounds and the user's own files;
  the Out chooser the same. Each breath sound carries the line "Lasts as long
  as the phase". The two Hold choosers list Woodblock and the user's own
  files.
- A phase whose sound isn't one of its choices (today: the Singing Bowl
  on every phase) plays and shows its default: Air for In and Out,
  Woodblock for the holds. A sound the user picked stays.
- The empty-list hint ("No sounds for this category yet") goes: no
  phase list is empty any more.
- Left out: time-stretching recordings (GTK's player has no tempo
  control, and stretching 1 to 20 s sounds bad); breath sounds for the holds
  (a rising or falling breath doesn't fit a hold); translated sound
  names (bundled sound names stay English and can be renamed, like the
  bells).

## Decisions
- Sounds made by the app at the phase length, not recordings: maintainer, 2026-12-09.
- All five styles from the samples (Air, Ocean, Whisper (the "Hauch"
  sample), Wind, Natural): maintainer.
- Air is the default for In and Out, also on existing installs: maintainer.
- Only inhale sounds on In, exhale sounds on Out, only Woodblock on the
  holds, own files everywhere; breath sounds say they last as long as the
  phase: maintainer.
- Holds still on the Singing Bowl go to Woodblock, on new and existing
  installs: maintainer.
- Note wording "Lasts as long as the phase" (de "Dauert so lang wie die Phase"): maintainer.
- The default is applied when the cue is read, not written to the
  database: no sync event, an older app on another device keeps working,
  and a Singing Bowl that arrives later from an older device still
  plays Air or Woodblock (my call).
- One sound row per style, used for both directions: the phase decides
  rising or falling (my call).
- The cue a session fires for a phase carries the phase's length; a
  late cue plays the tick's lateness, milliseconds, into the next
  phase, which is fine (the maintainer, 2026-12-10,
  replacing "the time left", which made a new file at every cue).
- The sound is made once per style, direction and length into the
  app's cache and reused; making a new one drops the last of its
  direction, so the cache holds one In and one Out file (the
  maintainer, 2026-12-10).
- Made from a fixed noise seed per style and direction, so the same
  length gives the same bytes; loudness about the bells' -16 LUFS at the
  same volume, Whisper the quietest (my call).
- Holds reuse the bundled Woodblock bell row; the five breath sounds
  get their own list beside the bells' (not extracted as assets, no
  file path) (my call).
- Chooser order as today: own files first, then the bundled sounds in
  seed order (my call).
- Presets keep storing the phase's raw sound; a preset with Air may then
  not show as active on a device still storing the Singing Bowl. Rare,
  and nothing plays wrong (my call).
- A failed write of the made file leaves the cue silent, like a bell
  whose file is missing today; with storage that full, the session
  save already says so (my call).
- The chooser plays a breath sound's preview at the phase's current
  length (my call).

## Capabilities
### Modified Capabilities
- `box-breath`: bundled breath sounds at the phase length, each phase's
  list and default.

## Impact
- Core: new `breath_sound.rs` (makes the WAV: filtered noise, sweep,
  swell; no new crate), `seeds.rs` + `db/seeds.rs` (five bundled rows
  in the Box Breath category, seeded once under a new flag so existing
  installs get them), the phase's choices and default (`bells.rs`,
  `box_breath_cues_from_db`), `session` (phase cue carries its length),
  `audio_files.rs` (a breath sound's file).
- GTK: `sounds.rs` (chooser per phase, note line, preview, empty hint
  gone), `timer/imp.rs` `dispatch_fire` (plays the made file).
- Android: `ui.rs` (`populate_bell_chooser`, `dispatch` plays the made
  file, preview), `app.rs` (testable chooser items), `ui/main.slint`
  (the note line in the chooser row).
- Translations: new "Lasts as long as the phase" in all nine languages
  of both apps; GTK's two empty-hint strings go.
- Data: five bundled `bell_sounds` rows with their insert events, like
  the bells' seed. No schema change, no new event kind, no migration.
  An older app that pulls them lists them under Box Breath and plays
  nothing for them.
- Android build environment: untouched (no new crate, no asset files).
- Docs: `openspec/specs/box-breath/spec.md` via the delta, README
  features line, `ARCHITECTURE.md` if it lists the seeds.
