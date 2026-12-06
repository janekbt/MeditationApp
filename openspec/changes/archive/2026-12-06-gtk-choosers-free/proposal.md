# GTK choosers that free themselves (P14 part 2)

## Why
On Linux every chooser page (Interval Bells and a bell's edit page, sounds, presets, labels, patterns, guided files) keeps itself alive after it closes: its list rebuilder holds a strong reference to itself, and some row handlers hold their own row or page. Every visit adds a page, its rows and preview players to memory, which grows over a long day on the Librem 5 (REFACTORING #352, #368). Deleting a guided file or a pattern while its preview plays keeps it playing (bug #530). Small cleanups in the same files ride along (#360).

## What Changes
- One `crate::Rebuilder` type: rows, dialogs and the Timer hold it weakly, the page holds the only strong one, so a closed page is freed with its rows. `rebuild()` replaces the 30-odd `if let Some(rb) = rebuilder.borrow().as_ref() { rb(); }`. Interval Bells' pop handler that drops the rebuild by hand goes (the page is freed instead).
- A handler that holds a widget weakly skips only its UI work when the widget is gone, never its write or its error message (upgrade inside the closure, as `volume_row.rs` does, not a `#[weak]` that skips the whole closure).
- Every other cycle that keeps a closed page, row or dialog alive goes (`#[weak]` / `downgrade`): a handler holding its own row or page, the bell edit page's Delete and Volume save, a preset row's `move_to` holding the row list, and whatever the free-on-close tests find.
- The guided rebuild no longer calls `on_changed`; each action calls it once itself, so the starred list rebuilds once per action (#368) and still updates when the action lands after the page closed (a late import, an Undo). After creating a label the chooser is popped, and the rebuild after `pop()` goes.
- #530: deleting a guided file or a pattern that previews stops the preview first and turns its button back, as the sound list does.
- #360: the listed small cleanups in `presets.rs`, `bells.rs`, `sounds.rs`, `preset_subtitle.rs`, `volume_row.rs` (each re-checked against the code; ones already gone are noted in tasks.md).
- Left out: rebuilding every chooser when it shows again (as Interval Bells does): would change what the user sees; not needed to free the pages.

## Decisions
- Say-back approved (Janek "go", 2026-12-06).
- The page owns its rebuild through its own `destroy` handler (my call: no `unsafe` `set_data`, and nothing else needs a strong reference).
- A handler on a widget inside the page holds the page's other widgets weakly and upgrades them as it fires: it can only fire while the page lives, so nothing is skipped. Closures kept outside the page (dialogs, toasts, the editor's Save) hold them strongly (my call).
- Interval Bells' pop handler goes without a fallback: the 2.1 test proves the page is freed (my call).
- #360 parts already done (`let _ = populating`, `toast_slot`, `volume_row`'s own `sound::app()`) leave REFACTORING.md from #360 and #61 both (my call).
- Leaks are proven by widget tests (a closed page, a row of it and a closed dialog are freed), not by spec requirements: nobody sees them (my call, formats.md).

## Capabilities
### Modified Capabilities
- `guided`: deleting a previewing file stops its preview on Linux.
- `vibration`: deleting a previewing pattern stops its preview on Linux.

## Impact
- Core: `Database::find_interval_bell` made public (the bell edit page reads one bell, #360).
- GTK: `main.rs`, `rebuilder.rs` (`Rebuilder`), `window/mod.rs` (hands Manage Bells' rebuild to the Timer), `name_dialog.rs` (test), `bells.rs`, `sounds.rs`, `presets.rs`, `labels.rs`, `vibrations.rs`, `guided.rs`, `timer/imp.rs` (`manage_bells`).
- Android: none (the phone already stops a guided preview on delete and has no such cycles).
- Translations: none.
- Data: none.
- Android build environment: untouched.
- Docs: specs `guided` and `vibration` (deltas); REFACTORING.md (#352, #360, #368 out, P14 row); OPEN-ISSUES.md (#530 out of MM, and the "plausible" #352 note).
