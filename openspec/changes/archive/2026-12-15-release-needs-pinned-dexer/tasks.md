# Tasks: release-needs-pinned-dexer

Base: 5f9002ac1868b427dbbbbae1b19f95dc7182ba5b; suites: not affected (shell script and docs only)

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint` (no Android UI)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-15, the maintainer "Go")
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`: two rounds, the second minor only), then `/simplify` after the last review (done)
- [x] 5 Specs, docs, list (no spec; RELEASE.md, BUILDING.md, flatpak.yml comment, OPEN-ISSUES #168)
- [x] 6 Verify and hand over (guard run recorded above; the debug APK built through it with the pins present; CI sees it on the next push)
- [x] 7 Ship (2026-12-15, the maintainer: hardware checks to the REFACTORING.md list, commit and push)

## Review Focus
- A contributor's release build without build-tools 31.0.0 -> now fails with the sdkmanager line; that is the point.
- A caller-set ANDROID_D8_JAR or ANDROID_JAR -> respected as today, no failure.
- Debug builds and `./build.sh android --debug` -> unchanged (warning only).
- Bytes of a release build with the pins present -> unchanged; repro probe before the next release as usual.

## 1. The guard
- [x] 1.1 Throwaway run: `rust-build.sh release` with ANDROID_HOME at an empty dir, ANDROID_NDK_ROOT at a dummy, and a fake `cargo` on PATH that records its call. Expected: FAIL first (fake cargo called), then PASS (exit non-zero, sdkmanager line printed, cargo not called); debug with the same setup still calls cargo. Files: `meditate-android/android/rust-build.sh`.

## 2. Docs
- [x] 2.1 RELEASE.md 5a: the release build stops without the pins; section 5 recipe note: the next MR's prebuild installs both packages. Proof: read back.

## Notes
- Cold read, my calls: the guard stops on both pins (today a missing android-34 jar is silent); caller-set ANDROID_D8_JAR / ANDROID_JAR are trusted unchecked, as today. The guard reads the profile itself (PROFILE is set below the pin block). Gradle passes `release` for every release task, so a local optimised build without the pins stops too.
- Build: before the guard the release run called the fake cargo (FAIL); after it, exit 1 with both sdkmanager lines and no cargo call (PASS); debug still reaches cargo with the warnings. The guard checks the path actually used, also a caller-set ANDROID_JAR / ANDROID_D8_JAR (stricter than the proposal's "unchecked": a set but missing path would have fallen back silently). Both missing pins are named before it stops. Running it deleted the untracked jniLibs build output; the next build recreates it.
- Review round 1, our reviewer: (1) CRITICAL, accepted: the CI job `android-apk` runs assembleRelease without build-tools 31.0.0, so the guard would turn every CI run red and block attach-flatpaks.sh at release; flatpak.yml now installs it, its comment and BUILDING.md say the CI APK uses the pinned dexer (flatpak.yml is not on the ask-first list). (2) path split at the first colon: now the last. (3) OPEN-ISSUES #168 asked for this guard: shrunk to its RUSTFLAGS half with a Related line. (4) PROFILE read twice: moved above the guard. Guard rerun after the fixes: release stops naming both packages, debug reaches cargo.
- Review round 1, /code-review: a caller-set ANDROID_D8_JAR pointing at another d8 passes: kept (the override is deliberate), RELEASE.md 5a now says to leave both unset. The recipe line "whenever": RELEASE.md now ties it to the next release's recipe MR, which its new Rust and NDK pins need anyway.
- Review round 2, /code-review: 5a said F-Droid's buildserver has both pins while section 5 said its verification server lacked the dexer: 5a now says both. The next tag fails on F-Droid until the recipe MR is merged: only on a server without the pins (the main buildserver has them, every published version matched our d8), and the release checklist ties the MR to that release.
- /simplify: the two paths are resolved once (JAR, D8) and both the check and the exports use them; the CI comment re-wrapped. Guard rerun: release stops naming both packages, debug reaches cargo. Exported values unchanged when the pins are present.

## Hand-over
Nothing for the phone. Check after the push: the CI job "Android APK" is green with build-tools 31.0.0 installed. The recipe line goes into the recipe MR with the next release (RELEASE.md section 5).

Commit message (after the go):
```
build: stop a release build without the pinned dexer (#34)

F-Droid's verification server rebuilt every version with another d8
because build-tools 31.0.0 was missing there, so the Java helper in
the .so differed and the check failed. A release build now stops when
the pinned d8 or android-34 platform is missing and names the package;
CI installs both. The recipe installs them with the next recipe MR.

Refs #34 (closed once the recipe MR is merged and a version verifies)
```
