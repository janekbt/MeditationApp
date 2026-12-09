# AGP 9.5, Gradle 9.6, built-in Kotlin; cc unheld

## Why
The update dashboard (#21) lists newer Gradle, AGP and Kotlin; the
Android build still runs AGP 7.3 (2022), Gradle 8.5 and the Kotlin
plugin 1.7.20 (#209). cc is held at 1.2.60 in Cargo.lock (#209).
Nothing changes for the user; this keeps the APK buildable on current
tools and clears the dashboard's Android lines.

## What Changes
- Gradle wrapper 8.5 -> 9.6.0 (what AGP 9.5 needs), with the
  distribution's SHA-256. F-Droid replaces our gradlew with
  gradlew-fdroid, which takes any version whose checksum is in its
  gradle-transparency-log (fetched at build time; up to 9.9.3).
- AGP 7.3.0 -> 9.5.3 (needs Gradle 9.6.0, JDK 17). AGP 9 compiles
  Kotlin itself: the `org.jetbrains.kotlin.android` plugin goes from
  both build.gradle files. Gradle files adapted to whatever AGP 9 and
  Gradle 9 removed; Kotlin sources fixed if Kotlin 2 rejects them.
- cc 1.2.60 -> 1.13.0 by hand in Cargo.lock (shlex 1.3.0 goes; cc and
  bindgen share shlex 2.0.1), because `cargo update -p cc` also moved
  bindgen to syn 2; syn stays held. `build-aux/cargo-sources.json`
  regenerated.
- `build-aux/setup-android.sh`: the standalone Gradle 8.5 and kotlinc
  downloads (Steps 6, 7, their env.sh PATH lines, the summary line) go;
  no build uses them. Their two Renovate rules go too.
- Renovate: the CI APK's "JDK 21 at most" rule goes (that was Gradle
  8.5's limit); the JDK 17 rule's comment names the real reason (the
  dexer Slint's Java helper is pinned to), not #201.
- Docs: BUILDING.md (AGP/Gradle versions, setup list, dashboard note),
  the comments in build.gradle/settings.gradle/gradle.properties, #209
  (Gradle/AGP/Kotlin and cc done; syn stays), #201 (its JDK-17 line is
  wrong: AGP doesn't own that pin).
- Left out: targetSdk/compileSdk 34 -> 35/36 (#201): changes app
  behaviour on the phone, needs its own device tests. The F-Droid recipe
  needs nothing new (it reads Gradle from our wrapper, JDK stays 17).

## Decisions
- AGP 9.5 + Gradle 9.6, not the small step to AGP 7.4 (Janek, 2026-12-09).
- cc unheld in the same step (Janek, 2026-12-09); F-Droid's rebuild at
  the next release is the final proof for both.
- CI APK JDK stays 21; only the Renovate limit goes (my call).
- Full migration, no opt-out switches (`android.builtInKotlin=false`,
  `android.newDsl=false`): AGP 10 removes them (my call).
- Gradle files move to `prop = value` (Gradle 10 drops the old form);
  `build-aux/bump-version.sh` reads and writes the new form in the same
  change; the F-Droid strip replay proves the signing lines still go
  (my call).
- The Kotlin compiler and stdlib come with AGP: one pin (AGP) decides
  the Kotlin bytes on both sides, no extra Kotlin pin (my call).
- Build-tools: whatever AGP 9.5 defaults to is installed by
  `setup-android.sh` and the CI sdkmanager line instead of 35.0.0, so
  nothing is fetched mid-build; no `buildToolsVersion` pin (my call).
- If F-Droid's rebuild of the next release fails: re-hold cc first (the
  smaller change), then AGP (my call).
- Standalone Gradle/kotlinc dropped from the setup script (my call: a
  pin nothing builds with is pure upkeep).

## Capabilities
### Modified Capabilities
- `distribution`: the weekly list no longer has a Kotlin plugin, a
  standalone Gradle or kotlinc line.

## Impact
- Core, GTK: none in code; cc also compiles the C code of the Linux
  build (same Cargo.lock): GTK suites, and the Flatpak CI before release.
- Android: Gradle files; Kotlin sources only if Kotlin 2 needs it.
- Translations, data: none.
- Android build environment: Gradle wrapper, both build.gradle,
  settings.gradle, gradle.properties, Cargo.lock (cc); approved by
  Janek, proven by the repro probe.
- Docs: BUILDING.md, OPEN-ISSUES #201 and #209.
