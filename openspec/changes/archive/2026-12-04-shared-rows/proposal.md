# shared-rows

## Why
Part 1 of P12 (Android screens). `main.slint` writes the same parts again and again: the reveal animation five times, the switch header three times, the create row six times, the library row four times and drag-to-reorder four times. The copies have already drifted apart. A greyed header dims differently in two places, the create rows have four different looks with a "…" the phone's font lacks, the bell volume reveal sizes itself by hand and can clip (#463), and most icon buttons, the stars and the swatches carry no name for a screen reader (#476). REFACTORING #453, #460 (reorder half), #467, #461, #471 (component half); OPEN-ISSUES #463, #476.

## What Changes
- One `Reveal` (measured by its content) under ExpanderRow, ExpanderGroup, RevealChooser, RevealStepper and RevealVolume; the volume reveal no longer clips a wrapped title or a bigger font (#463).
- One switch header (SwitchRow, already in ExpanderGroup) also in the interval-bell row; ExpanderRow is that header over a `Reveal` of its ChooserRow (as ExpanderGroup's body, without the group's extra 16 px indent, so nothing moves); a greyed header dims its title and subtitle, the switch shows its disabled colours.
- One segmented toggle (CompactToggle merged into ModeToggle with an equal-width flag).
- `CreateRow`: GTK's look (text in the normal colour, add.svg dimmed on the right), no "…": "Create interval bell", "Create new label", "Create new preset", "Create new guided file", "Import sound" lose it; "Create pattern" gets the plus.
- `LibraryRow` for the sound, pattern and label choosers (check slot, divider, tap to pick); its `LibraryButtons` (Play, Edit, Delete with names) also in Manage Imports and Manage Presets.
- `ReorderRow` and one `drag-data`/`drag-key` pair for the four reorderable lists; the preset chooser uses RowDrop.
- Every star an IconButton with "Star"/"Unstar"; the AppBar's Add, Filter and Menu get GTK's names ("Add Session", "Filter Sessions", "Main Menu"); the accent swatches become buttons named by their colour ("System colours", "Blue", "Green", "Teal", "Purple", "Rose", "Amber").
- #461 and the component half of #471: Material's HorizontalDivider for the static 1 px lines, one section heading and eyebrow, `Tr` calls instead of copied text, MenuItem from `@material`, ConfirmDialog's buttons once, PageHeader's one IconButton, the dead PreviewPill Play label, window properties nothing reads (those Rust reads back as state stay; `guided-duration-secs`'s comment fixed), the four Rust-only callbacks when `save_tap` can become a plain function, stale comments, `value-text` defaults, "Converting {}%" once, BoxedList's doc.
- Left out, to part 2 (pages): #460's focus half (release on page close, VerticalSpinBox), #471's AppBar, StartBars, window watcher, Box Breath halo, running page heights, Recovery Wipe, interval-bell delete confirm. To part 3 (editors): #471's seeded limits and vibration plot.

## Decisions
- Create rows look like Linux: normal text colour, the plus symbol dimmed on the right, no "…" (Janek, 2026-12-04).
- A greyed switch header dims the whole row, switch included (Janek, 2026-12-04). Built as: title and subtitle at the disabled opacity, the switch in Material's own disabled colours (dimming it a second time nearly hid it; review round 1, shown at hand-over).
- The new screen-reader names reuse GTK's wording and translations (my call).
- The labels chooser takes the pattern chooser's fixed check slot; one divider above every row after the first (my call).
- "Import sound" is a CreateRow with add.svg (no open-file icon is bundled) (my call).
- The interval-bell row dims title and subtitle (the switch in its disabled colours) when it can't ring; its tap to edit and its Delete stay usable (my call).
- Stars use IconButton's `checked` with star_filled.svg, not `checkable`: a starred star is the accent colour in all three lists, so Local Folder's gains it; 24 px instead of 22 px (my call).
- LibraryRow keeps the labels' X for delete (an earlier choice) and shows the check slot only in lists that select (sounds, patterns, labels), not Manage Imports (my call).
- Slint's Android backend passes no accessibility to Android (no bridge in `third_party/i-slint-backend-android-activity`), so TalkBack reads nothing inside the app today; the names and actions are set for when it does, and #476 stays open for that (review round 2).
- "Converting {}%", "Testing", "Syncing with Nextcloud" lose their "…" too (Janek, 2026-12-04).
- The ExpanderGroup body keeps today's indent on screen; the comment is corrected to what the screenshot shows (my call).

## Capabilities
### Modified Capabilities
- `appearance`: create rows, greyed headers, reveals that measure, screen-reader names and actions.

## Impact
- Core: none
- GTK: none
- Android: `meditate-android/ui/main.slint`, `src/app.rs` (layout tests), `src/ui.rs` (renamed drag callbacks, removed window properties)
- Translations: Android, nine languages: five create texts and three progress texts lose "…"; new "Add Session", "Filter Sessions", "Main Menu" (copied from GTK's `.po`) and the seven accent names
- Data: none
- Android build environment: untouched (no change to `material-1.0/` or `third_party/`)
- Docs: REFACTORING.md (items done), OPEN-ISSUES.md (#463 out; #476 stays open, narrowed to the missing accessibility bridge)
