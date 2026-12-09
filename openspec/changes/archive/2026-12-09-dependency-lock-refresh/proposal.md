# Lockfile refresh and Renovate 45

## Why
The update dashboard (#21) lists a lockfile refresh (about 100 indirect
crates with patch or minor updates, among them rustls, wgpu, zbus) and a
newer Renovate. Taking them keeps the list short and brings their fixes,
without touching app behaviour.

## What Changes
- `meditate-core/Cargo.toml`: `ureq = "3.5"` -> `"~3.5"` with a one-line
  reason. "3.5" allows 3.6, which moves rustls to aws-lc-rs (C code built
  with cmake, five new crates in the APK and Flatpak); without the pin
  every lock refresh pulls it in.
- Cargo.lock: every crate a plain `cargo update` moves, updated by name
  (`cargo update -p ...`), except the held ones: kstring 2.0.2 and
  parlance 0.1.1 (their next versions need Rust 1.96), cc 1.2.60 (#209)
  and syn 3.0.9 (whenever Cargo re-resolves syn, bindgen lands on syn
  2, which its prettyplease 0.3 can't take, and the APK stops building). 93
  crates move; two cross a 0.x major line: gettext-sys 0.26 -> 0.27 (GTK
  only, used with `gettext-system`, so its bundled gettext is not built)
  and r-efi 6 -> 7 (UEFI only, never built). New in the lock:
  windows-link 0.101 and windows-sys 0.101 (Windows-only targets, built
  by neither APK nor Flatpak).
- `build-aux/cargo-sources.json` regenerated from the new Cargo.lock.
- `.github/workflows/renovate.yml`: renovatebot/github-action v46.3.15 ->
  v48.0.2 (SHA 0f8f1d77…), Renovate image 44.264.1 -> 45.23.2.
- Left out: material-colors 0.5 (needs Rust 1.97 and recolours the fixed
  accents; goes with the Rust bump), ureq 3.6 (aws-lc), every Android
  pin (Rust, Gradle, AGP, Kotlin): its own change later.

## Decisions
- Scope: lockfile refresh + Renovate; material-colors waits for the Rust
  bump; ureq held at 3.5 by `~3.5` (Janek, 2026-12-09).
- The Rust 1.95 hold stays a recipe in #209, not a Cargo setting: the
  Rust bump is next anyway (Janek, 2026-12-09).
- (my call) Renovate 45 breaking changes don't reach us: onboarding is
  off (`onboarding: false`), v48's new user agent and the Containerbase
  rework only touch tool installs, which a read-only run doesn't do.
- (my call) Any newly added crate in the lock diff other than the
  Windows-only ones above stops the build and goes to Janek.

## Capabilities
None: no behaviour changes.

## Impact
- Core, GTK, Android code: none. Translations, data: none.
- Android build environment: Cargo.toml (ureq requirement) and
  Cargo.lock change; approved by Janek, proven by the repro probe.
- Flatpak: cargo-sources.json regenerated; CI's metadata job checks it.
- Docs: none (BUILDING.md names no Renovate version).
