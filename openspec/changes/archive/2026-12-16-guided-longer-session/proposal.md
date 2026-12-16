# Guided: a longer session than the file

## Why
A guided session lasts exactly as long as its file. The maintainer
wants to sit on in silence after the guidance ends, and today that
means a second session in Timer mode. Guided should get a Duration
like the other modes: it starts at the file's length and can't go
below it, but can go above.

## What Changes
- Guided shows the Duration row on Setup in both apps, and the hero
  time opens the same dialog, as in Timer and Box Breath.
- Duration starts at the chosen file's length. A shorter value set in
  the dialog becomes the file's length; a longer one is kept.
- With a longer Duration, the track's end does not end the session: it
  runs on in silence, and the end bell, Auto-Finish and the end of the
  countdown come at the set length. The saved session has that length.
- At the file's length nothing changes: the track's end ends the
  session as today.
- Stopwatch Mode in Guided becomes a real stopwatch, as in Timer and
  Box Breath: it counts up, the track plays, and after the track the
  session runs on in silence until the user stops it: no end bell, no
  Auto-Finish, the Duration row greyed out. Today it only counted the
  file's length up and ended there.
- Left out: remembering the longer Duration (see Decisions); a bell or
  notice when the track ends (not asked for).

## Decisions
- Nothing is remembered: every file choice (a new file, a restart, the
  widget) starts at the file's length; the longer Duration lasts until
  another file is chosen. Maintainer, 2026-12-16.
- A rename of the chosen file keeps the set Duration, and so does
  importing an opened file (the same file); choosing the same file again
  (a tap, the widget) and a delete with Undo start at the file's length.
  (my call, after review round 1)
- The dialog is Timer's hours and minutes dialog, opened at the current
  Duration. A value below the file's length snaps to the file's length
  without a message, so leaving the dialog unchanged keeps the file's
  length. (my call)
- Stopwatch in Guided works as in the other modes: Duration greyed
  out, no end, the user stops it. Maintainer, 2026-12-16 ("what else
  should the stopwatch mode do?").
- So the Guided Setup follows Timer's stopwatch rules everywhere: the
  End Bell and Auto-Finish rows grey out, the Session summary says
  "Stopwatch", the hero time isn't tappable while counting up. (my call)
- Pausing in the silence after the track and resuming doesn't replay
  the track: both apps already drop the player when it ends. Checked
  while building, with a test where it can run on the host. (my call)

## Capabilities
### Modified Capabilities
- `guided`: a guided session can be set longer than its file
- `timer`: Guided's Stopwatch Mode counts up without an end

## Impact
- Core: `guided.rs` (the choice holds the set Duration), `session/settings.rs`
  (the Guided shape knows the track's length), `session/mod.rs` (a track
  end before a longer length doesn't end the session), `preset_config.rs`
  (Duration visible in Guided)
- GTK: `src/timer/imp.rs` (Duration row and dialog in Guided, Start
  passes the set length)
- Android: `ui/main.slint` (Duration row and hero tap in Guided),
  `src/ui.rs` (dialog and Start), `src/app.rs` if a decision lands there
- Translations: none (Duration row, dialog and their texts exist in both apps)
- Data: none (nothing stored, no sync)
- Android build environment: untouched
- Docs: ARCHITECTURE.md (session shape and start), README features line on Guided if it says the file sets the length
