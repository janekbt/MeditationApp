# Tasks: preferences-subpages

Base: b64acbfbebeaa6beb7cb34842e2ede84ef8e3cc1; suites on it: core 1757, Android 400, GTK 253 passed (2026-12-16; GTK with `FONTCONFIG_FILE=~/.cache/meditate-adwaita-fonts.conf`, the GNOME 50 runtime's fonts, see BUILDING.md). Uncommitted on the base, not part of this change: DEVICE-TESTING.md, build-aux/device-test/ (stay local for good).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-16, the maintainer "go") (cold read 2026-12-16, answered in Notes)
- [x] 3 Build (core untouched; Android 403, GTK 255 passed; both clippy runs clean, Android target clippy clean)
- [x] 4 Review (two rounds, the second minor-only), then `/simplify` (done)
- [x] 5 Specs, docs, list (check-specs green; README and the translations Purpose say Preferences > General > Language; translations and sync deltas; no OPEN-ISSUES item)
- [x] 6 Verify and hand over (emulator 360 px de + ru, landscape scroll reset, sync status -> Nextcloud Sync page; waiting for the maintainer's device test)
- [x] 7 Ship (maintainer: commit without a device test, the emulator check suffices, 2026-12-16)

## Review Focus
- An old database, a synced setting -> no data or key changes; nothing to migrate.
- Another language at 360 px -> "The list and the pages at phone width" (MANUAL, German and Russian).
- A session or widget start with a page open -> the new Android page is in the page stack, so `close_all_pages` closes it like every other page; no scenario (existing behaviour, the exhaustive `Page` match forces it).
- Back with a dialog open over a page (daily goal, language list, delete-all confirm, import result) -> existing rule: Back closes the dialog first; the new page is declared before every dialog, so they still cover it (checked in 1.1).
- Diagnostics opened from About -> declared after the new page, so it covers it; Back returns to About.
- A preference that can't be read -> rows stay disabled on their page; the existing tests move with the groups.
- A data job running when the Data page is left (Linux) -> the jobs belong to the dialog, which stays open; no change.
- The sync status pressed while Preferences is already open -> Linux: the dialog is modal, the headerbar can't be reached; Android: Preferences covers the AppBar. No scenario.
- A typed password when the Sync page is left -> "Leaving the Nextcloud Sync page with a typed password on Android"; on Linux the dialog keeps the field until it closes, as today.

## 1. Android
- [x] 1.1 Overview and section page: Preferences shows the seven rows (`BoxedList` of `DurationRow`); a new `prefs-section` property and a section slide-in page, declared right after Preferences and before the "can't open database" screen, show the picked section's groups (moved unchanged; a one-group page without its heading). Files: `meditate-android/ui/main.slint`, `meditate-android/src/ui.rs` (`Page::PrefsSection` in the stack, open on a row tap, its back). Proof: `preferences_open_as_a_list_of_pages`, FAIL then PASS; the moved-group tests (`the_bluetooth_group_holds_the_lead_in`, `the_bells_group_holds_the_alarm_switch`, `the_experimental_group_holds_the_void_controls`, `the_appearance_group_holds_the_black_session_switch`) updated to look in their page, PASS.
- [x] 1.2 Sync status opens Preferences with the Sync page on top. Files: `meditate-android/src/ui.rs`. Proof: `the_sync_status_opens_the_sync_page`, FAIL then PASS.
- [x] 1.3 Leaving the Sync page drops a typed password. Files: `meditate-android/src/ui.rs`. Proof: `leaving_the_sync_page_drops_a_typed_password`, FAIL then PASS.
- [x] 1.4 Translations: "General" and the "Sound" page title (with a context) in the nine `.po` files, `msgfmt --check`. Proof: the Android translation tests.

## 2. Linux
- [x] 2.1 Overview group of five `AdwActionRow`s with `go-next-symbolic`; each pushes an `AdwNavigationPage` (header bar + `AdwPreferencesPage` with the moved groups). Files: `meditate-gtk/src/preferences.rs`. Proof: `preferences_open_as_a_list_of_pages`, FAIL then PASS; `the_appearance_group_holds_the_black_session_switch` and `the_bluetooth_group_holds_the_lead_in` updated to look in their page.
- [x] 2.2 The sync status opens the dialog with the Sync page pushed, the field chosen, no cursor, nothing selected. Files: `meditate-gtk/src/preferences.rs`. Proof: `the_sync_status_opens_the_sync_page`, FAIL then PASS.
- [x] 2.3 Translations: "General", "Data" and the "Sound" page title (pgettext) through `build-aux/update-translations.sh`, nine languages, the GTK `i18n::` tests.

## Notes
- Cold read (2026-12-16), answered as my calls: the Android section page goes right after Preferences, before the "can't open database" screen, so that screen still covers it; General gets no new "Language" heading (the choice stays untitled first, Stats keeps its heading); the Linux restart banner sits on the General subpage, like Android's inline hint; Linux builds every subpage when the dialog opens and pushes it on activation, so reads, "can't read" messages, the close flush and data jobs work as today; README "Preferences > Language" gets "General".
- Build: the five new tests failed first (no list, no section page, no handlers; GTK: no rows, no subpage), passed after the code. Older tests moved with their groups: Android page counts 15 -> 16, the goal row's indent, and the group tests now look in their page; GTK tests open the row's page before looking up a row (`open_page` test helper), the language banner is on the General page.
- Heading rule as built (my call, refines the proposal): a group heading that only repeats the page title is dropped (Android Appearance, Nextcloud Sync, Data, Experimental, About; Linux Appearance, Nextcloud Sync). Others stay, also alone on a page: Linux Sound shows its Bluetooth group titled "Bluetooth".
- Linux "General" and "Data" came translated from the catalogue's old entries (same words as Android); "Sound" with the context "preferences page" was added in all nine languages of both apps. `pgettext` is now re-exported by `meditate-gtk/src/i18n.rs`; xgettext picks it up by default (the regenerated template has the context).
- GTK tests need `FONTCONFIG_FILE=~/.cache/meditate-adwaita-fonts.conf` on this laptop (GNOME 50 runtime fonts, BUILDING.md).
- Review round 1, our reviewer: (1) IMPORTANT, fixed: the GTK sync-status test didn't check the field focus; it now asserts the field has focus and nothing is selected (it passed at once: the behaviour existed; removing the focus grab made it fail, restored). (2) IMPORTANT, fixed: Android sections share one Flickable, so a section opened at the last one's scroll offset; `changed prefs-section-page` resets `content-y` on open (scenario "A page opens at its top after another was scrolled on Android"). (3) MINOR, fixed: a test doc comment sat above the wrong helper. (4) MINOR, fixed: `show_preferences_at` doc said "scrolled to". (5) MINOR, fixed: the translations and sync living specs still said "at the top of Preferences" / "Nextcloud Sync group"; MODIFIED deltas for both.
- Review round 1, /code-review: (1) = our (2). (2) = our (1). (3) nit, fixed: the Test sound kept playing after Back from the Sound page with its Stop gone; both apps stop it on leaving the page (scenario "Leaving the Sound page while the Test plays", tests in both apps, red first). (4) nit, fixed: the i18n scanner didn't read `pgettext`; it now takes its second literal as the msgid, and the path-qualified check covers `::pgettext(`. (5) = our (3). (6) nit, fixed: activating a Linux row again while its page slides in pushed it twice; the row pushes only a page that isn't shown.
- Suites after round 1 fixes: Android 404, GTK 256 passed; Android-target clippy clean (`viewport-y` is deprecated, `content-y` used).
- Fix review (round 2), our reviewer: PASS with two MINOR, both fixed: (1) the i18n drift checks keyed msgids without their context, so the template's plain "Sound" hid a missing "preferences page" entry; the scanner, the template reader and the every-language check now key by context (changing the context in the code makes `template_contains_every_translatable_string` fail, checked). (2) the double-push guard had no test; `preferences_open_as_a_list_of_pages` now activates Sound twice and counts libadwaita criticals (fails without the guard, checked).
- Fix review (round 2), /code-review: four nits. (2) fixed: the guard on `parent()` ignored a re-activation during the slide-out; it is now a flag set on push and cleared on `hiding`. (4) fixed: a stale comment on the Android list's Flickable. (3) set aside: the sync status opening the Sync section over another open section can't happen (Preferences covers the AppBar). (1) rejected: "the restart banner should also show on the list after reopening Preferences". The hint shows under the language choice on the General page in both apps, where and when the pick is made; showing it on the list too would need a second banner (Linux) and row (Android) for a case the user just caused themselves. Shown to the maintainer at hand-over.
- Round 2 was minor-only: no third round. Suites: Android 404, GTK 256 passed; GTK clippy clean.
- /simplify (4 angles): done: (a) the Android list is one `for` over the sections, labels from `prefs-section-title`, so each name is written once; (b) previews stop in `close_page` for every page (the doc on `stop_all_previews` promised it), and the copies before `close_page` went (bell/pattern chooser back, vibration editor cancel and save, Manage Files back, the section back). Behaviour change, not worse: a page closed over another one stops a preview playing on the one below too; (c) GTK reuses `db::in_stack` (now `pub(crate)`) for the double-push guard instead of its own flag; (d) the test slicers use the existing `block()`; the list test reads the `for` and the title function; (e) `PrefsSection` sits above the `Page` comment; the section body lost a spacing with one child; `with_context` no longer copies; the Bluetooth test uses `group_titles`. Considered and kept: AdwPreferencesDialog's own pages (tabs) instead of subpages: the maintainer chose a list of rows, and tabs crowd a narrow window; efficiency: clean.
- Suites after /simplify: Android 404, GTK 256 passed; GTK clippy and Android-target clippy clean. Non-test lines vs base: +124 (Android section page shell, title function and enum, the per-section `if` wrappers; GTK `page_row` and the five pages).

## Hand-over (2026-12-16)
Artifacts: `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (debug, 23:11), `meditate-gtk/builddir/src/meditate` (debug, 23:11).

Test steps (phone):
1. Menu > Preferences: seven rows General, Appearance, Sound, Nextcloud Sync, Data, Experimental, About; each opens its page, Back returns to the list.
2. Sound > Bluetooth Test > Play, then Back: the sound stops.
3. Nextcloud Sync: type a password, Back, open it again: the field is empty.
4. Scroll Sound down, Back, open Appearance: it starts at the top.
5. Sync status icon (after a failed sync) > Preferences: opens on the Nextcloud Sync page; Back shows the list.
6. General > Language: pick another; the restart hint shows on General.

Test steps (Linux): the same list without Experimental and About (they stay in the main menu); rows open as subpages, Back arrow returns; Sound Test stops on Back; the sync status's Preferences opens the Nextcloud Sync page with the field focused.

Proposed commit message:
    preferences: group settings into pages

    The single Preferences page had grown too long to find anything.
    Both apps now show a list of pages (General, Appearance, Sound,
    Nextcloud Sync, Data; on Android also Experimental and About),
    each opening as a subpage. A preview stops whenever any Android
    page closes. The GTK i18n checks learned pgettext contexts.
