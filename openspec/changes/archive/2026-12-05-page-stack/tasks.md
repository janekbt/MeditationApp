# Tasks: page-stack

Base: 7c3b81c6; suites on it: meditate-android 323, green (2026-12-05). Core and GTK untouched by this change (Android only).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back: part 2 without the ring, #458 already done by ring-steps; Janek "Go" 2026-12-05)
- [x] 2 Propose (approved: Janek "Go" 2026-12-05, with the pre-build calls in Notes)
- [x] 3 Build (host 327, both clippy forms clean, emulator checked)
- [x] 4 Review (five rounds: reviewer + `/code-review high`; /simplify after round 4, round 5 on its changes found nothing new)
- [x] 5 Specs, docs, list (REFACTORING P12 row + two hardware checks; OPEN-ISSUES #472 out, #549 in; bells delta for the renamed test; check-specs green on the change, the living bells spec until the archive merge)
- [x] 6 Verify and hand over (refactor: emulator checks before and after /simplify; host 327, both clippy forms clean; hardware-only checks in REFACTORING.md; G2 -> OPEN-ISSUES #550 as decided by Janek: the wait for a guided file moves into the session screen, next change)
- [x] 7 Ship (deltas merged into appearance and bells, archived, check-specs green; Janek "go" on the commit message 2026-12-05)

## Review Focus
- Two pages open where the lower one was opened by Rust and the upper by Slint (Setup's Bells row, then Interval Bells): Back closes in the right order; the start bar's delayed close empties the stack only while the running screen is up.
- A page opened twice (a second tap during the slide): one stack entry, one close.
- A page closed by Rust while not on top (a save path closing a page under another): it leaves the stack, the one above stays.
- Session and Bells page closes still stop previews and refresh the Setup rows (#20), from the back arrow, Back and the start bar.
- Edit Session: Back while the date or time popup is open, while the label chooser is open, and after Save; the date and time popups and the label chooser still draw over Edit Session.
- A focused field on a page under the one that closes; the running note's release before the end buttons still commits the typed text.
- A page sliding in from fully closed: no blank first frame with `visible` gated on its offset; Diagnostics still opens scrolled to the newest entry.
- The running screen and the dark system-bar flip (`light-bars`) with the bars now under it.
- Another language: none (no text changes).

## Notes
- Pre-build questions (fresh agent, 2026-12-05), my calls:
  - Two layers: `close_page(ui, Page)` only takes the page off the stack, sets its flag and lets go of the focus; each back or Cancel callback keeps its side effects (Local Folder's back goes up a folder first, choosers stop previews, Diagnostics drops its text, Preferences clears the typed password) and ends in `close_page`. Back invokes the top page's callback; Save and pick paths call `close_page` directly, as they close today.
  - The widget start stops every preview once and calls the plain `close_page` for every open page, top first (never Local Folder's back, which would stay in a subfolder); it also drops Edit Session's half-edited session and hides the keyboard, which today's path leaves behind.
  - The focus is let go on open and on close (the label chooser, Duration, Date and Time opened from Edit Session today release the note themselves). One `public function let-go()` on the window gives the focus to `root-focus`; the in-page `edit-note.release()`/`running-note.release()` calls use it; `release-note()` and its test (`app.rs` ~5192) follow. StepperRow's and RevealStepper's `release()` stay (a row sliding shut, shared-rows).
  - Edit Session and the running canvas keep their tab gate next to the offset gate (`nav-page == 2 && edit-session-offset > 0px`); T5 accepts that.
  - The AppBar and NavigationBar move up to just before Edit Session; the date and time PopupWindows, the filter sheet, the Duration dialog and the label chooser keep drawing over it.
  - The stack is generic in `app.rs` (`PageStack<P>`) so the host tests don't need the Slint enum.

## Tasks
- [x] T1 `back_closes_the_page_opened_last` (new, host): the stack in `app.rs` keeps open order, opens a page once, closes one page wherever it sits, and Back takes the top. FAIL first.
- [x] T2 `a_widget_start_closes_every_open_page` (new, host): emptying the stack returns every open page, top first; `close_transient_overlays` closes through it and names no page flag. FAIL first.
- [x] T3 `back_runs_each_pages_own_close` (new, source): `on_back_pressed` asks the stack for its top and calls one exhaustive match that invokes each page's own close callback; no `set_*_page(` inside the Back handler; the vibration editor's Cancel stops every preview; Session and Bells get close callbacks Slint and Rust share. Replaces `back_from_the_interval_editor_cancels_it`. FAIL first.
- [x] T4 `every_page_close_lets_go_of_focus` (new, source): closing a page goes through one Rust function that hands the focus to the window's focus scope; no `release-*-inputs` helper, no `edit-note.release()`/`changed preferences-page` focus code left; NoteField has no `release()`. FAIL first.
- [x] T5 `closed_pages_are_not_drawn` (new, source): every page root and the running canvas set `visible:` from their own offset being above 0px. FAIL first.
- [x] T6 `full_screen_pages_cover_the_bars` (new, source): the AppBar and NavigationBar are declared before the Edit-Session overlay and the running canvas, and carry no `visible:` on `running-page` or `edit-session-page`. FAIL first.
- [x] T7 #471 pages half, no behaviour, compiler and T8: AppBar's inner Rectangle, its one Log-only block, the sync state as a Slint enum, NavigationBar without `selected-icon`; StartBars' shared bindings once; `changed width` on the window for `window-resized` (watcher removed); Box Breath's halo and dot in one animated item; one `short` property for the running page; Recovery's Wipe sets only its confirm; interval-bell delete confirm through Rust like the bell delete. Existing tests that match the old text are updated, not weakened.
- [x] T8 Emulator (MCP build): each page opened and closed by its arrow and by Back, in stacks (Bells > Interval Bells > editor > pattern chooser > vibration editor; Edit Session > labels; Preferences > Diagnostics; Manage Imports > Local Folder); a typed field then Back; a session from a start bar and Stop; Edit Session open and Save with screenshots mid-slide; Box Breath running; Recovery Wipe; interval-bell delete.
- [x] T9 Docs: REFACTORING #404, #417, #464, #460 focus half, #471 pages half, #458 (done by ring-steps) in the P12 row; OPEN-ISSUES #472 out of GG; check-specs.

## Build notes
- T1, T2 failed against a stub (no stack), then passed. T3-T6 failed for the right reason (no `let-go`, no `visible` per page, bars declared after Edit Session, Back's page list), then passed.
- Old tests moved to the new shape, none weakened: `closing_a_page_releases_its_note` folded into T4 (background taps counted there), the interval and vibration editor release checks, `preferences_let_go_of_the_text_fields`, `log_edit_saves_the_session_it_opened`, the notification tap, `slide_in_pages_swallow_taps` (window 600 to 800 chars: the running canvas gained its `short` property), the interval-bell delete checks.
- `PageStack` derives `Default` (clippy asked for it over a `new`); the test enum derives it too.
- T7: StartBars take one `StartState` struct the window builds once; the sync tone is a Slint `SyncTone` enum with one Image for its three icons; the Log's Add and Filter share one `if`; NavigationBar items without `selected-icon` (Material falls back to `icon`); the watcher is `changed width`/`changed height` on the window; Box Breath's dot sits centred inside its halo, one `animate x, y`; `running-canvas.short`; Wipe Local sets only its confirm; the interval-bell delete keeps its uuid in Rust (`interval-bell-delete-tap`/`-confirm`), kept for a retry like the bell delete. VerticalSpinBox's missing release (#460) needs nothing: its two dialogs are `if`-built, so they drop their field when they close.
- Host 327 green; clippy clean for the Android target and the host (`--lib --tests -D warnings`).
- T8 emulator (MCP build, Russian): Bells > Interval Bells > editor (a focused number) > bell chooser: the field let go when the chooser opened, Back closed chooser, editor, Interval Bells, Bells in that order; a closed page is gone from the element tree. Edit Session caught mid-slide over both bars (they stay under it); Back from its label chooser kept Edit Session with its edits, the second Back closed it. Preferences > Diagnostics (opens at the newest entry), Back twice. Session page start bar: the running screen covers the bars, the Session page is closed behind it, Back is swallowed, Discard returns to Setup. Box Breath: the dot sits centred on its halo on the path. Interval-bell delete: Cancel keeps the bell, Delete removes the tapped one. Manage Imports and Local Folder (Back goes up a folder first, then closes). Preset chooser. Bells > Interval Bells > editor > pattern chooser > vibration editor: Back closes only the editor; four more Backs close the rest. Not reached: Recovery's Wipe (needs a recovery state; one line, Wipe now sets only its confirm).

## Review round 1 (reviewer + `/code-review high`)
- R1 (both, important): while the running screen or Edit Session slides in (300 ms), the uncovered left of the NavigationBar (and the AppBar's + during the first part) still took taps: a tab switch hid the page still opening (Edit Session left on the stack on Timer, a session with its screen hidden), and + turned an edit into an Add. Fixed: one `TouchArea` over both bars while `running-page || edit-session-page`, declared after the bars and before both pages; asserted in `full_screen_pages_cover_the_bars`.
- R2 (reviewer, important): nothing proved that a widget start and a start bar's session empty the stack. Fixed: `a_widget_start_closes_every_open_page` now also asserts `close_transient_overlays` -> `close_all_pages`, the `close-pages` handler and the start bar's Timer.
- R3, R4 (both, minor): the Page comment sat on SyncTone; an orphan comment above `action-tap`. Fixed.
- R5 (both, minor): `#[derive(Default)]` forced `P: Default`. Hand-written `Default`, the test enum without it.
- Set aside, code-review "close_all_pages skips each page's own close" (pre_existing): on purpose (Notes): Local Folder's back would stay in a subfolder over the session. What stays behind is the Diagnostics text and the interval editor's working bell until their next open, which resets both, as on the base.
- Set aside, code-review "open of an open page keeps its place" (nit): z-order is the declaration order, so moving it to the top would make Back close a page that is drawn under another; nothing re-opens a page from above it today, and a double tap leaves it on top already.

## Review round 2 (fix review + `/code-review high`)
- F1 (reviewer, important): the blocker sat before the Session, Bells and Interval Bells pages, so their start bars stayed live while the running screen slid over them: a second tap on Start paused the new session, a tap on the time opened Custom Time over the running screen (on the base too). Fixed: two blockers, `if root.edit-session-page : TouchArea {}` after the bars and `if root.running-page : TouchArea {}` right before the running canvas, both asserted in `full_screen_pages_cover_the_bars`.
- F2 (reviewer, minor): the R2 asserts had not landed in `a_widget_start_closes_every_open_page` (the edit ran in a call the memory guard stopped). Moved there now.
- C1 (code-review, pre_existing): the same start-bar slide window as F1; fixed with F1.
- C2 (code-review, pre_existing): a widget start with Preferences open kept a typed, unsaved password for a later Save of another field. Fixed: `close_transient_overlays` runs Preferences' own back (it clears the password) next to Edit Session's Cancel; asserted in `a_widget_start_closes_every_open_page`.
- C3, C4 (code-review, nits): the stale "in-out" comment on `interval-bells-page`; Edit Session's label row let go itself although `open_page` does. Fixed.
- Host 327 green; Android-target clippy clean.

## Review round 3 (fix review + `/code-review high`)
- Reviewer: PASS, no findings.
- G1 (code-review, important): the two blockers checked only their page flag, while their pages draw only on one tab; a Guided session that started late while the Log was showing left the whole app dead (Edit Session visible but untappable, Back discarding its edits). Fixed: `edit-session-page && nav-page == 2`, `running-page && nav-page == 0`, as the pages' own `visible`; asserted in `full_screen_pages_cover_the_bars`.
- G2 (code-review, pre_existing, for Janek): a Guided session that starts late (file still opening) while Preferences, Manage Imports, the preset chooser or Local Folder is open runs under that page; the start bar's close covers only the three start-bar pages. Same on the base. Not fixed: closing pages at a session start would also have to decide what happens to an open Edit Session on the Log, which the proposal doesn't cover. Brought to Janek at hand-over.
- G3 (code-review, nit): StartBar's doc comment sat on the new struct. Fixed.
- Host 327 green.

## Review round 4 (fix review + `/code-review high`)
- Reviewer: PASS, no findings.
- Set aside, code-review "the covered bars are reachable by TalkBack or a hardware keyboard" (important as filed): Slint's Android backend passes no accessibility tree to Android (#476), so TalkBack reaches nothing in the app; the Session, Bells and Interval Bells pages have always covered the bars the same way, and Back/the blockers handle touch.
- H2 (code-review, nit): with the bars no longer hidden, a busy sync spinner kept animating under the running screen. Fixed: the spinner is left out while the running screen fully covers the bars.
- H5 (code-review, nit): the start-bar Timer's comment said "the page"; every open page closes. Fixed.
- Set aside again: `close_all_pages` skipping each page's own close (round 1), G2 (round 3, for Janek).
- Round 4 minor only: no fifth round (feedback rule). Host 327 green.

## /simplify (four angles), after round 4
- S1 (reuse + altitude): `close_transient_overlays` named Edit Session and Preferences by hand, a page list again, and the start bar's close and the widget start skipped every other page's own clean-up (Diagnostics text, the interval editor's working bell, Manage Imports' preview). Done: `close_all_pages` closes every open page through its own close (`back_page`), top first, Local Folder forgetting its subfolder first so its back closes; the two special cases are gone. `PageStack::take_all` went with it.
- S2 (altitude + efficiency): the tab check for Edit Session and the running screen was written in five places, and the bars kept drawing under a page lying fully over them (a busy sync spinner spinning unseen, also under Edit Session). Done: `edit-session-drawn` and `running-drawn` once; the pages, both blockers and `bars-covered` read them; both bars `visible: !root.bars-covered` (hidden only once fully covered, never during a slide); the spinner's own guard is gone.
- S3 (simplification): `PageStack::open`/`close` returned a bool only to skip setting a flag to its own value. Dropped.
- S4 (reuse + simplification): Preferences' Save and Test called `root-focus.focus()` by hand: now `root.let-go()`.
- S5, S6 (simplification): the unused `edit-note :=` id dropped; `close-pages` declared next to `open-page`/`close-page`.
- Noted, nothing to do: a widget start grabs the focus once per closed page (rare path, harmless).
- Host 327 green; clippy clean for the Android target and the host.

## Review round 5 (after /simplify: fix review + `/code-review high`)
- Reviewer: PASS, no findings. `/code-review`: no new bug; two pre_existing:
  - G2 again (for Janek).
  - Back with Edit Session's date or time picker open: checked on the emulator, on the base APK (7c3b81c6) as well as this change: Back reaches no handler and Android sends the app to the background. Not caused here; OPEN-ISSUES #549 in GG next to #479 (part 3 works on those pickers).
- Emulator after /simplify (MCP build): Edit Session fully in: the bars are gone from the element tree (hidden once covered).
- No sixth round.

## Line count (non-test, vs 7c3b81c6)
- main.slint 7723 -> 7682 (-41), ui.rs 8946 -> 8945 (-1), app.rs non-test 1042 -> 1066 (+24, the page stack): about -18.
