# Tasks: gtk-choosers-free

Base: 734c8094; suites on it: meditate-core 1703, meditate-android 369 (unchanged since their run at 734c8094), meditate (GTK) 209, green (2026-12-06).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (loaded; no Android change)
- [x] 1 Understand (said back, Janek "go" 2026-12-06; no open decisions)
- [x] 2 Propose (approved: Janek "go" 2026-12-06; pre-build agent: six questions, all answered in the files: on_changed per action, weak captures never skip writes, close while previewing tested, guided delta Linux-only, #61 overlap struck, no pop fallback)
- [x] 3 Build (gtk 221 green; clippy `-p meditate -p meditate-core --all-targets` clean)
- [x] 4 Review (four rounds, the last minor-only; /simplify twice; see below)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING #352 #360 #368 out, #61 done parts out, P14 row; OPEN-ISSUES #530 out, #554 #555 in; no other doc names the changed parts)
- [x] 6 Verify and hand over (core 1703, android 369, gtk 225; clippy `-p meditate -p meditate-core --all-targets` and the CI form clean; check-specs green; the Linux checks are widget tests (free on close, delete while previewing, picking a label); non-test lines -182 vs base; refactor package: commits after the simulated tests and Janek's go on the message)
- [x] 7 Ship (deltas merged into guided and vibration; archived; Janek "go" 2026-12-06; #555 left for later)

## Review Focus
- A rebuild fired after its page closed (an async import, a dialog answered late, an Undo toast, the Timer's Manage Bells handle): the weak handle finds nothing and does nothing -> 1.1 test.
- A rebuild fired while one runs (a row's handler rebuilding its own list): as today, the slot is borrowed shared, so a nested call runs -> 1.1 test.
- A page pushed over a chooser (bell edit page, vibration editor, sound chooser from a bell): the chooser stays alive and rebuilds on return -> existing behaviour; 2.x tests pop only the top page.
- Undo toast after the page closed: the toast lives on the window's overlay, its rebuild finds nothing -> 1.1 test, Undo still writes (existing tests).
- Preview of a deleted item that fails to delete: stopped anyway, as sounds do -> 3.x tests delete a row that exists; a failed delete changes nothing for the preview.
- A page closed while a preview plays (the common Back): the playing row's button is let go -> 2.5 and 2.6 close while a stubbed preview plays.
- A late import, rename, delete or Undo after Manage Imports closed: the write lands, its failure is told, and the Setup view's starred list updates -> 1.2 (on_changed per action, outside the rebuild).
- Strings: none.

## 1. One Rebuilder (#368, #352)
- [x] 1.1 `crate::Rebuilder` newtype (weak), `Rebuilder::new(page, build)` (the page's `destroy` handler holds the strong slot), `rebuild()`. Proof: `rebuilder.rs::a_rebuilder_lives_as_long_as_its_page` (own module) (rebuild runs while the page lives, does nothing once it is gone, a nested rebuild runs). Expected FAIL (no type) then PASS.
- [x] 1.2 All six choosers and the Timer's `manage_bells` use it; the 30-odd `if let Some(rb)` become `rebuild()`; Interval Bells' pop handler goes; guided's rebuild stops calling `on_changed` (each action calls it once, also after the page closed) and the labels rebuild after `pop()` goes; a weak capture skips only UI work, never a write or its message (the bell's Volume save holds its row weakly: it saves at the latest on unmap, while the row lives). Proof: existing suite green.

## 2. Closed pages and dialogs are freed (#352)
Each test: an in-memory DB with one item of the kind, the page pushed into a `NavigationView` (transitions off) in an unshown window, a weak ref to the page and to one row, pop, pump; both refs are gone.
- [x] 2.1 `bells.rs::a_closed_bells_page_is_freed` (also the bell edit page pushed from its row and popped)
- [x] 2.2 `sounds.rs::a_closed_sound_chooser_is_freed`
- [x] 2.3 `presets.rs::a_closed_preset_chooser_is_freed` (Manage and Save mode)
- [x] 2.4 `labels.rs::a_closed_label_chooser_is_freed`
- [x] 2.5 `vibrations.rs::a_closed_pattern_chooser_is_freed` (once idle, once while a preview plays: no motor on the host)
- [x] 2.6 `guided.rs::a_closed_guided_chooser_is_freed` (once idle, once while a preview plays: a missing file, no sound). Passed with a preview already: the page's existing hidden handler stops the player, whose end turns the button back; a mutation (handler emptied) fails it. So no `stop_when_hidden` move.
- [x] 2.7 `name_dialog.rs::a_closed_name_dialog_is_freed` (passed at once: #358/#374 made it weak already), `sounds.rs::a_closed_sound_import_dialog_is_freed`, `guided.rs::a_closed_guided_import_dialog_is_freed` (both failed: field and Import button held each other; fixed). The test closes the dialog as Escape does, then destroys its unshown window: an unshown window keeps the focus it gave a dialog's text field, which keeps even a bare dialog alive (checked with a handler-free dialog), so only a real cycle remains.
Each expected FAIL on the base (the rebuilder cycle), then PASS after the cycles found go. Found and fixed: the rebuilder (all), rename buttons holding their row (labels, sounds), buttons holding the page's toast overlay (patterns, presets, guided), `move_to` holding the row list (presets, guided), the bell edit page's unit toggle, Sound and Pattern rows and Volume save holding their own row; Interval Bells' list was freed already by its pop handler, which goes.

## 3. A deleted item's preview stops (#530)
Preview started through the row's button with the play stubbed as in `preview_button.rs` tests (no sound, no vibration); delete confirmed by emitting the dialog's "delete" response.
- [x] 3.1 `guided.rs::deleting_a_previewing_guided_file_stops_it` (drives the delete dialog with a stubbed preview button: a real guided preview would play sound, a missing file stops at once). FAIL then PASS.
- [x] 3.2 `vibrations.rs::deleting_a_previewing_pattern_stops_it` (the real chooser; the pattern's revert is timed, no motor on the host). FAIL then PASS.

## 4. Small ones (#360)
- [x] 4.1 The #360 list, each item re-checked (`let _ = populating` and `toast_slot` are also in #61; they leave it too); no behaviour change. Done: `B.3.3.B` doc, `let _ = populating` and its comment, `lookup_bell` through core's `find_interval_bell` (made pub), the double `app_outer`/`app_inner` clones, presets' one `match` on the mode with a shared `Rc<PresetConfig>` snapshot (no copy per row, one clone per tap), sounds' `SelectionContext` private, the stale B.4.5 module note, the orphan size comment, `RefCell` imported. Already gone: `toast_slot`, the chevron copies, `type Rebuilder` alias doc (went with 1.2), preset_subtitle's second "Stopwatch", volume_row's own `sound::app()`, the signal check that couldn't fire. Proof: existing suite green, clippy clean.

## Review round 1
Spec reviewer (FAIL, 1 important, 4 minor) and /code-review high (5 low):
- Fixed: the #530 tests checked only the button's revert. Both delete dialogs now take the list's `stop`, and each test counts it and checks the item was still stored when it ran; the pattern test also deletes in the real chooser (wiring). A mutation (no `stop()`) fails both.
- Fixed: the sound chooser is closed while a preview plays too, and the test database has one sound of the user's own (its delete button is in the check).
- Fixed: the Interval Bells test checks its rows are there before the pop, and uses the Timer's real start bar.
- Fixed: the bell's Volume save writes also when its row is gone (the failure goes to the page in view), as volume_row's comment says.
- Fixed: `rebuild_open_manage_bells` lets go of its `RefCell` before rebuilding.
- Fixed: test docs on the right tests, the `use` line first; proposal Impact lists core's `find_interval_bell` and `window/mod.rs`.
- First rejected, then done in round 2: the guided delete through the real chooser.
- Rejected: `stop_when_hidden` for sounds and guided (pre-existing, no failing case). On Back, the hidden handler's `stop_preview` notifies "playing" at once, which turns the button back and frees it.

## Review round 2
Fix reviewer (2 important, 1 minor) and /code-review high:
- Fixed: the guided delete runs in the real Manage Imports: Play, Delete, the response, with nothing run in between (a missing file's player would end by itself), then checks the sound slot is empty and the button shows Play; deleting the other file first leaves the slot playing. Mutations: the page's `Preview` swapped for a new one fails it, `stop` emptied fails it. The order check moved to `a_guided_preview_stops_before_its_delete`.
- Fixed: the pattern test's counted half deletes another pattern first and checks nothing was cancelled.
- Fixed: the free-on-close helper runs nothing between the push and the pop, so a preview started in the push still plays as the page goes.
- Noted: the guided and sound close-while-previewing cases can't tell whether Back's stop or the player's own end freed the button: a missing file's player ends during the settle after the pop (an emptied hidden handler still passes). They still prove the page and its rows go. The pattern case is exact (its revert is timed).
- Rejected: a test for the bell Volume save with its row gone. No path reaches it: unmap saves the pending level and cancels the timer while the row lives; the branch only keeps the write if that ever changes.
- /code-review round 2 (no blocking bug; five low), all rejected:
  - Undo toasts holding their page's overlay: bounded, not growing. The round-1 reviewer read libadwaita 1.7: a toast's timeout runs on an overlay out of the window, and disposing the overlay dismisses it, so the pair goes within 5 s.
  - Opening Manage Imports no longer refreshes Setup's guided list: a sync pull already marks Setup (`data_changed` -> `mark_stale`), and Setup re-reads as it shows again; the call on open wrote nothing.
  - `stop` on the two delete dialogs: the pattern list needs a closure anyway (its play slot), and the count in the tests needs the seam.
  - The guided delete test runs core's delete against the real guided folder: the made-up ids ("guided-a") match no file, and nothing is created there.
  - `&preset.name.clone()`: the clone is needed, because the closure in the same call takes `preset` (a borrow would not compile).
- No round 3: the fixes after round 2 are tests and the test helper only.

## /simplify (four angles)
Done:
- A preview knows its own stop (`Preview::new(stop)`): `stop()`, `stop_if()` and `stop_when_hidden(page, preview)` run it themselves, after letting go of the state (the stop may report the player's end, which reverts). The `stop` parameters leave `add_preview_button`, `preview_button_for`, `stop_when_hidden` and the three delete dialogs; each #530 line is `preview.stop_if(&uuid)`; sounds and guided stop through `stop_when_hidden` too (Back stops only their own preview, as before in effect). The icon names live once (`PLAY_ICON`, `STOP_ICON`).
- The toast overlay is no longer passed through rows: a button finds its page's overlay when clicked (`db::page_overlay`, which `post_toast` uses too). No weak captures of it remain.
- Guided: one `changed` (the page's rebuild, then the host's refresh) instead of `rebuilder` + `on_changed` at seven places.
- `Rebuilder` built with `Rc::new_cyclic` (no `OnceCell`); choosers chain `Rebuilder::new(..).rebuild()`.
- `NameRow::enter_taps(&button)` (weak) for both import dialogs.
- Tests: `gtk_test::{widgets_in, settle}` replace name_dialog's copies; `recording_preview`, `start_preview`, `page_anchor` shared; each list has one chooser test (wiring) and one "stops before its delete" test (another item's delete leaves it, its own stops while still stored); the sound delete test drives the dialog instead of reading its source.
Skipped:
- `&preset.name.clone()` -> `&preset.name`: does not compile (the same call moves `preset` into the closure).
- `gtk_test::respond` in the guided chooser test: it settles first, and that test must run nothing between Play and the response (a missing file's player would end by itself).
- A `write_ok` without anchor for the bell Volume save's gone-row branch: more code for a branch no path reaches today.
- The import `store` keeps taking the button: it is held by the button's own click, so it can't hold the button.

## Review round 3 (on the /simplify changes)
Fix reviewer (1 important, 1 minor):
- Fixed: `leaving_a_page_stops_its_preview` tapped the preview off itself before the hide (the new `start_preview` already taps once); the second tap goes, and an emptied `stop_when_hidden` now fails it.
- Fixed: the sound list's row wiring: `the_sound_delete_stops_its_preview_first` first deletes the playing "My Chime" in the real chooser (Play, Delete, response, nothing run in between) and checks the slot is empty and the button shows Play.
- /code-review round 3 (one, pre-existing): a label chooser pushed onto the Log edit dialog's view held that view (rebuild and row handlers), and the view held the chooser, so closing the dialog over the chooser kept both. Fixed: the chooser holds nothing of its view, rows look it up when tapped (`labels.rs::pick`); proof `labels.rs::a_label_chooser_goes_with_its_view` (FAIL then PASS). The real Log dialog still keeps both through its own Label row (#554). The Log dialog's own Label row holding its view is outside this change: OPEN-ISSUES #554.

## Review round 4
Fix reviewer: PASS, three minor, all fixed (minor-only: no further round):
- `pick` had no test: `labels.rs::picking_a_label_closes_its_chooser` (a label tapped in a chooser on a view nested in another: picked, the inner view back on its page, the outer untouched); a mutation without the pop fails it.
- The round-3 note and the test's doc said the Log dialog is freed now: reworded (the chooser holds nothing of its view; the dialog's own cycle is #554).
- The sound delete test checks the preview plays before the delete.
/code-review round 4: no important finding, three low:
- A name with "&" or "<" shows blank in the choosers (pre-existing, outside the approved proposal): OPEN-ISSUES #555; asked at the hand-over whether it rides along.
- Rejected: Interval Bells rebuildable during its pop slide: it touches only its own detached rows; the page is freed once the slide ends (2.1 test).
- Rejected: the delete tests run against the real data folders: core names files by uuid, the sound ids are fresh uuids and the guided ids ("guided-a") can never be one, and the tests create no file there.
Review rounds end here (round 4 minor-only).

## /simplify again (after round 4)
Done: `gtk_test::{row, nav_view, respond_now, delete_while_previewing}` (the three chooser delete tests, the label tests and `chooser_host` use them); the sound test's sounds under fixed ids ("gong-a", no real file has one); the preview tests count through `recording_preview`; labels' `SelectionContext` (two fields, one caller) goes for plain parameters.
Skipped: one shared "look the view up" helper for every chooser (altitude): only the label chooser opens on a view that can go before the window, and guided keeps its view on purpose as the anchor of its async pick.

## Hand-over
Hardware checks: REFACTORING.md "Hardware tests after the refactoring", the gtk-choosers-free line (Librem 5, pattern delete while it vibrates).

Proposed commit message:

    gtk, core: choosers that free themselves, previews that stop on delete (P14 part 2)

    Every Linux chooser page (Interval Bells and a bell's edit page,
    sounds, presets, labels, patterns, guided files) and the import
    dialogs stayed in memory after closing: their rebuild held itself,
    and rows held their page. One weak Rebuilder that the page owns,
    rows that look up what they need when tapped, and a preview that
    knows its own stop free them (#352, #368, #360).

    Deleting a guided file or a pattern while it previews stops the
    preview first, as the sound list and the phone do (#530).
