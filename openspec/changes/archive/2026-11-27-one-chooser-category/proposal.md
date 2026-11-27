# One chooser category

## Why
Which sounds the bell chooser lists (the bells, or the Box Breath cues) is
decided twice: GTK in `SetupBell::category`, Android in `open_bell_chooser`,
which then keeps it as a 0/1 code in `BELL_CHOOSER_CATEGORY` and the ticked
sound in a second copy (`bell_chooser_current`) for the import and the
rename refill. REFACTORING #414, the last open part of P6.

## What Changes
- Core: `BellSlot::category()`: a Box Breath cue lists the Box Breath sounds, every other bell the bells.
- GTK: `SetupBell::category` goes; `choose_bell` asks the slot.
- Android: `ChooserTarget::category()` (the interval editor lists bells). The open bell chooser's target lives in one thread-local; `BELL_CHOOSER_CATEGORY`, the `bell_chooser_current` copy and the `bell_chooser_target` Rc go. Opening, the import and the rename, delete or pull refill all fill through one `refill_bell_chooser`: the category from the target, the tick from the target's stored sound (changed in review round 1 from the on-screen tick).
- Nothing users see changes.
- Left out: #289's three kept items move to P15, as their entry says (Janek, 2026-11-27).

## Decisions
- #289's three items go to P15; P6 is done with this change (Janek: "passt").
- The rule sits on `BellSlot` in `bell_volume.rs`, where the type is (my call).
- No delta: a pure refactor, the behaviour is the bells spec's as it stands (my call).

## Capabilities
### Modified Capabilities
- none

## Impact
- Core: `bell_volume.rs`
- GTK: `timer/imp.rs`
- Android: `app.rs` (`ChooserTarget::category`), `ui.rs`
- Translations: none
- Data: none
- Android build environment: untouched
- Docs: REFACTORING.md (#414 out, #289 to P15, P6 ticked)
