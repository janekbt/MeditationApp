# Tasks: shared-rows

Base: 696ac7fd; suites on it: meditate-core 1684, meditate-android 317, meditate (GTK) 200, green (run on this exact tree right before the P11 commit, 2026-12-04).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand (said back: P12 in three parts, Janek "Go" 2026-12-04; create rows like Linux, greyed header dims the whole row)
- [x] 2 Propose (approved: Janek "Go" 2026-12-04, with the pre-build calls in Notes)
- [x] 3 Build (android 323, both clippy forms clean, emulator checked)
- [x] 4 Review (three rounds: reviewer + `/code-review high`; round 3 minor only; `/simplify` done)
- [x] 5 Specs, docs, list (check-specs green; REFACTORING P12 row and two hardware checks; OPEN-ISSUES #463 out, #476 narrowed)
- [x] 6 Verify and hand over (refactor: emulator checks after /simplify too; android 323, both clippy forms clean; hardware-only checks in REFACTORING.md; commit message below, waiting for Janek's go)
- [x] 7 Ship (delta merged into appearance, archived, check-specs green; Janek "Go" on the commit message 2026-12-04)

## Review Focus
- Reveals nested in a group (Starting Bell > Preparation Time, the Bells group's rows): one coherent slide, no two-phase collapse; the group still measures a nested reveal through `preferred-height`.
- A list with only the create row (no labels, no patterns): no divider under it; a list whose first row is a library row.
- A drag from one list dropped on another (a preset onto the starred guided list): nothing moves, as today (`drag-index` stays -1 there).
- The Switch moved into SwitchRow on the interval-bell row: the Rust reload guard still swallows the echo of a reload; a dimmed (pulled, Stopwatch) row still takes no tap.
- Another language: German and Russian at 360 px for the create rows, the header subtitles and the Volume reveal; the five changed msgids and three new ones in all nine `.po` files, `msgfmt --check`.
- TalkBack names: the star's name follows its state (Star / Unstar), Play follows the preview (Play / Stop).
- A swatch's name in another language; System only shown where the phone has a scheme.
- Rows without a subtitle, a library row with no preview (labels) or no edit (labels, Manage Imports).

## Notes
- Pre-build questions (fresh agent, 2026-12-04), my calls: "Import sound" is the fifth "…" text and a CreateRow; interval-bell row dims header only, edit and Delete stay; stars via `checked`; labels keep the X; check slot only where a list selects; swatches named; window state Rust reads back stays. The headers of ExpanderGroup and ExpanderRow already are SwitchRow; the only literal 0.38 left is PaleNumber's (same value as `disable-opacity`).

## Tasks
- [x] T1 `every_reveal_is_measured` (new): `component Reveal` holds the only `animate reveal`; its height comes from its content's `preferred-height`; no `full-height` is left; ExpanderRow, ExpanderGroup, RevealChooser, RevealStepper and RevealVolume use `Reveal`; RevealStepper no longer repeats StepperRow's properties beyond what it forwards. FAIL first.
- [x] T2 `one_switch_header` (new): `Switch {` occurs once, in SwitchRow; ExpanderGroup and ExpanderRow embed SwitchRow; SwitchRow dims at `MaterialPalette.disable-opacity`; no literal `0.38`; `component CompactToggle` is gone and ModeToggle has the equal-width flag. FAIL first.
- [x] T3 `every_create_row_is_one_row` (new): `component CreateRow` shows `add.svg`; the five lists use it; no `@tr("Create` or `@tr("Import sound` text ends in "…"; no `text: "+"` outside a TonalButton. The five msgids in the nine `.po` files lose "…". FAIL first.
- [x] T4 `library_lists_share_one_row` (new): `component LibraryRow`; bell sounds, patterns, labels and Manage Imports use it; no `if item.selected` check left in a chooser. FAIL first.
- [x] T5 `reorderable_lists_share_one_row` (new): `component ReorderRow`; the four reorderable lists use it; `can-drop` only inside RowDrop; `preset-drag-data`/`preset-drag-uuid` renamed to `drag-data`/`drag-key` (Slint and `ui.rs`). FAIL first.
- [x] T6 `every_icon_button_has_a_name` (new): every `IconButton {` sets `tooltip:`; no star built from a TouchArea and an Image; each accent swatch has `accessible-role: button` and a translated `accessible-label`; "Add Session", "Filter Sessions", "Main Menu" in the nine `.po` files from GTK's. FAIL first.
- [x] T7 #461 and #471's component half, no behaviour, no test (compiler and T8): HorizontalDivider for the static lines; a section heading and an eyebrow component; `Tr` calls for copied texts and `Tr.start-session`; MenuItem from `@material`; ConfirmDialog's buttons once; PageHeader's one IconButton; PreviewPill without its Play label; window properties nothing reads (Rust-read state stays); the four Rust-only callbacks only if `save_tap` becomes a plain function cleanly, else kept with the reason here; `value-text` defaults; "Converting… {}%" once; BoxedList's doc; stale comments in the touched code. Existing tests that match the old text are updated, not weakened.
- [x] T8 Emulator (MCP build), German and Russian at 360 px: Setup (all three modes: expanders, Starting Bell > Preparation, End Bell greyed in Stopwatch, Volume reveal), Bells, Interval Bells (create, a row's switch on and off), Labels, bell and pattern choosers (preview, check, edit), preset chooser (Save and Manage, drag, star), Manage Imports (drag, star), Local Folder star, Log app bar. Same look as before except the decided changes; drags, stars and switches work.
- [x] T9 Docs: REFACTORING #453, #467, #460 reorder half, #461, #471 component half marked done in the P12 row; OPEN-ISSUES #463 out, #476 narrowed to the missing accessibility bridge; check-specs.

## Build notes
- T1-T6 written first: all six failed for the right reason (missing Reveal, CreateRow, LibraryRow, ReorderRow; a second Switch; unnamed IconButtons), then passed.
- T4 changed before building: Manage Imports and Manage Presets are reorderable rows with a star, so they use ReorderRow plus the shared `LibraryButtons` (Play, Edit, Delete); LibraryRow (with divider, tap and check slot) is the three choosers. Test counts 3 LibraryRows and 3 LibraryButtons.
- T5's `preset-drag-` check narrowed to the two callbacks: `preset-drag-index` is the preset chooser's own drag state.
- T6: also the PageHeader back arrow ("Back", new string), the Log card's and interval bell's Delete. Accent names go through `Tr.accent-name(key)` with the key from `theme::accent_key` (one list in Rust); the swatch model became `AccentSwatch { color, name }`.
- T7: 26 static dividers to HorizontalDivider; 13 headings to SectionHeading (a WrapText, so a long German heading wraps), 5 eyebrows to Eyebrow; Tr defaults; MenuItem from `@material`; PageHeader one IconButton; the stop/save-end/add callbacks gone (Rust calls `apply` directly); about 75 stale comment blocks rewritten (phase tags, "lands later", split docs, the far snackbar note moved to its element).
- Kept, with reasons (shown at hand-over):
  - `save-tap` stays a window callback: its closure holds the Log state clones that #421 (P13) removes; making it a function now means threading those through.
  - PreviewPill's Play label is not dead: the lead-in Test pill toggles Play / Stop.
  - ConfirmDialog builds its buttons in two layouts: Slint's grid cells need constant row/col, so one set of buttons for both arrangements would be hand-positioned, longer than the copy.
  - Window properties Rust reads back (`ie-sound-uuid`, `ie-pattern-uuid`, `delete-label-id`, `guided-duration-secs`, `filter-label-id`) stay; `guided-duration-secs`' comment fixed.
- Older tests updated to the shared parts, intent kept: bell sounds and patterns (LibraryRow fields), long names (LibraryRow wraps and grows; ReorderRow counts as a ListRow), growing rows (6 ListRows), interval-bell switch (SwitchRow), page header (one IconButton, Back or Cancel), preset highlight (`fill`), Stats toggle (`equal-width`), PaleNumber alpha, the Experimental heading count, the session-end taps (`apply`).
- T8 (emulator, Russian then German): Setup in all three modes, Bells (Starting Bell revealed with Type, Sound, Volume, Pattern, nested Preparation; End Bell greyed in Stopwatch, whole row), Interval Bells (create row, a switch off and on stays as tapped, Delete named), label chooser (create row, fixed check slot, X, a pick), sound and pattern choosers (Play turns to Stop, check, Rename / Edit), preset chooser (Manage: star off and on, Rename, Delete; Save: create row, a tap asks to override), Manage Imports (empty: create row alone, no divider), Local Folder star (accent when starred), Log app bar names, Stats eyebrows, accent swatches named in Russian. Not reproducible on the emulator: dragging a row (Slint's MCP drag is one quick swipe, which the page takes as a scroll; the handle needs a short hold) and a larger system font (Slint ignores the font scale), so the drag goes to the hardware list; the reveal measures its content either way.
- An emulator slip while testing: a tap by index on a closed page opened Delete All Sessions; cancelled, nothing deleted.

## Review round 1 (reviewer + `/code-review high`)
Fixes:
- R1 (reviewer, IMPORTANT) scenario tests too loose: `one_switch_header` now checks both dimmed texts, the Switch's `enabled`, ExpanderGroup passing `enabled`, the End Bell's gate; `every_icon_button_has_a_name` the Star / Unstar binding, `c.name` on swatches, and every `theme::ACCENTS` key in `Tr.accent-name`; `every_create_row_is_one_row` the normal colour; `every_reveal_is_measured` the wrapping Volume title.
- C1 (code-review, IMPORTANT) a greyed Switch was dimmed twice (row opacity on top of Material's disabled colours), nearly invisible on an interval bell that can't ring: the Switch now shows only its own disabled look; title and subtitle dim. Assert in `one_switch_header`, FAIL then PASS.
- C3 (code-review, pre-existing) a closed reveal stayed in the accessibility tree (moot on Android today, see round 2): `Reveal`'s body is `visible` only while open. Assert in `every_reveal_is_measured`, FAIL then PASS.
- C4 (code-review) a screen reader would stop twice on a create row (moot on Android today): the inner text has `accessible-role: none`. FAIL then PASS.
- C5 (code-review) a row without a handle still took a drop and faded on a stale drag index: RowDrop and the fade only on reorderable rows. FAIL then PASS.
- R3 (reviewer) the accent log line spelled out the key by hand: `theme::accent_key`.
- C7 (code-review) the Stats toggle test matched exact indentation: it reads the toggle's block.
Not fixed, shown to the maintainer:
- R4 / C6 Manage Presets' Rename and Delete sit 4 px closer (LibraryButtons has the choosers' spacing 0): one spacing for every list.
- R2 / C2 "Converting… {}%", "Testing…", "Syncing with Nextcloud…" keep "…" (REFACTORING #467 recorded them as the accepted progress form): question to the maintainer.

## Review round 2 (reviewer + `/code-review high` on the round-1 fixes)
Fixes:
- S1 (reviewer, IMPORTANT) Slint's Android backend has no accessibility bridge (no accessibility code in `third_party/i-slint-backend-android-activity`): TalkBack reads nothing inside the app. The spec requirement now says the names and actions are set, ready for when the backend passes them on; #476 stays open in OPEN-ISSUES for that.
- S2 (reviewer, IMPORTANT) the spec, proposal and test comment still said the switch dims with the row: reworded to what C1 built (title and subtitle dim, the switch in its disabled colours); shown to the maintainer.
- S3 (reviewer) nothing pinned that the row itself has no opacity: `one_switch_header` counts two `opacity:` in SwitchRow. Passed at once (the code was right); putting `opacity: root.dim` back on the Switch box fails the test, restored.
- D1 (code-review, pre-existing) SwitchRow's Switch had no name: `accessible-label: root.title`. FAIL then PASS.
- D2, D3 (code-review, pre-existing) a library row, a starred preset and a starred file could not be picked by a screen reader: LibraryRow is a checkable button with a default action; the Setup preset and Starred Files rows get a role, label and default action at the use site (Slint needs a constant role, so ReorderRow can't take it). FAIL then PASS.
- D4 (code-review, pre-existing) a stepper sliding shut kept its field focused, so typing went into the hidden Jitter: RevealStepper lets go of its field when it closes. FAIL then PASS.
- D5 (code-review) the missing-file Unstar on Setup's warning row turned accent-coloured: back to the plain IconButton with the filled star and its "Unstar" name.
- R2 / C2 (maintainer: drop it) "Converting {}%", "Testing", "Syncing with Nextcloud" without "…" in Slint and the nine `.po` files; `every_create_row_is_one_row` now checks no `@tr` text and no `.po` line holds "…". FAIL then PASS.
Not fixed, with reason:
- D0 (code-review, pre-existing) the interval-bell switch could echo a reload back as a toggle: the list gets a new model on every refresh today, so rows are rebuilt and no `changed checked` fires (#468); the echo guard is REFACTORING #421 / #468 (P13), whose fix goes into SwitchRow then.

## Review round 3 (reviewer + `/code-review high` on the round-2 fixes): minor only, fixed, no further round
- E1 the starred-file rows say which is selected (`accessible-checked`); the Save Preset row and the interval-bell row got a role, name and default action (the Save row acts only in Save mode). `reorderable_lists_share_one_row` checks the role and name around every row action. FAIL then PASS.
- E2 the "…" scan reads every non-comment `.po` line (plural and wrapped lines too).
- E3 German progress texts read as progress: "Wird getestet", "Konvertierung {}%", "Synchronisierung mit Nextcloud".
- E4 proposal, spec and notes match the build (switch in its disabled colours; LibraryRow is the three choosers; no font-scale promise; #476 stays open); scenarios added for picking rows, a stepper closing, and no "…".
Not fixed, with reason:
- The Log card's long-note "…" (`truncate_note_for_card`) is OPEN-ISSUES #434, waiting for the maintainer's decision on cut previews (batch T).
- Tooltips on every IconButton: the app sets `MaterialWindowAdapter.disable_hover` (ui.rs), so no hover bubble shows.

## /simplify (four agents: reuse, simplification, efficiency, altitude)
Done:
- One row frame: ListRow takes `base-height`, `tappable`, `name`, `checkable`, `selected`, `fill` and `tapped`, with the hover shade and, while tappable, a button for a screen reader (a conditional element, since Slint wants a constant role). CreateRow inherits it; LibraryRow, ReorderRow, the interval-bell row (SwitchRow) and the Local Folder rows use it; the four hand-built hover / tap shells and the per-use-site accessibility lines are gone. Manage Presets' rows are no longer buttons that do nothing.
- Save Preset is its own list of tappable rows; ReorderRow lost its `reorderable` flag and the save-mode conditionals.
- `RowText` (title over subtitle) for SwitchRow, the preset rows, Manage Presets, Manage Imports and Local Folder (its subtitle 13 to 12 px, like every other row).
- `Drag` global: ReorderRow takes `key` and emits `moved(string)`; the window lost `drag-data` / `drag-key`.
- LibraryRow takes its buttons as children (`LibraryButtons` at each chooser); the interval bell's Delete is LibraryButtons too.
- ModeToggle `equal-width` defaults to true (CuesRow sets false); ExpanderRow and ExpanderGroup inherit VerticalLayout; the check slot uses `visible`; the accent swatch carries its key and Slint names it (`Tr.accent-name(c.key)`), no Rust round trip; "Danger Zone" is a SectionHeading; misplaced and stale comments fixed.
- Tests: `LANGS`, `po`, `pos`, `untranslated` used by every test (eleven inline language lists and per-id re-reads gone), `ui_code()`, the swatch and row lookups through `block`; repeated asserts dropped.
Skipped, with reason:
- Merging ExpanderRow into ExpanderGroup: the decision that nothing on screen moves (ChooserRow's own indent differs).
- CuesRow and the other fixed 64 px rows as growing ListRows: the living spec keeps them fixed (wrap-text-list-row).
- ChooserRow onto ListRow: its grouped shade with a press state is its own look.
- Plain Rectangles instead of HorizontalDivider: two items per row, negligible; one divider idiom.
- The Stats Bars / Line SegmentedButton beside the period ModeToggle: outside this change, unchanged.
- Emulator after /simplify (German): interval list and a row tap opens the editor, the sound chooser (rows are named buttons, the check follows a pick), Save Preset (row a button, create row) and Manage Presets (row not a button; star, Rename, Delete named), Guided setup, Local Folder (rows named buttons, a folder opens).

## Lines
Non-test lines against 696ac7fd: `main.slint` -1103, `ui.rs` -18, `theme.rs` +8: about -1113. Tests in `app.rs` +256 / -64.

## Hand-over
Proposed commit message:

    android: one row kit for every list, no "…" left

    P12 part 1 (shared-rows). main.slint wrote the reveal five times,
    the switch header three times, the create row six times, the
    library row four times and drag-to-reorder four times, and the
    copies had drifted. Now one Reveal measures what it holds (the
    volume reveal no longer clips, #463), ListRow is the one row frame
    (tap, hover, a screen-reader button), and CreateRow, LibraryRow,
    LibraryButtons, ReorderRow, RowText, StarButton, SectionHeading and
    Eyebrow build every list on it. Create rows look like Linux, a
    greyed header dims its text, every icon button, star, switch,
    swatch and picking row carries a name and an action, and no
    Android text keeps the "…" the phone's font lacks.

    Slint's Android backend passes no accessibility to Android yet, so
    TalkBack still reads nothing in the app; #476 stays open for that.

    REFACTORING #453, #467, #461, #460 (reorder half), #471 (component
    half); OPEN-ISSUES #463.
