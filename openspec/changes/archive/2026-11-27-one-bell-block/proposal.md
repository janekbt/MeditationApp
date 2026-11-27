# One bell block

## Why
Every bell on the Bells page has the same four rows: Type (Sound, Vibration, Both), Sound, Volume and Pattern. That is the starting bell, the end bell and the four Box Breath phases, and the interval-bell editor has them too. Linux writes the block six times in the layout and six times in the code, with three copies of the Type selector. Android writes it four times. Every change to the bell rows (the volume row was the last one) is made six or seven times, and the copies drift. REFACTORING #314 (Linux), #466 (Android); P6 part 3.

## What Changes
- Linux: the four rows are one Blueprint file (`bell_rows.blp`), loaded once per bell, with the Type selector declared in it. One `BellRows` type wires it: Type saves through core's slot writer for every bell, Sound and Pattern open their chooser, and the subtitles and revealers come from one stored read per bell. The interval-bell editor uses the same rows; its save path stays its own.
- Android: one `SignalBody` component (Type, Sound, Volume, Pattern). The Box Breath phases and the End Bell are `ExpanderGroup { SignalBody }`, the Starting Bell adds its Preparation row, and the interval editor uses it directly. `PhaseCue` goes.
- No visible change and no text change. The phases keep "Sound", the other bells "Bell Sound".
- Left out (stays listed): the rest of #414 (Android chooser category and current pick), #289, #521 (SlotEdit constructors: Android's call sites don't change here), #197 (plain show and hide, an open decision).

## Decisions
- Scope and wording as said back (Janek 2026-11-27: "go").
- The block is a plain Blueprint file built with `gtk::Builder` per bell, not a composite widget. A composite widget would be one list row, and the four rows would lose their own row separators. (my call)
- The Starting Bell's Preparation Time row is moved after the bell rows by removing it and adding it again, since `Adw.ExpanderRow` can only append. (my call)
- GTK interval editor: its rows slide in and out like the Setup rows, instead of popping. (said back)
- A Box Breath phase without a stored row now opens its sound or pattern chooser with the defaults, as on Android. The write seeds the row (`edit_box_breath_phase`). Before this, the tap did nothing. (my call)
- `SetupVolume` becomes `SetupBell`, the key of a Setup bell block. (my call)

## Capabilities
### Modified Capabilities
- `bells`: the Type choice shows the rows that play, and loading it writes nothing (existing behaviour, now with tests).

## Impact
- Core: none.
- GTK: new `data/ui/bell_rows.blp`, `data/io.github.janekbt.Meditate.gresource.xml`, `po/POTFILES.in`, `data/ui/timer_view.blp`, `src/timer/imp.rs`, new `src/timer/bell_rows.rs`, `src/timer/mod.rs` tests, `src/bells.rs` (editor).
- Android: `ui/main.slint` only.
- Translations: no new strings. The `.po` references move with `update-translations.sh`.
- Data: none.
- Android build environment: untouched.
- Docs: REFACTORING.md (#314, #466 out, P6 row closed), the bells living spec.
