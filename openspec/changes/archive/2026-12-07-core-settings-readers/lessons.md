# Lessons: core-settings-readers, four review rounds (2026-12-07)

## What happened
The approved plan said: on a failed settings read the Timer page "keeps what it shows" and says so. Building that in both apps grew machinery to keep the page's copy consistent: a mode switch that springs back (with a recursion guard and a "nothing shown yet" case), which mode the preset rows belong to, when an open Undo is dismissed or committed, dirty marks, a first-load guard for Start, widget starts that check the switch landed. Every review round found new cases of the same kind (round 1: 11, round 2: 12, round 3: 9, round 4: 12), each a combination of these pieces with a failure in between. Round 4 found a write from a failed read (a failed restore of the remembered Guided file, then the remember write stores "" over it).

## The class
The page's copy of the settings was used for decisions (Start's length, Stopwatch, pattern; the preset snapshot; the remember writes), so the copy had to stay right through every failure. Every way to keep it right was another state to get wrong.

## The rule that removes the class
1. The database is the only truth. Start, "Save current setup", a preset's Undo snapshot, every step and edit, and the remembered mode and file read what is stored themselves; a failed read writes nothing and says so. (Core: `current_setup`, `SessionShape::from_db`, `SessionSettings::from_db`, `edit_breathing`, the slot writer, all returning `Result`.)
2. The page is display only. A failed load says "Settings can't be read" and loads again at its next occasion; it never needs to be consistent, because nothing decides from it. No spring-back, no per-list mode bookkeeping, no first-load guards, no order games with Undo.

## For next time
- Before building "keep the UI consistent on failure", ask whether anything decides from the UI's copy. If it does, move the decision to a read of the store first; then the UI only has to say the failure.
- A review round that finds new combinations of the same pieces (not new pieces) is the signal to change the design, not to add a guard.
