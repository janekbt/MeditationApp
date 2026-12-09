# Rust 1.100.1, material-colors 0.5

## Why
The update dashboard (#21) lists Rust 1.100.1 and material-colors 0.5
(#208, needs Rust 1.97). Two crates are held in Cargo.lock only because
the pinned 1.95 is too old for their next release (#209).

## What Changes
- `rust-toolchain.toml` 1.95.0 -> 1.100.1; `build-aux/fdroid-metadata-draft.yml`
  `rustup default` the same, and its `ndk:` r27c -> r30 to match
  `PINNED_NDK` (the fdroiddata MR goes with the next release).
- `meditate-android/Cargo.toml`: material-colors 0.4.2 -> 0.5, `theme.rs`
  adapted and switched to Material's 2025 colour spec (what Android 16
  uses; the crate's plain constructor keeps 2021). The five fixed
  accents (Green, Teal, Purple, Rose, Amber) change tone; Blue and
  System don't.
- Cargo.lock: kstring 2.0.2 -> 2.0.5, parlance 0.1.1 -> 0.1.2 (by name;
  cc and syn stay held, #209), material-colors 0.4.2 -> 0.5.0. Edges
  that follow: ahash (via material-colors) and tempfile move from
  getrandom 0.3.4 to 0.4.4, two crates from windows-sys 0.48 to 0.61
  (all already in the lock; no crate added or removed).
  `build-aux/cargo-sources.json` regenerated.
- Linux floor `rust-version` 1.95 -> 1.96 (kstring 2.0.5 needs it; Flatpak
  SDK has 1.98); `clippy.toml` msrv the same.
- New clippy warnings from 1.100, if any, fixed.
- Docs: BUILDING.md toolchain version; OPEN-ISSUES #208 removed, #209
  loses kstring/parlance and the resolver-3 idea.
- Left out: `resolver = "3"` + rust-version everywhere (not needed at
  1.100; would hold Android crates at the Linux floor). Gradle, AGP,
  Kotlin, cc: their own change.

## Decisions
- Rust 1.100.1, not 1.97; no resolver 3 (Janek, 2026-12-09).
- 2025 colour spec for the fixed accents (Janek, 2026-12-09). Reference
  values: Google's material-color-utilities 0.4.0 (TypeScript), run
  locally with Janek's permission; all 98 roles of the test seed and the
  five accents match.

## Capabilities
preferences: a fixed accent uses the 2025 colour spec.

## Impact
- Android build environment (toolchain, Cargo.toml, Cargo.lock):
  approved by Janek, proven by the repro probe.
- Core, GTK code: clippy fixes only. Translations, data: none.
