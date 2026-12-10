# Fit at phone width (Linux)

## Why
At 360 px the Linux app cuts or overflows three fixed slots. A message
without a button that needs more lines than one spills out of its bar
(libadwaita measures the bar's height for the text's one-line width,
then narrows it: `adw-toast-overlay.c` 1.7.6, `allocate_toast`). The
mode switch shows "Box-Atmu..." in German and cuts in six more
languages, because its three fields are equally wide. Four dialog
titles next to Cancel and Save end in "...". Part of #159.

## What Changes
- A message without a button breaks after at most 20 characters, so
  its bar is as tall as its text at every window width, also with
  Large Text.
- The mode switch keeps three equally wide fields; a text that does
  not fit breaks onto two lines, and the shorter texts stay vertically
  centred.
- The session editor (Edit and Add Session) loses its window close
  button (Cancel already closes it), and the titles of both editors
  (session, pattern) may break onto two lines between Cancel and Save.
- Left out: the rest of #159 (the measuring test over every fixed slot
  of both apps). This change measures only the slots it fixes; #159
  stays open with them named as done.

## Decisions
- Measured with the font the Flatpak ships (Adwaita Sans 11, GNOME
  runtime 51); the laptop's Noto Sans is narrower and hid half the
  cuts.
- Message width: fixed, at most 20 characters, like the 14 of messages
  with a button (the maintainer, 2026-12-10). 26 is the widest that
  fits a 360 px bar at normal size; 20 also fits with Large Text
  (1.25). A long message is a narrow block of four to five lines.
- Mode switch: equally wide, wrap, shorter labels vertically centred
  (the maintainer, 2026-12-10). Which languages need two lines is
  measured on the real Timer page (German at least, today "Box-Atmu...").
- Editor titles: the close button goes, the title wraps (the
  maintainer, 2026-12-10, after the first answer "shorter
  translations" met 11 cut titles in five languages and about 85 px of
  room). No translation changes.
- The title breaks between words only (my call: a title split inside a
  word reads worse than two lines); the mode switch and messages keep
  breaking inside a word too, as messages do today, for a word longer
  than its field.
- One header helper for both editors (Cancel, title, Save, no window
  buttons), so the test lays out the header the app uses (my call).

## Capabilities
### Modified Capabilities
- `messages`: the long-message scenario is proven by a widget test that
  lays the bar out at 360, 600 and 1000 px.
- `translations`: fixed slots show their whole text at 360 px in all
  nine languages (mode switch, editor titles).

## Impact
- Core: none
- GTK: `src/db/mod.rs` (plain message, editor header), `src/timer/imp.rs`
  and `data/ui/timer_view.blp` (mode switch), `src/log/imp.rs` and
  `src/vibration_editor.rs` (editor header); tests in `src/i18n.rs`
  (helpers in `src/main.rs`), a source pin less in `src/db/mod.rs`
- Android: none (its snackbar grows with its text; its mode switch and
  titles showed in full in today's emulator checks)
- Translations: none
- Data: none
- Android build environment: untouched
- Docs: OPEN-ISSUES #159 "Seen so far" line
