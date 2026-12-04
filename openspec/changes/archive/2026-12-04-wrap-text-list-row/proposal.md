# wrap-text-list-row

## Why
guided-log-wrap left two patterns written out by hand in `main.slint`:
the wrapping text (`wrap: word-wrap;` plus `min-width: 0px;`, over 70
times) and the list row that is 64 px at least and grows with its text
(a Rectangle with `height: max(64px, X.preferred-height)` and a named
HorizontalLayout with 8/16 px padding and 12 px spacing, twelve times).
Both were skipped by /simplify because "no new Slint components" was
read as a change to the Slint library; Janek meant the library
(`third_party/`, `material-1.0/`), not components in our own
`main.slint` (2026-12-04).

## What Changes
- Android only, `ui/main.slint`: two own components.
  - `WrapText inherits Text`: `wrap: word-wrap; min-width: 0px;`. Every
    wrapping Text that may break a word uses it. The WrapButton label
    and the two Stats tile Texts stay plain wrapping Texts: they keep
    their words whole.
  - `ListRow inherits Rectangle`: `height: max(64px, layout.preferred-height)`
    around a HorizontalLayout with padding 8 px top and bottom, 16 px left,
    `end-padding` (16 px by default) right, spacing 12 px; the use-site
    children go into the layout (`@children`). The twelve growing rows
    use it; the ExpanderRow and ExpanderGroup headers, hand-made copies
    of SwitchRow, become SwitchRows (/simplify). A row with a tap, drag or drop area beside its layout
    (RowDrop, TouchArea, DropArea) keeps its Rectangle for those and
    the background; that Rectangle takes `height: <row>.height`.
- Nothing the user sees changes otherwise; wording and translations stay.

## Decisions
- Own components in `main.slint` are fine; the Slint library stays
  untouched (Janek, 2026-12-04).
- `ListRow` goes in with `WrapText` (Janek "ja, nimm mit", 2026-12-04).
- The Local Folder row's spacing goes from 14 to 12 px like every other
  row (2 px, my call).
- Left out (my call): the fixed 64 px rows (Cues, the pattern editor's
  Name, the bell sound Test, the accent swatches): their texts don't
  wrap, so a ListRow would not make them grow, and the Name row's
  56 px text field would make it 72 px tall with the row padding.
  The 56 px rows (ChooserRow, the label rows): another floor would
  need a second parameter for two uses.
- SwitchRow and other components that are a row themselves inherit
  ListRow; if Slint doesn't put an inheriting component's children into
  `@children`, they contain a ListRow instead (checked in the first build).

## Capabilities
### Modified Capabilities
- `appearance`: phone list rows grow with their text (one definition).

## Impact
- Core: none
- GTK: none
- Android: `ui/main.slint`; in `src/app.rs` the source tests that look
  for `wrap: word-wrap;` or a row's height read `WrapText` and `ListRow`
  instead; `every_wrapping_text_can_break_a_word` checks that every
  wrapping Text is a WrapText or one of the three exceptions; new
  `every_growing_row_is_a_list_row`.
- Translations: none
- Data: none
- Android build environment: untouched (no `third_party/`, no `material-1.0/`).
