# Preferences subpages

## Why
Preferences grew to ten groups on the phone (eight on Linux), one long
scroll. Finding a setting means scrolling past everything else. A short
overview whose rows each open one page makes every setting two taps
away.

## What Changes
- Preferences opens as an overview: one list of rows, each a name with
  a ">" and no subtitle, each opening its own page that slides in over
  it; Back returns to the overview.
- Android rows: General, Appearance, Sound, Nextcloud Sync, Data,
  Experimental, About. Linux rows: General, Appearance, Sound,
  Nextcloud Sync, Data (Linux has no Experimental, About or alarm-
  channel setting in Preferences).
- The pages hold today's groups, unchanged inside:
  - General: Language (with its restart hint), Statistics/daily goal.
  - Appearance: accent colours (Android), Black Session Screen.
  - Sound: Bells (alarm channel, Android), Bluetooth lead-in.
  - Nextcloud Sync: the sync group.
  - Data: export and imports (Linux: Backup, Migrate), Danger Zone last.
  - Experimental, About (Android): as today.
- The sync status's Preferences / Enter Password button opens
  Preferences with the Nextcloud Sync page already open, in both apps
  (Linux keeps: field chosen, no cursor, nothing selected).
- Android: leaving the Nextcloud Sync page drops a typed, unsaved
  password, as leaving Preferences does today.
- Left out: subtitles on the rows (the maintainer's choice), search,
  any change to a setting itself.

## Decisions
- Both apps get the subpages (maintainer, 2026-12-16), so Linux's
  "one page" rule from November is replaced.
- Every group moves to a page, rows without subtitles (maintainer).
- The page with the alarm channel and Bluetooth is called "Sound", German
  "Ton" (maintainer). It needs its own translation entry with a context,
  since "Sound" already means a bell's sound ("Klang"). (my call)
- A group heading that only repeats the page title is dropped (the
  page title says it); every other heading stays, so Sound shows
  "Bells"/"Bluetooth" (Linux: "Bluetooth") and Data "Danger Zone" (Linux
  also "Backup", "Migrate").
  General gets no new "Language" heading: the language choice stays
  first, untitled as today (its own label says it), "Stats"/"Statistics"
  keeps its heading. (my call)
- The restart hint (Android) and banner (Linux) after a language pick
  sit on the General page, under the choice, as today. (my call)
- Android: one new slide-in page whose content follows the picked row,
  declared right after Preferences and before the "can't open database"
  screen, so that screen, Diagnostics (opened from About) and every
  dialog still cover it. Linux: the dialog's own
  subpages (`AdwPreferencesDialog::push_subpage`), the libadwaita idiom.
  (my call)
- Rows use the existing list row with its ">" (Android `DurationRow` in
  a `BoxedList`; Linux an `AdwActionRow` with `go-next-symbolic`). (my call)

## Capabilities
### Modified Capabilities
- `preferences`: overview with subpages in both apps; group placement
  rules now name the page.

## Impact
- Core: none.
- GTK: `meditate-gtk/src/preferences.rs` (overview, subpages, sync-status
  entry, tests).
- Android: `meditate-android/ui/main.slint` (overview, section page),
  `meditate-android/src/ui.rs` (new page in the page stack, open/back,
  sync-status entry, password drop), `meditate-android/src/app.rs` tests.
- Translations: new "General" and context "Sound" in both apps, "Data"
  new on Linux; nine languages each. Existing group names reused.
- Data: none.
- Android build environment: untouched.
- Docs: `openspec/specs/preferences/spec.md` and `bells` via the deltas;
  README's "Preferences > Language" becomes "Preferences > General >
  Language".
