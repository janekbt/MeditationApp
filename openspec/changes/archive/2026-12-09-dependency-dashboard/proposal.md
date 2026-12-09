# Clear the update dashboard

## Why
The update dashboard (#21), re-run on beta 2026-12-09 after the Rust and
Gradle commits, lists five lines. Three are worth taking; two are
deliberate holds that should stop showing up as open work.

## What Changes
- Cargo.lock: hashlink 0.12.2 -> 0.12.3 and syn 3.0.9 -> 3.0.10, the
  whole of what `cargo update --dry-run` moves. Moving syn makes Cargo
  put bindgen on syn 2; `cargo update -p bindgen` afterwards puts it
  back on syn 3 (tried 2026-12-09), so syn needs no hold any more.
  `build-aux/cargo-sources.json` regenerated.
- Gradle wrapper 9.6.0 -> 9.9.3 (`./gradlew wrapper --gradle-version
  9.9.3`, with its SHA-256). 9.9.3 is the newest version in
  gradle-transparency-log, which F-Droid's Gradle launcher checks.
- `.github/workflows/renovate.yml`: Renovate image 45.23.2 -> 45.24.7.
- `.github/renovate-config.json5`: two rules that keep held versions out
  of the list: ureq stays below 3.6 (3.6 brings aws-lc-rs, C code built
  with cmake; `~3.5` in meditate-core/Cargo.toml says why; only 3.6.x
  is hidden, so a later release still shows up), and one JDK 17 rule
  for both pins (`java-jdk`): CI's sideload APK job moves from JDK 21
  to 17, the JDK releases build on, so the old `java` rule and a CI one
  become one (/simplify).
- Left out: ureq 3.6 with ring instead of aws-lc (needs a direct rustls
  dependency and ureq's feature that ureq itself calls unstable).

## Decisions
- Take the lock patches and Renovate; hold ureq and the CI JDK by a
  Renovate rule (Janek, 2026-12-09).
- Gradle 9.9.3 goes in this change too (Janek, 2026-12-09).
- (my call) One repro probe covers the lock and Gradle together.
- (my call) Any other crate moving in the lock stops the build and goes
  to Janek.

## Capabilities
None: no behaviour changes.

## Impact
- Core, GTK, Android code: none. Translations, data: none.
- Android build environment: Cargo.lock and the Gradle wrapper change;
  approved by Janek, proven by the repro probe.
- Flatpak: cargo-sources.json regenerated; CI's metadata job checks it.
- Docs: BUILDING.md Gradle 9.6 -> 9.9.3 (build.gradle's "AGP 9.5 needs
  Gradle 9.6.0 or newer" stays true); #209: Gradle 9.9.3, and the syn
  hold with its crate-by-crate recipe gives way to "after a lock
  update, run `cargo update -p bindgen`" (the issue stays open for the
  F-Droid recipe).
