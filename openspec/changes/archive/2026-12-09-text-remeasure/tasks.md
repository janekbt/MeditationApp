# Tasks: text is measured again after it changes

Base: 27a8b287ee207e65b2850b05b172363773ab34db; suites on it: green
(the library-majors step 6 run on the same tree: core + android --lib).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`; `slint:slint`
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-09)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify` after the last review
- [x] 5 Specs, docs, list
- [x] 6 Verify and hand over (emulator checks by me; maintainer "go", 2026-12-09)
- [x] 7 Ship

## Review Focus
- The patch depends on master-only code -> applied with `patch --dry-run`
  onto our 1.19.1 copy: both files clean (offsets only); build proves it.
- More re-layout: clearing now marks readers dirty; it only happens on
  window creation and resume (upstream notes) -> emulator pass: start,
  rotate (scale-factor path also calls `clear_all` now), background and
  back, no visible jump.
- APK bytes change -> repro probe on the uncommitted tree.
- Other texts with the same bug (labels that change after start: timer
  mode tabs, Start Session, sync status) -> no scenario each; the fix is
  general, the emulator pass glances at them.

## 1. Vendor #15414
- [x] 1.1 Before: both symptoms were measured on the emulator this morning with a build of this same tree (#563: log 13 px high, buttons 186 to 165 px with labels broken inside the word); no extra base build.
- [x] 1.2 Apply #15414's `internal/core` hunks at d206b114, its `properties.rs` unit test included to `third_party/i-slint-core`; list it in `third_party/README.md` as an open pull request pinned at d206b114 (as #14853 in the material section), delete condition "a release carries all five". Proof: `diff -r` against the registry 1.19.1 copy shows only the listed fixes' files.
- [x] 1.3 Builds and lints: core + android --lib tests, CI clippy -D warnings, Android target clippy, MCP debug APK with a new timestamp.
- [x] 1.4 After: both scenarios on the emulator; the regression pass from Review Focus.
- [x] 1.5 Repro probe on the uncommitted tree (temp commit b3b40707): 28/28 entries byte-identical.

## Notes (pre-build questions, my calls)
- "Before" is #563's measurement from this morning (same tree), not a new build.
- Checks on the emulator only, no FP5 step: layout is mine to check (maintainer's rule).
- #15414 pinned at d206b114; later review commits upstream are not followed.
- OPEN-ISSUES: #563 leaves both its T section and the T row.
- 1.3: core 1737 + android --lib 378 green; clippy -D warnings (host and Android target) clean; MCP APK 10:34. The PR's `properties.rs` test can't run here (i-slint-core is no workspace member, it needs Slint's dev-dependencies).
- 1.4 (2026-12-09, API 35): Diagnostics shows the 2010-line log and scrolls from its last line to the start. Timer session with interval bells: after the bell counter shows, "Pause"/"Resume" and "Pause"/"Fortsetzen" each on one line (labels 17 px high); home and back, rotate to landscape and back: no jump, labels whole. No JNI error or panic in logcat.
- Review round 1 (our reviewer): PASS, two MINOR fixed in third_party/README.md (what counts if upstream merges another fix for #15205; line wrap).
- `/code-review` round 1: no bug; nits fixed in docs (README refresh recipe for the open PR, Cargo.toml comment no longer calls #15414 a master fix, OPEN-ISSUES #563 removed). Accepted as upstream wrote them: one extra frame when an SVG is re-rasterized (Skia `release`), a possible one-frame correction after a scale-factor change (rotation pass showed no jump), a pre-existing `unwrap` if `clear_all` ran inside an entry's update (no caller does). No host test: the host's software renderer never clears the cache, so the emulator pass is the only proof (as the deltas say). Doc-only fixes, no fix review.
- `/simplify`: reuse, efficiency and altitude found nothing to change (efficiency: one possible extra frame per SVG re-raster and a lost map capacity on `clear_all`, both rare, skipped to stay identical to upstream); simplification: three doc trims done (README entry shortened to the style of the other four, re-apply step only in the refresh recipe, Cargo.toml comment points to the README instead of listing the fixes).
- Lines: the app's own code is unchanged (0 lines); the vendored Slint core grows by #15414's ~20 non-test lines, kept byte-identical to upstream on purpose.

## Hand-over
- Checks: done on the emulator by me (both scenarios, English and German, home and back, rotation). Nothing left for the FP5.
- Artifact: MCP emulator APK only (`meditate-android/android/app/build/outputs/apk/debug/app-debug.apk`, 10:34, x86_64, never on a phone).
- Proposed commit message:

      android: measure a changed text again (Slint #15414)

      Slint 1.19.1 lost the link between a text and the layouts that
      measured it when the renderer cleared its text cache on getting
      the window surface. The Diagnostics log stayed one line high, and
      Pause/Resume broke inside the word. Vendor the open upstream fix
      into third_party/i-slint-core until a release carries it.
