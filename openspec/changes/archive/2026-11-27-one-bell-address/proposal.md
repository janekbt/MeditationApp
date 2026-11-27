# One bell, one address

## Why
REFACTORING P6, part 1 of 3 (part 2: Box Breath as one model; part 3:
one bell block per app). The starting bell, end bell and Box Breath
phase settings are read and written in about eight places, with keys as
bare strings, so each new per-bell field needs eight edits and defaults
drift. Three user-visible faults sit in that code: a preset entry this
version doesn't know is dropped without a word; a sound library that
can't be read names every bell "Missing", so the user may re-pick sounds
that are fine (OPEN-ISSUES #365, the "Missing" half); and a new interval
bell with a changed volume is written twice, twice synced, and on
Android can be created twice (OPEN-ISSUES #422).

Items: REFACTORING #281, #414, #354, #284, #282, #289.

## What Changes
- Core reads and writes each bell slot (starting bell, end bell per
  mode, each Box Breath phase) through one reader and one writer, with
  every key as a constant; Setup, presets, the volume slider and both
  apps' choosers use them (#281, #414).
- Android's sound and pattern choosers address a bell by its slot: one
  opener and one pick path per chooser instead of four hand-written arms
  each (#414).
- A new interval bell is stored in one write with its volume, so it
  sends one sync event, and the apps no longer look it up again (#354,
  fixes #422). The new-bell defaults and the kind order live in core.
- Presets hold signal mode, bell kind and phase as types. The stored
  JSON stays exactly the same. A preset with an entry this version
  can't read is not applied: the tap shows "This preset can't be read"
  and changes nothing (#282).
- While a preset can't be read, editing any bell it might ring makes a
  copy, as for a readable preset that rings it, so the preset is never
  changed by accident.
- A sound or pattern name is looked up by its id, not by reading the
  whole library; when the library can't be read, the name stays empty
  and the page shows "Sounds and patterns can't be read" once (#284,
  #365 "Missing" half).
- #289's smaller ones: the derivable `display` parameter, the repeated
  interval-bell gate and "any cue" test in the Bells summary, the pub
  `Channels`, the duplicated jitter literal, the dead store, the clone in
  `same_settings`, `StarVisualState`,
  `default_starred_on_save`, the second volume clamp, `gain_over`.
  Three #289 bullets stay, each with its reason in tasks.md:
  `ModeSetupVisibility`'s eight fields, `edit_interval_bell`'s two
  clones, the stopwatch flag read by both summaries.
- GTK's dead read of the old "bowl" starting-sound default goes (#61's
  GTK half; nothing reads its result).
- Left out: Box Breath's model, limits and edit-in-one-write (#285,
  #286, #400, #455, #500: part 2); the six bell blocks in GTK and
  Android (#314, #466: part 3); the empty-list half of #365 (EE);
  HH bugs #309 and #518.

## Decisions
- Split P6 in three, bells first (Janek).
- A preset entry this version can't read: the preset is not applied,
  a message says so, the same on both apps (Janek: "Nicht anwenden,
  Meldung").
- An unreadable sound library: names empty, one message (Janek: "Leer +
  einmalige Meldung").
- Message texts "This preset can't be read" and "Sounds and patterns
  can't be read" (my call; the pattern library fails the same way, so
  one text covers both).
- "Once" means one message per page refresh that failed, not one per
  row (my call).
- An unreadable preset shows no subtitle and never shows as active, as
  today (my call).
- "Save current setup" keeps storing the preparation time as set,
  without the 5 to 300 s clamp the session applies, so no stored preset
  stops showing as active (my call); it reads the label, Keep Screen
  Awake and Auto-Finish through readers that pass a read error on, so a
  locked database still fails the save as the presets spec says.
- What a slot's reader gives back keeps today's defaults (sound bowl,
  pattern pulse, signal Sound, end bell on, cues Both; a missing Box
  Breath row reads as off with bowl and pulse). The reader is raw: the
  rules "starting bell only in Timer" and "no end bell in stopwatch"
  stay in the session's cue readers, so the chooser and slider read the
  end bell as today. An empty sound id in a preset is still not written
  (my call: no behaviour change).
- The slot reader passes a read error on; the session start keeps
  today's fallback to defaults (its half of #308 is P15), so a locked
  database never stops a session (my call).
- A preset is unreadable when its JSON doesn't parse or holds a signal
  mode, bell kind or phase word this version doesn't know; fields it
  doesn't know are still ignored. Core's reading of the JSON returns
  that as its own error, so each app tells it apart from "Save failed"
  (my call).
- An unreadable Timer preset (also one with broken JSON) makes every
  interval-bell edit a copy; the user loses nothing, at worst gets
  switched-off copies until the preset is deleted (my call).
- A signal-mode setting that holds garbage (a damaged row) is saved
  into a new preset as Sound (the cues as Both), as the session plays
  it; today the garbage is copied (my call).
- On GTK the message shows on the page in view; each page's refresh
  shows it at most once (my call).
- GTK still creates a new interval bell when "Create new" is tapped,
  Android on Save; only how it is written changes (my call).

## Capabilities
### Modified Capabilities
- `presets`: a preset that can't be read says so and protects its bells.
- `bells`: names when the library can't be read; a new bell is one write.

## Impact
- Core: `bell_volume.rs` (slot reader/writer move or grow here),
  `bells.rs`, `preset_config.rs`, `settings_keys.rs`, `format.rs`,
  `session/settings.rs`, `db/interval_bells.rs` (insert with volume,
  returns the uuid; about 30 test call sites), `db/bell_sounds.rs`
  (keyed name lookup).
- GTK: `timer/imp.rs`, `bells.rs`, `sound.rs`, `presets.rs`.
- Android: `src/ui.rs`, `src/app.rs` (`ChooserTarget`, `volume_slot`,
  kind index); `ui/main.slint` for the two new `Tr` texts (shown through
  `show_notice`, like "Save failed") and the slot names if they change.
- Translations: 2 new strings in both apps, nine languages each.
- Data: none. Same keys, same stored JSON, same sync payloads; the
  interval-bell insert event already carries the volume.
- Android build environment: untouched.
- Docs: REFACTORING.md (items done, P6 row), OPEN-ISSUES.md (#422 and
  #365's "Missing" half), ARCHITECTURE.md only if it names the readers.
