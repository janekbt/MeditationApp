# editors

## Why
Part 3 of P12 (Android screens): the editors. The vibration editor hears its own writes and rebuilds its curve twice (#454), and leaves a drag open when a touch is cancelled (#477). Whether Start can be tapped is decided in the Slint layout, differently from Linux (#459). Edit Session decides its Save in the layout, shows the only untranslated date in the app (#469), can drop the word still being typed on Save (#478), may bring back a cancelled date or time pick (#479), and Back with its date or time picker open sends the app away (#549). Custom Time's number fields have no names (#517). The editor half of #471: limits typed in Slint that core owns, the plot's inset written seven times and a dead handler. REFACTORING #454, #459, #469, #471 (editor half); OPEN-ISSUES #478, #479, #549, #477, #517.

## What Changes
- Start can be tapped only when there is something to start, decided by core for both apps: Timer and Box Breath need Stopwatch or a length above 0, Guided a chosen file that isn't still opening. Linux greys Start the same way (today it stays on and a tap does nothing). A Guided file whose length is 0 s keeps Start on and says "Couldn't start playback" on both apps (Linux today: nothing happens). The setup mode is read by name (Timer, Guided, Box Breath) instead of the numbers 0, 1 and 2.
- Edit Session (Android): Save is offered by core's rule for the edited length; the Date row shows the date as the rest of the app does (short date in the phone's language, as Linux's edit dialog) instead of "2026-12-05"; Save lets go of the note first, so the word being typed is saved; the date and time pickers open on the session's date and time every time; Back with a picker open closes the picker. Custom Time's Set goes to Rust, which routes it to Setup or Edit Session, so the dialog no longer knows its callers.
- Vibration editor (Android): Duration and Points report only the user's own changes, so one change rebuilds the curve once; the plot's inset is one number from Rust and its dead height handler goes; a cancelled touch (a back swipe, the notification shade) ends a point drag like lifting the finger.
- Limits from core: Preparation 5 to 300 s, lead-in 10 to 500 hundredths and the editor's minimum of 3 points are set from core, like the breath limits.
- Custom Time's two number fields are named "Hours" and "Minutes" for screen readers (new Android strings, nine languages, taken from Linux). TalkBack reads them only once Slint passes accessibility to Android (#476).
- #550 (the wait for a guided file) stays open on the list, parked by Janek (2026-12-05).
- Left out: #546 (dropped, Janek 2026-12-05: the x-axis labels need the plot width anyway, and Bar mode would shift); #473 (12-hour AM/PM, a decision of Janek's is open); the 0 min widget preset needs nothing more: it opens the app on that preset with Start greyed.

## Decisions
- Scope as said back (Janek "go", 2026-12-05).
- #549: a workaround in Meditate plus a Slint pull request so that Back closes the top popup as Escape does (Janek, 2026-12-05). The workaround: after a picker opens, the focus goes back to the window, so Back reaches Meditate, which closes the picker. Known gaps until Slint has the fix: in the time picker's keyboard mode and the date picker's typed-date mode the focus sits in their field, so a second Back still sends the app away. Only the workaround is built here; the Slint pull request is a separate step afterwards (Janek, 2026-12-05).
- #459: Guided with a 0 s file keeps Start on and shows "Couldn't start playback" (decided 2026-11-12, REFACTORING #459). Linux uses the existing Android wording as a new msgid with nine translations, taken from "Couldn't start playback: {error}".
- #459 changes Linux too: Start greys as on Android (my call: core decides once for both apps, the point of #459; said back as "Linux unchanged", corrected here).
- #469: the Date row uses the same short date the Log uses (my call, mirrors Linux's edit dialog).
- #546 dropped after the build showed it can't reach its goal (Janek, 2026-12-05).

## Capabilities
### Modified Capabilities
- `setup`: Start can be tapped only when there is something to start, the same in both apps.
- `log`: Edit Session's date, Save, note, pickers and Back.
- `vibration`: a cancelled touch ends the drag.
- `text-input`: Custom Time's fields carry names.

## Impact
- Core: `session/settings.rs` (`SessionShape::can_start`), `format.rs` (`duration_hours_max`, Custom Time's hours limit; the edit Save rule, now read by Android's Save too).
- GTK: `timer/imp.rs` (Start's sensitivity from core, the 0 s Guided message, Custom Time's hours limit), `log/imp.rs` (the edit dialog's hours limit from core), `po/` (one new msgid, nine languages).
- Android: `ui/main.slint` (start gate asks core through a pure callback, the mode by name, Edit Session rows and pickers, Custom Time's Set, vibration plot and steppers, seeded limits, field names), `src/ui.rs` (the same glue), `src/app.rs` (tests).
- Translations: GTK "Couldn't start playback"; Android "Hours", "Minutes". Nine languages each.
- Data: none.
- Android build environment: untouched (`material-1.0/` and `third_party/` included).
- Docs: REFACTORING.md (P12 row, #454, #546 dropped with its reason, #459, #469, #471), OPEN-ISSUES.md (#478, #479, #549, #477, #517 out; #550 parked; GG and LL rows), the four specs.
