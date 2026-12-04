# typed-codes

## Why
P10, first half (REFACTORING #222, #431). Sync event kinds and the
phone app's buttons, chips and volume rows are written as hand-kept
pairs of matches, bare number codes and strings. A new event kind is
three edits with only one checked by the compiler; a Slint button or
volume row with a mistyped code falls silently to another case. Nothing
the user sees changes.

## What Changes
- Core: `EventKind::ALL` lists the 23 kinds once; `from_db_str` looks
  the string up in it (#222); one list declares the enum, `ALL` and
  the wire strings (review R1.3).
- Android, chips: one `const` order per chip group (`MODE_CHIPS`
  `[Timer, Guided, BoxBreath]`, `SIGNAL_CHIPS` `[Sound, Vibration,
  Both]`) and two small helpers: the value at an index, the index of
  a value. The match pairs and `TimerMode` go; the app uses core's
  `SessionMode` (#431).
- Android, running-page buttons: a typed `RunButton` (Pause, Resume,
  Save, Add, Discard) inside Rust; the numbers live only where Kotlin
  reads and writes them (the media control's lines and the service's
  `tap` file, codes unchanged 0 to 8). Slint gets `export enum EndKind`;
  the page's row is a list of it instead of `end-left`/`end-right: -1`,
  and Discard goes through the same tap callback.
- Android, volume rows: Slint `export enum VolumeSlot` (none, start,
  end, interval, inhale, hold-in, exhale, hold-out, lead-in-test)
  replaces the slot strings in `bell-volume-changed/-released`,
  `volume-previewing` and the Box Breath phase rows' `tag`.
- Left out: GTK's own `TimerMode` (it is #319, P14); `setup-mode` and
  the sync state as Slint enums (#459, #471, P12); the Kotlin code,
  whose codes stay as they are.

## Decisions
- One change for #222 and #431, the second half of P10 (#301, #482)
  is its own change `typed-texts` (Janek "go" 2026-12-04).
- A list `[EndKind]` for the button row instead of two properties and
  a -1 (my call).
- `VolumeSlot.none` stands for "nothing previewing" because a Slint
  enum has no empty value (my call).
- `inhale`/`exhale` instead of `in`/`out`, which are Slint keywords
  (my call).
- The Slint-to-core slot mapping lives in ui.rs (the Slint types
  don't exist on the host); the compiler checks it exhaustively, the
  host test of the string parser goes with it (my call).

## Capabilities
None: a refactor, no behaviour changes (`skip_specs`).

## Impact
- Core: `db/events.rs`, `db/interval_bells.rs`
- GTK: none
- Android: `src/app.rs`, `src/ui.rs`, `ui/main.slint`, one comment in `kotlin/MeditateSessionService.kt`
- Translations: none (`Tr.end-button` keeps its five strings)
- Data: none; event strings and Kotlin codes unchanged
- Android build environment: untouched
- Docs: REFACTORING.md (#222 and #431 out, P10 note, #405's
  `SessionMode` to `TimerMode` line, the "Related #431" mentions)
