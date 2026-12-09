# Tasks: rust-1-100

Base: 8f2badf5; suites on this tree (lock refresh, same commit): core +
Android 378 + 1737 passed; GTK 237 passed, 2 failed (Broadway suspend
inhibit, environment).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`,
      `slint:slint` (theme.rs only, no .slint)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-09, "Go" on the plan in chat; 2025
      colour spec added by Janek, "Die neue")
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify`
      - /code-review r1: lock edges not listed (fixed in proposal);
        stale Cargo.toml comment (fixed); draft `ndk: r27c` (fixed, r30)
      - our reviewer r1: the same two plus #209 title/MR line (fixed);
        no code findings (fixes were docs/comments only: no second round)
      - /simplify: tonal_spot takes the u32 seed; swatch reads
        accent_schemes (one path for circle and scheme); scheme helper
        folded into tonal_spot; Linux floor once in [workspace.package]
        (gtk + core inherit, clippy msrv from it, build.sh reads the
        root Cargo.toml); version numbers dropped from BUILDING.md and
        #209. Kept: Hct built once per tonal_spot (efficiency note).
        Suites + both clippy runs green again afterwards.
- [x] 5 Specs, docs, list (check-specs green; preferences delta;
      BUILDING.md, OPEN-ISSUES #208 gone, AA done, #209 updated)
- [x] 6 Verify and hand over
- [x] 7 Ship (hardware test on REFACTORING.md list, Janek 2026-12-09)

## Review Focus
- APK reproducibility with the new compiler -> repro probe.
- Flatpak builds with the SDK's Rust -> floor 1.96 <= SDK 1.98; CI.
- Accent colours -> `a_seed_gives_materials_tonal_spot_scheme` (Google's
  reference values) and a before/after table of the five fixed accents.
- bindgen still on syn 3 after the lock changes.

## Tasks
- [x] Before-table of fixed-accent schemes (0.4)
- [x] Toolchain 1.100.1 + fdroid draft
- [x] material-colors 0.5, theme.rs; tonal-spot test rewritten to
      Google's 2025 values (all 49 roles x light/dark), failed on 2021
      (primary 814c77 vs 7e5075), passes on 2025
- [x] kstring, parlance lifted; bindgen on syn 3; cargo-sources.json
      (only the three crates change)
- [x] Floor 1.96 (gtk Cargo.toml, clippy.toml)
- [x] Clippy clean on both apps with 1.100.1 (no new warnings)
- [x] Suites: core + Android 378 + 1737; GTK 237 + the same 2 env fails
- [x] Repro probe (REF b56fe1b7, before /simplify): 28/28 identical.
      /simplify then changed only theme.rs code and Cargo.toml
      rust-version metadata, no toolchain or lock change
- [x] Debug APK, emulator screenshots of a fixed accent, before/after
      (API 35 emulator, Rose: Timer, Log, Preferences, light and dark,
      all readable; ~/.cache/meditate-rust-1-100/)

## Hand-over
- APK: meditate-android/android/app/build/outputs/apk/debug/app-debug.apk
  (debug, 13:07). Screens and colour table: ~/.cache/meditate-rust-1-100/.
- Test on the phone: `adb install -r` the APK; in Preferences pick
  Green, Teal, Purple, Rose, Amber in turn, light and dark: the app
  starts, colours look right to you, text readable. Blue and System
  look as before.
- Non-test lines: theme.rs 266 -> 267; config -1 (clippy msrv block
  out, workspace rust-version in).

## Commit message
deps: Rust 1.100.1, material-colors 0.5 with the 2025 colour spec

The pinned toolchain goes from 1.95.0 to 1.100.1, which lets
material-colors move to 0.5 and kstring and parlance leave their
holds. The fixed accents now use Material's 2025 colour spec, as
Android 16 does; the test checks every role against Google's own
library. The Linux floor is 1.96 (kstring 2.0.5), kept once in the
workspace. The F-Droid draft gets rustup 1.100.1 and NDK r30; the
fdroiddata MR goes with the next release.
