# android-previews-editor

## Why
P13 part 2b (Android Rust structure): the previews and the vibration editor. The bell and pattern chooser previews run the same Play/Stop steps by hand, the editor and the Volume row each keep a hand counter next to core's `PreviewToggle`, the guided preview stop is written out four times, and three places build and play a vibration the same way (#416). The vibration editor rebuilds its x-axis labels on every drag move, Save rebuilds the pattern the preview already builds, and the chart-kind and plot-inset math are repeated (#420). Two older bugs found in review are fixed with it (below). REFACTORING #416, #420.

## What Changes
- Android only (`src/ui.rs`, `ui/main.slint`). Linux has had one preview button since library-files; its chart rework (#369) belongs to P14.
- #416:
  - One `toggle_preview(ui, kind, id)` over `PreviewToggle` for the bell chooser, the pattern chooser and the editor. Each kind knows its toggle, its rows, how to silence it and when it ends: the bell polls its player, a vibration ends after its length.
  - `stop_preview(ui, kind, only)`: with `only`, a deleted item stops its own preview.
  - The Volume row uses a `PreviewToggle` too; both hand counters go.
  - `stop_guided_preview(ui)` serves Back, Delete, the row tap and `stop_all_previews`.
  - One `vibrate_pattern(app, &pattern) -> u32` (cancel, envelope, vibrate, length) for the editor, the chooser and a session's vibration cue.
  - The `if dur_ms > 0` that can't be false goes.
- #420:
  - The x-axis labels are built only when the plot opens, resizes, or its duration or points change, not on a drag or a Bar/Line switch.
  - Save stores `ve_transient_pattern`.
  - `ve_kind(ui)` and `ve_kind_index(kind)` are the one pair of conversions.
  - `ve_inner(w, h)` is the one place for the inset math.
  - The drag callbacks drop the plot size they repeat; Rust already holds it.
  - Path strings are built with `write!`.

## Decisions
- Scope as said back (Janek "go", 2026-12-05).
- My call: deleting a pattern stops only that pattern's preview, as deleting a bell sound already does (today it stops every preview; a Volume-row bell ringing under the chooser, from the interval bell editor, now rings to its end, a few seconds).
- My call: the plot size stays in Rust (`Rc<Cell>`). The x labels need the width (the reason #546 was dropped), so moving it into Slint properties would only move the cell.

## Found in review (Janek: fix here, 2026-12-05)
- The Volume row's bell that can't play (its file hasn't arrived) says "Playback failed", as the other previews and the bells spec already ask.
- The pattern chooser's and the editor's previews share the motor: starting one stops the other and its button shows Play.
- From /simplify: the sound chooser and a Volume row share the speaker the same way (they already cut each other's sound; now the Stop goes too).

## Capabilities
### Modified Capabilities
- `bells`: the Volume row's failed preview says so; one sound preview at a time.
- `vibration`: one pattern preview at a time on the phone.

## Impact
- Android: `src/ui.rs`, `ui/main.slint` (the drag callbacks' parameters), `src/app.rs` (source tests that pin moved text).
- Core, GTK, translations, data, docs beyond REFACTORING.md: none.
- Android build environment: untouched.
- REFACTORING.md: #416 and #420 out, P13 row `#396, #433`; preview and editor hardware checks into "Hardware tests after the refactoring".
