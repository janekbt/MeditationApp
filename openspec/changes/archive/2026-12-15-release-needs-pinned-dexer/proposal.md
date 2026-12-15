# A release build needs the pinned dexer

## Why
GitHub #34: F-Droid's verification server marks every version since
26.8.5 as not reproducible. Its rebuild lacks build-tools 31.0.0, so
`rust-build.sh` warns and dexes Slint's Java helper with whatever d8 it
finds (2.1.7 there, 3.0.41 in ours and on F-Droid's buildserver). The
helper's size changes and shifts everything after it in the .so. The
recipe never installs build-tools 31.0.0 or platform 34 itself; it
relies on the buildserver having them.

## What Changes
- `rust-build.sh` stops a release build when the pinned d8 or the
  pinned android.jar is missing, saying which `sdkmanager` package to
  install. Debug builds keep the warning.
- RELEASE.md: the next recipe MR (needed anyway for the bumped Rust and
  NDK pins) adds `sdkmanager 'build-tools;31.0.0' 'platforms;android-34'`
  to the build entry's prebuild.
- Left out: the old versions stay red on the verification page; their
  recipe entries are history.

## Decisions
- Both parts, maintainer "Go", 2026-12-15; the recipe line rides along
  with the MR after the next release.
- Test: a throwaway run of the script with a fake SDK and a fake
  `cargo` on PATH, recorded in tasks.md, no test file kept (shell glue
  of three lines). (my call)

## Capabilities
None (build only).

## Impact
- Core, GTK, Android code: none
- Translations: none
- Data: none
- Android build environment: `meditate-android/android/rust-build.sh`
  (approved); output bytes unchanged when the pins are present
- Docs: RELEASE.md section 5a and the recipe note in section 5
