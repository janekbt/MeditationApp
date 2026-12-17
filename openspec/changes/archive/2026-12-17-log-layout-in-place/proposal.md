# The laptop Log changes only what changed

## Why
On the Librem 5 with ten Log pages loaded (150 cards), each delete, Undo,
delete going through, Load more, Save of an edited note and Add of a
hand-made session froze the window for 0.65 to 1.06 s (hardware test of
2026-12-17, REFACTORING.md "Speed"). Every change took all cards out of
the window and put them into newly built day sections, so GTK styled and
measured every card again.

## What Changes
- A change to the Log keeps the day sections and cards that stay: a
  delete takes one card out, Undo puts it back, Load more adds the new
  days at the end, a save swaps only the edited card. A day's caption is
  updated in place; a day with no card left goes.
- Every change sets the kept days' headers again, so "Today" and
  "Yesterday" stay right past midnight.
- Left out: Android (its Log already builds only the rows on screen and
  changes them in place); a virtualized GTK list (GtkListView), far more
  code than the measurement asks for.

## Decisions
- Nothing visible changes; no question for the maintainer.
- The Librem check runs on a laptop cross-build (`build-aux/dev-xbuild.sh`,
  optimised like the Flatpak it is compared with) run inside the
  installed Flatpak, not a CI run (maintainer, 2026-12-17).
- Sections are found by their day; cards and sections move only when
  they are not already in place (my call).

## Capabilities
### Modified Capabilities
- `log`: a change on the laptop moves only the cards it touches

## Impact
- Core: none
- GTK: `meditate-gtk/src/log/imp.rs`, its tests in `log/mod.rs`
- Android: none
- Translations: none
- Data: none
- Android build environment: untouched
- Docs: REFACTORING.md "Speed" line (the Log part leaves once the Librem shows no stall)
