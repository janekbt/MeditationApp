# Tasks: typed-codes

Base: 19e3fbb9a5e9525c20aa7c78428446d71cb85484; suites on it: meditate-core 1673 ok, meditate-android 322 ok, meditate 197 ok (2026-12-04).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back, split into typed-codes and typed-texts, Janek "go" 2026-12-04)
- [x] 2 Propose (pre-build questions answered below; approved: Janek "go" 2026-12-04)
- [x] 3 Build (core 1673, android 316; Android-target clippy clean; emulator check after review, 3.3)
- [x] 4 Review (round 1: reviewer + `/code-review`, fixes below change no behaviour; `/simplify` below)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING: P10 row, #222 and #431 out, #319/#405/#459/#471 lines updated, one hardware line)
- [x] 6 Verify and hand over (refactor package: core 1673, android 316, gtk 197; clippy CI form, GTK form and Android target clean; emulator check below; non-test LOC -73: events.rs -37, app.rs -37, ui.rs +5, main.slint -4; hardware checks in REFACTORING.md)
- [ ] 7 Ship

## Review Focus
- An event row with an unknown or differently cased kind string (a newer build's kind): still `None`, recorded and skipped.
- A chip index out of range (-1, 3): mode falls back to Timer, signal mode to Both, as today.
- The service's `tap` file with a code outside 0 to 8, or not a number: ignored, as today.
- A media-control tap for a button the page no longer offers (stale), Discard after a note was written: ignored, as today.
- Headphones' play/pause and the three Void-Controls gestures map to the same buttons as today, with the same pulse.
- A preview playing while a second row's slider is dragged: only the playing row changes the volume.
- The lead-in test row's Play/Stop and the interval editor's slider (no Setup slot: no write, preview with the editor's sound).

## 1. Core
- [x] 1.1 (FAIL: ALL stub; then PASS) `event_kinds_keep_their_wire_strings` (core): a hand-written list of the 23 (kind, string) pairs; `EventKind::ALL` equals the list's kinds in order, each `as_db_str` is its string and `from_db_str` of it is the kind. Replaces `event_kind_round_trips_through_db_strings`.
- [x] 1.2 (undone in R1.3: `index` keeps its match) `kind_index_round_trips` (core, exists): passes before and after `index` becomes the place in `ALL` (behaviour existed; check by breaking `index`).

## 2. Android, host
- [x] 2.1 (FAIL: stubs; then PASS) `chips_map_by_their_order` (android): `chip(&MODE_CHIPS, 0/1/2)` is Timer, Guided, BoxBreath and `chip_index` gives 0/1/2 back; `chip(&MODE_CHIPS, 3)` and `(-1)` are `None`; `SIGNAL_CHIPS` gives Sound, Vibration, Both. Replaces the `TimerMode` and `signal_mode_chip_index_*` tests.
- [x] 2.2 (FAIL: from_code/code stubs; then PASS) `the_service_codes_stay_as_kotlin_knows_them` (android): `SessionTap::from_code` maps 0..4 to the five `RunButton`s in order, 5 Headphones, 6 FaceDown, 7 FaceUp, 8 Shake, 9 and -1 to `None`; `RunButton::code` gives 0..4 back; `MeditateSessionService.kt` holds `const val <NAME> = <code>` for all nine codes (source check, as the bell-slot one).
- [x] 2.3 (PASS with the new types; the `9` cases moved to 2.2) The existing `media_tap`, `void_tap`, `media_buttons` and `session_tap` tests move from codes to `RunButton`/`SessionTap`, expected values unchanged.

## 3. Android, Slint (source tests: Slint and ui.rs don't run on the host)
- [x] 3.1 (FAIL; then PASS; `destructive_buttons_are_red`, `the_running_page_is_the_only_end_screen`, `the_session_buttons_keep_their_place` follow the new names) `run_buttons_are_typed_in_slint` (android, source): main.slint has `export enum EndKind { pause, resume, save, add, discard }`, `in property <[EndKind]> end-row`, `callback end-button-tap(EndKind)`, no `end-left`, `end-right`, `kind == 4` or `kind: int`; ui.rs has no `end_button_code`, `MEDIA_DISCARD` or `invoke_discard_tap` in the tick.
- [x] 3.2 (FAIL; then PASS; `the_bluetooth_group_holds_the_lead_in` follows) `volume_rows_are_typed_in_slint` (android, source): main.slint has `export enum VolumeSlot`, `callback bell-volume-changed(VolumeSlot, float)`, `in-out property <VolumeSlot> volume-previewing`, no `bell-volume-changed("` and no `volume-previewing == "`; ui.rs has no `"lead-in-test"`. Replaces `the_ui_uses_only_known_volume_slots` and the `bell_slot` string test.
- [x] 3.3 Android-target clippy clean; emulator check (except the lead-in test, covered by its source test): Setup mode chips, cue chips, a Box Breath phase volume drag with preview, the lead-in test, a session's Pause/Resume/Save/Discard.

## Pre-build questions (fresh agent), my calls
- Discard stays under the row in its own layout (`EndButtonView { kind: EndKind.discard }`); `end-row` holds core's one or two buttons; the page's Discard keeps calling `discard-tap` directly; the media path sends Discard through `end-button-tap`, whose `Discard` arm calls `discard-tap`. The row is set with `put_rows`, so a tick doesn't rebuild it.
- `Tr.end-button(kind: EndKind, add-label)`; `send_media_buttons` maps `RunButton` to `EndKind` (one match in ui.rs) for the label and writes `RunButton::code()` on the line.
- `EndKind` and `VolumeSlot` are declared at the top of main.slint, before `Tr`; `none` is `VolumeSlot`'s first value (the default).
- An unknown tap code is dropped when the file is read instead of later: same for the user; the parse test and the `media_tap(.., 9)` check move to `SessionTap::from_code`.
- The Kotlin comment that names `end_button_code`/`MEDIA_*` points to `RunButton::code` and `SessionTap::from_code`; one comment line in Kotlin, no code.
- `configured_duration`'s `get_setup_mode() == 1` reads the chip through `MODE_CHIPS`; every `TimerMode` use becomes `SessionMode`.
- The tick's tap loop: release the note, `invoke_end_button_tap(end_kind(button))` for every button including Discard, then the pulse; the headphones keep following `toggle_action()`.
- The source tests that name the old symbols (lead-in-test strings, the tap loop, the end row, `end_button_from_code`, `signal_mode_to_chip_index`) are rewritten to the new names, asserting the same.
- `VolumeSlot` to `Option<BellSlot>` in ui.rs (interval, lead-in-test, none: `None`); `Phase` to `VolumeSlot` for the phase rows; `play_volume_preview` takes a `VolumeSlot`; "nothing previewing" is `VolumeSlot::None`.

## Review round 1 (reviewer + /code-review)
- R1.1 (important, reviewer; nit, /code-review) `bell_slot` ended in `_ =>`, so a new `VolumeSlot` would fall to the bell-editor case: every arm written out, no wildcard. Fixed.
- R1.2 (minor, reviewer) The chip fallbacks (Timer, Both) were copied at seven call sites without a test: `mode_chip`/`signal_chip` in app.rs, tested for -1 and 3 in `chips_map_by_their_order` (FAIL with wrong fallbacks; then PASS). Fixed.
- R1.3 (minor, reviewer; nit, /code-review) `EventKind::ALL` was a second hand-kept list: one `event_kinds!` list now declares the enum, `ALL` and `as_db_str`, so a new kind is one line. `IntervalBellKind::index` back to its exhaustive match (task 1.2 undone; no gain over the match). Fixed.
- R1.4 (minor, reviewer) The gesture offset was a bare `5`: `RUN_BUTTONS.len()`. Fixed.
- R1.5 (nit, /code-review) Two stale Slint comments (the end row's codes, the empty preview string). Fixed.
- R1.6 (nit, /code-review) `TimerMode` leftovers: `let core_mode = new_mode;` and 14 `: meditate_core::SessionMode` annotations dropped. Fixed.
- Rejected (nit, /code-review): `RunButton::code` falls back to 0 for a button missing from `RUN_BUTTONS`. One order per code is the agreed fix (#431); a new button needs a Kotlin code too, and `the_service_codes_stay_as_kotlin_knows_them` lists every button with its code.
- No second round: the fixes change no behaviour, data or sync (wire strings pinned by `event_kinds_keep_their_wire_strings`).

## /simplify (reuse, simplification, efficiency, altitude)
- S1 The tap codes were two tables and an offset: one `TAPS` order of all nine; `from_code` and `RunButton::code` read it. Done.
- S2 `session_tap` split the taps and then `media_tap`/`void_tap` matched them again with dead arms: one match in `session_tap` (wanted buttons and pulse), the two helpers gone; their tests call `session_tap`, expected values unchanged. Done.
- S3 The phase rows' slot hung on `PHASE_SLOTS`' position in `Phase::all()`: an exhaustive `phase_slot(Phase)`; `bell_slot`'s phase arms find their phase through it (one mapping). Done.
- S4 The deep link's `match preset.mode { tmode if .. }` is an `if`. Done.
- S5 `core_mode` (named for the dropped conversion) is `mode`. Done.
- S6 The chip select sequence written three times: `select_mode(ui, mode)`; the startup restore compares the shown mode instead of the index. Done.
- Skipped: `IntervalBellKind::index` from its place in `ALL` (simplification agent): R1.3 kept the exhaustive match on review, which a new kind can't miss.
- Efficiency: clean (the end row's `put_rows` allocates at most two items per tick and writes only changes).

## Emulator check (MCP debug APK, slint-api35)
- Start restored the remembered mode (Guided) through `select_mode`; the mode chips switch Setup to Box Breath.
- Bells page: the cue chips show Sound/Vibration/Both; Cues during phases on, Exhale on: its volume row previews and shows Stop on that row only.
- A Box Breath session: Pause and Save, Discard red under them; Pause turns the row into Resume and Save in place (same elements), Resume back; Discard ends without saving; Save ends the session.

## Commit message
refactor: typed codes for event kinds and the phone's buttons, chips and volume rows

Event kinds are declared once: the enum, ALL and the wire strings come
from one list, and from_db_str looks strings up in it (#222).

The phone app passes typed values instead of numbers and strings: one
order per chip group with mode_chip/signal_chip, core's SessionMode
instead of its own TimerMode, RunButton and SessionTap inside Rust with
Kotlin's codes only at the file boundary, and Slint enums EndKind and
VolumeSlot for the running page's buttons and the volume rows (#431).
Nothing the user sees changes.
