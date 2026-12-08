# The time picker's 12-hour clock and keyboard mode (#473)

## Why
Edit Session's time picker on the phone (Slint's Material `TimePickerPopup`)
saves a dial pick under the 12-hour clock as AM, opens a PM time as AM with
"15" in the hour field, and drops a typed time in keyboard mode (24-hour
clock too). Fixed upstream in slint-ui/slint#15417 (open).

## What Changes
- `material-1.0/ui/components/time_picker.slint`: #15417's change merged
  onto the #14853 copy we carry. One overlapping line, the dial items'
  accessibility: #14853's checked value (`index == root.current_index`),
  #15417's radio-button role (my call).
- Nothing in `main.slint` or Rust: `time-popup` already reads
  `get_current_time()`.

## Decisions
- Take #15417 now, before it is merged (maintainer, 2026-12-08); this one
  file in `material-1.0/` may change (maintainer, 2026-12-08).
- Proof: both PRs' Slint tests run against our merged file in a Slint
  checkout, plus my emulator pass; no Meditate test (it could only read
  source text). My call.
- Out: #549, #561 (stay in GG).

## Reaches
- Android: `material-1.0/ui/components/time_picker.slint` only. GTK: nothing
  (its hour row is right, `format.rs`). Translations: none (no text changes).
- Android build environment: `material-1.0/` (approved above); no
  Cargo/Gradle change.
- Docs: `third_party/README.md` (#15417 next to #14853); OPEN-ISSUES #473
  removed, GG line updated; living spec `log` gets the delta.
