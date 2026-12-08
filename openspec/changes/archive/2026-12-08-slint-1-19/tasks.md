# Tasks: Slint 1.19.1 with our upstream fixes

Base: d67f903b94f1f54aa19da33e886d8d80601a999a; suites on it: green
(core 1736 + android --lib 377). GTK not run: no Slint dependency, no file of it changes.

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-08)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list
- [x] 6 Verify and hand over (emulator checks by me, maintainer's decision)
- [x] 7 Ship

## Review Focus
- Generated code order or the Java helper changing the APK bytes -> repro probe (1.5).
- The Flatpak offline build -> cargo-sources.json regenerated (1.4).
- 1.19 deprecations in our .slint or Rust -> clippy -D warnings, Android target clippy (1.3).
- Other 1.19 Android backend changes (reduced motion #14547, IME field description #14289, native selection handles #14290, mouse wheel #15094) -> emulator pass over text fields, Back, insets in 3.2; no scenario (upstream behaviour, nothing of ours).
- Our material edits lost in the refresh -> `the_year_list_runs_from_this_year_back_to_2000` and the source-text tests stay green; password field masked and drop-downs redraw in the emulator pass (3.2).
- Cherry-picks that depend on master-only code -> each builds; all four applied cleanly onto v1.19.1 in a scratch worktree (~/.cache/slint-pr/bump-probe, branch bump-probe).
- 12-hour clock in the dial -> unchanged by #14853 (AM/PM is #473, later).

## 1. Slint 1.19.1 and third_party
- [x] 1.1 Bump `slint` and `slint-build` to 1.19.1 with a precise update. Proof: every `i-slint-*` in Cargo.lock 1.19.1.
- [x] 1.2 Refresh `third_party/` from the 1.19.1 registry copies (README recipe), then apply the four cherry-picks' changes to these two crates (paths `internal/backends/android-activity`, `internal/core`) from the bump-probe branch. Proof: `diff -r` against the registry copies shows only the four fixes' files; README lists them with merge commits, the October three removed.
- [x] 1.3 Builds and lints. Proof: core + android --lib tests, CI clippy with -D warnings, Android target clippy, an MCP debug APK with a new timestamp.
- [x] 1.4 Regenerate `build-aux/cargo-sources.json`. Proof: no 1.18.1 slint entry left.
- [x] 1.5 Repro probe on the uncommitted tree. Proof: all entries identical.

## 2. Material 1.19.1 and #14853
- [x] 2.1 Replace `material-1.0/ui` with v1.19.1's `ui-libraries/material/src/ui`; re-apply our date_picker, drop_down_menu and text_field edits; apply #14853's time_picker diff at 0545cccb2 (checked: applies to 1.19.1); list them in `third_party/README.md`. Proof: `diff -r` against 1.19.1 shows only date_picker, drop_down_menu, text_field, time_picker; `picking_a_year_keeps_the_day_and_month_and_every_year_is_reachable` and the year-list test green.

## 3. Emulator checks (step 6)
- [x] 3.1 Each MANUAL scenario of the deltas on the API 35 emulator with Gboard (adb input for taps and drags, screenshots).
- [x] 3.2 Regression pass: password field masked with dots, a drop-down shows its item, the date picker's years reach 2000 and keep the day, Back closes pages and pickers, the volume slider and page scroll.

## Notes
- Pre-build questions answered (my calls): both date_picker layout edits (`ceil` row count, centred `transform-origin`) are re-applied with the year list; text_field keeps only `font_family` and the placeholder edit (1.19.1 has `input-type`); our search_bar, slider and scroll_view edits go (Meditate uses none of them). #14853 frozen at its head 0545cccb2. The `material-1.0` edits get a section in `third_party/README.md`; the `[patch.crates-io]` comment in `Cargo.toml` names the new fixes. `meditate-android/Cargo.toml` keeps `"1.13"`; Cargo.lock pins 1.19.1. Repro probe as its own step after `free -g`, `gradlew --stop` after. One commit.
- 1.1: the bump resolved bindgen 0.73.2 (via skia-bindings) to syn 3 but its prettyplease to 0.2 (syn 2): the Android target build failed in bindgen (`syn::File: ParseQuote`). Fixed in the lock: prettyplease 0.3.0 (bindgen allows <0.4; nothing else uses it). kstring 2.0.2 and cc 1.2.60 holds (#209) intact.
- 1.3: core 1736 + android --lib 377 green; CI clippy -D warnings clean; Android target clippy: only the backend's two env notes (build tools, platform), no code warnings; no 1.19 deprecation warnings from our .slint. MCP debug APK 2026-12-08 13:25, its .so carries the Java helper with `Magnifier`.
- 1.4: cargo-sources.json regenerated (slint 1.19.1, prettyplease 0.3.0; the patched crates are path sources, not listed, as before).
- 2.1: `diff -r` against v1.19.1's Material shows only date_picker, drop_down_menu, text_field, time_picker. text_field: 1.19.1 has `input-type`; only `font_family` and the placeholder re-applied.
- 1.5: repro probe on the final tree (temp commit 85435af0, no branch moved): 28/28 payload entries identical; the arm64 release .so has no undefined `__ndk1` symbol and 16 KB LOAD alignment.
- Review round 1, /code-review (all nits): fixed: date picker's `accepted` uses its `date` again (1.19.1 sends the picked date; workaround and its comment gone); the Log ListView comment and its test message no longer blame a missing `content-*`; README names #14827's core part; material LICENSE.md/README.md taken from 1.19.1 (so `diff -r` shows only the four edits); OPEN-ISSUES accessibility note says 1.19.1; README refresh recipe removes the old copy before `cp -r` (pre-existing). Not fixed: a touch cancelled mid-drag on the time dial keeps the dragged value and stays on hours. That is #14853's own behaviour, taken unchanged; it needs a system gesture during a drag, and the dial shows the value that OK would save, so nothing is saved unseen. Belongs in the PR's review if anywhere.
- Review round 1, our reviewer: CRITICAL, confirmed: Slint 1.19 pulls skia-safe 0.157, whose prebuilt Skia needs NDK r30's libc++; with r27c the .so had an undefined `std::__ndk1::__hash_memory` and would not load (Slint #14826). Probe stopped. Maintainer (2026-12-08): NDK r30 in this change (F-Droid's sdkmanager installs it from their checksum log). Pinned 30.0.16248370 in setup-android.sh, app/build.gradle `ndkVersion`, the CI APK job in flatpak.yml, fdroid-metadata-draft.yml (`ndk: r30`; the fdroiddata MR goes with the release), BUILDING.md, the build.sh comment. Rebuilt: no undefined `__ndk1` symbol, LOAD segments 16 KB aligned (part of #201). Proof 1.3 now includes an emulator start. Minor findings fixed: hour-hand drag scenario (log delta); `the_material_text_field_keeps_our_edits` guards the text field edits; LICENSE/README (same as /code-review's).
- Review round 2 (fixes), our reviewer: fixed: the fdroiddata step is now durable (RELEASE.md: a release that changes a pin the recipe repeats needs the MR; #209 names the r30 entry for the next release); the draft's shipped 26.8.5 entry is back to `ndk: r27c` (it was built with it); #201 and #209 no longer plan NDK 28 / r27d, 16 KB alignment noted as done; build.sh's bootstrap skip now also checks that env.sh points at the pinned NDK, so an old env.sh sets up again instead of building with r27c.
- Review round 2, /code-review: the build.sh skip, the draft entry and #201/#209 (same as above, fixed); #473's line reference now 684-698. Pre-existing, outside the change: an invalid typed date in the date picker's keyboard mode makes Save store the session at now (Material never checks `ok_enabled()`); onto OPEN-ISSUES as #561 (GG), not fixed here (behaviour beyond the approved proposal).
- /simplify: reuse and efficiency clean. Done: our #15 bar bridge removed (Slint 1.19 sets the bar symbols from the window background; the window background is black past half the session slide); two stale DropDownMenu comments shortened; BUILDING.md's NDK example r30. Asked, not done (maintainer): one NDK source via Gradle passing AGP's NDK to rust-build.sh (would change F-Droid's NDK path); build.sh's pin check stays. Not done: dropping the `free-page` timer (unconfirmed that 1.19's Flickable fixes cover it; the slider pass showed no problem with it in).
- Review round 3 (the /simplify fixes), both reviewers: the Timer page showed the now-black window background between its cards during the slide. Fixed: the Setup layer (`setup-page`) paints `MaterialPalette.surface`; `the_window_background_is_the_surface_role` checks both. Not fixed: /code-review's `update_text` bounds check in Material's drop_down_menu (upstream code; needs the label list to shrink while the old index is past its end; unlikely, nothing lost: the next pick redraws); a non-solid window background would confuse Slint's luma rule (none exists).
- Emulator (API 35, Gboard, debug MCP APK 14:06, 2026-12-08), each scenario seen: app starts (no `__ndk1` symbol, 16 KB LOAD alignment); tapping into a word in a note leaves it unhighlighted and unchanged over 3 s; a tap on the cursor handle shows the menu (Select all; no Paste, clipboard empty); a double tap selects the word with handles and Cut/Copy/Select all; dragging a handle shows the magnifier, gone on lift; minute hand dragged 10 to 37 reads 37, a tap near 37 reads 35, OK shows 12:35; 24-hour clock: hour hand dragged to inner-ring 19 reads 19 and moves to minutes. Regression: bar symbols dark on the light Timer page, white on the dark one, white on the session screen in both themes and after theme switches; a screen recording of Start shows the Timer page staying surface-coloured during the slide; Back closes the time picker and Edit Session (nothing saved); year list runs 2026 to 2000, picking 2004 keeps Dec 6 and OK saves Dec 6, 2004; the Log filter's drop-down shows "All labels"; the app password field shows dots; the volume slider follows a drag that drifts down and a tap.
- Step 5: check-specs green; OPEN-ISSUES: #210 removed (Y2 keeps #196, #198), #561 added, #201/#209 updated; docs as listed in the proposal.


## Hand-over
- Non-test lines of our own code (main.slint, ui.rs, screen.rs, kotlin.rs, MeditateScreen.kt, the scripts, CI): +21 -85, net -64. Vendored code (third_party, material-1.0) is upstream's.
- Artifacts: MCP debug APK `meditate-android/android/app/build/outputs/apk/debug/app-debug.apk` (emulator only). Phone checks were done on the emulator (maintainer's decision).
- After shipping: close GitHub #23 with the commit; the old NDK r27c in ~/Android/Sdk/ndk/27.2.12479018 can go (about 2 GB) once nothing needs it.

Proposed commit message:

    android: Slint 1.19.1 and NDK r30, text field fixes from Slint master

    Slint 1.19.1 carries our three October text field fixes, so
    third_party/ now holds the four merged after 1.19 branched: the
    keyboard's composing word stays in the text (no flicker, no word
    that changes by itself), a magnifier while dragging a handle, a
    double tap selects a word, and a tap on the cursor handle shows
    the menu. Material is refreshed to 1.19.1 with our three edits and
    the open time picker PR #14853 (the dial follows a drag).

    Slint 1.19's prebuilt Skia needs NDK r30's libc++, or the app
    doesn't load, so the NDK pin moves to r30; the next release's
    fdroiddata MR needs `ndk: r30`. The library is now 16 KB page
    aligned. Slint also sets the system bar symbols from the window
    background now, so our own bridge for them goes. Repro probe:
    28/28 identical.

    Fixes #23
