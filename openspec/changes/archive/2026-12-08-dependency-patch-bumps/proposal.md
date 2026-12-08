# Dependency patch bumps

## Why
The update dashboard (#21) lists newer patch versions of crates Meditate
ships and of the Renovate job itself. Taking the small ones keeps the
list short and brings their bug fixes, without touching app behaviour.

## What Changes
- Cargo.lock: glib 0.22.10 -> 0.22.11, serde_json 1.0.154 -> 1.0.157,
  uuid 1.29.0 -> 1.29.3, ureq 3.5.0 -> 3.5.2 (with ureq-proto 0.6.5 ->
  0.7.2). windows-sys 0.59 leaves the lockfile; six Windows-only
  dependency edges (arboard, errno, gio-sys, rustix, tempfile) move to
  the windows-sys 0.52 and 0.61 already in it. No crate is added.
- `build-aux/cargo-sources.json` regenerated from the new Cargo.lock, so
  the offline Flatpak build finds the new crates.
- `.github/workflows/renovate.yml`: renovatebot/github-action v46.3.9 ->
  v46.3.15 (pinned by SHA), Renovate image 44.171.1 -> 44.264.1.
- Left out: every semver-major crate (gettext-rs, oo7, rusqlite,
  roxmltree, jni, material-colors) and every Android pin (NDK, Gradle,
  AGP, Kotlin, Rust): each is its own change. Slint is already 1.19.1.

## Decisions
- Scope: the small updates only (Janek, 2026-12-08).
- ureq 3.5.2, not 3.6.0: 3.6.0 switches rustls to aws-lc-rs, a C library
  built with cmake that brings five new crates into the Android build
  (Janek, 2026-12-08). Its advisory fix is for cookies, which we don't use.
- No Cargo.toml change: the version requirements already allow all four
  (my call).

## Capabilities
None: no behaviour changes.

## Impact
- Core: none (lockfile only). GTK: none. Android: none.
- Translations: none. Data: none.
- Android build environment: Cargo.lock changes (serde_json, uuid, ureq
  are in the APK); approved by Janek, proven by the repro probe.
- Flatpak: cargo-sources.json regenerated in the same change, as every
  earlier lockfile change did; flatpak.yml's metadata job now checks
  that it lists exactly the crates of Cargo.lock (from /simplify).
- Docs: none.
