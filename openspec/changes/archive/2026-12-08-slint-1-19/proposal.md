# Slint 1.19.1 with our upstream fixes

## Why
Slint 1.19.1 is out (2026-11-24). It carries our three October text-field
fixes, so the patched copies in `third_party/` can shrink to what 1.19.1
still lacks. Four of our fixes were merged into Slint after 1.19 branched
(2026-11-06) and ship in no release yet; one of them ends the flickering,
self-changing word in text fields (#210, GitHub #23). Two more wait as open
pull requests.

## What Changes
- Slint 1.18.1 to 1.19.1 (every `slint`/`i-slint-*` crate in Cargo.lock).
- `third_party/` refreshed from the 1.19.1 crates; the three October fixes
  drop (now upstream). Added on top, cherry-picked from Slint master:
  #14216 (the keyboard's composing word stays in the text: no flicker,
  no self-changing word, #210), #14827 (magnifier while dragging a text
  handle), #14830 (a double tap selects a word), #14843 (a tap on the
  cursor handle shows the text menu).
- `material-1.0/` refreshed from Slint 1.19.1's Material library (it was
  still 1.14's, plus our edits); our three edits that Meditate uses are
  re-applied (date picker year list, day kept and its two layout fixes,
  drop-down redraw, text field font and placeholder; 1.19.1 has the
  password input type itself). The slider and search bar differences
  were never ours (the May copy predates 1.14); the scroll view only had
  1.18's deprecated names renamed, as 1.19 does itself.
- Android NDK r27c to r30: Slint 1.19's prebuilt Skia (skia-safe 0.157) needs r30's libc++, or the app doesn't load (Slint #14826). Side effect: the native library is 16 KB page aligned (part of #201).
- The system bar symbols (#15) now come from Slint, which sets them from the window background since 1.19: our Kotlin/JNI bridge goes, the window background turns black halfway through the session screen's slide, the Timer page paints its own surface.
- Open PR #14853 put into `material-1.0`: Edit Session's time dial follows
  a drag, snaps and animates on lift, a minute tap snaps to 5.
- Left out: open PR #14849 (Material slider): our own `VolumeSlider` already
  takes the touch on the whole bar, restores on cancel and is 48 px high,
  and it also locks the page scroll, which the PR doesn't; not better for
  us. Open PR #14244 (system colours): ours reads them over JNI; the PR
  changes Slint's compiler, a fork we dropped in 1.18. #473 (AM/PM) later
  as decided; #549 (Back in a picker's field) has no PR yet.

## Decisions
- Bump plus the four merged fixes plus #14853; keep our slider and system colours (maintainer, 2026-12-08, "go" on the say-back).
- Refresh `material-1.0` to 1.19.1 in the same change (maintainer, same go).
- Checks a person would do on a phone are done by me on the emulator (maintainer: "der kommt am Ende von dir im Simulator").
- NDK r30 in this change (maintainer, 2026-12-08, after review round 1); one NDK source via Gradle not now, build.sh's pin check stays (maintainer, after /simplify).
- Cherry-picks as merged upstream, unchanged; each listed in `third_party/README.md` with its merge commit (my call).

## Capabilities
### Modified Capabilities
- `text-input`: composing word, magnifier, double tap, cursor-handle menu.
- `log`: Edit Session's time dial takes a drag.

## Impact
- Core: none
- GTK: none (no Slint dependency)
- Android: `third_party/` (both crates), `material-1.0/`; `main.slint` (window background, Timer page background, date picker handler, comments), `src/ui.rs`, `src/screen.rs`, `src/kotlin.rs`, `kotlin/MeditateScreen.kt` (bar bridge removed), `src/app.rs` (tests)
- Translations: none
- Data: none
- Android build environment: NDK r30 (`build-aux/setup-android.sh`, `app/build.gradle` `ndkVersion`, CI's APK job, build.sh's pin check), `Cargo.lock`, the `[patch.crates-io]` comment in `Cargo.toml`, `third_party/`, `material-1.0/`, `build-aux/cargo-sources.json`. Approved by the maintainer's request; repro probe required.
- Docs: `third_party/README.md`, BUILDING.md, RELEASE.md (recipe pins need the fdroiddata MR); OPEN-ISSUES #201/#209 (NDK), #561 found; OPEN-ISSUES #210 removed (Y2 keeps #196, #198), GG/#473 notes keep pointing at the AM/PM work.
