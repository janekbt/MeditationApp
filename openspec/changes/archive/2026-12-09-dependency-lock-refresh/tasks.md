# Tasks: dependency-lock-refresh

Base: f0c93eb23747befede7e4f5b6450a0f8c931fbce; suites on it: core +
Android 378 + 1737 passed; GTK 237 passed, 2 failed
(`timer::tests::a_paused_session_lets_the_computer_suspend`,
`a_running_session_blocks_suspend`: no suspend inhibit under Broadway,
environment, not code).

## Loop
- [x] 0 Skills loaded, again after every /compact: `/ponytail ultra`,
      `slint:slint` (hook; no Android UI touched)
- [x] 1 Understand
- [x] 2 Propose (approved: 2026-12-09)
- [x] 3 Build
- [x] 4 Review (our reviewer and `/code-review`), then `/simplify`
      after the last review
- [x] 5 Specs, docs, list (check-specs green; #209 updated; no other doc names these versions)
- [x] 6 Verify and hand over
- [x] 7 Ship

## Review Focus
- A crate needing Rust > 1.95 in the lock -> fallback resolver; proof:
  Android target builds with the pinned 1.95 (repro probe builds it).
- aws-lc-rs or any other new non-Windows crate -> lock diff check.
- APK reproducibility -> repro probe on the uncommitted tree.
- Flatpak offline build -> cargo-sources.json lists exactly the
  registry crates of Cargo.lock (the flatpak.yml metadata check).
- The Renovate job still runs -> after the push, with Janek's go:
  `gh workflow run renovate.yml --ref beta` ends with 'Repository
  result: done'.

## 1. Lockfile
- [x] 1.1 meditate-core/Cargo.toml `ureq = "~3.5"` + reason comment;
      lock refresh by name as in proposal.md (holds: kstring, parlance,
      cc, bindgen/syn).
      Proof: no aws-lc/cmake in Cargo.lock, ureq 3.5.2; all three suites
      as on the base; both clippy runs clean.
- [x] 1.2 Repro probe on the uncommitted tree (temp index + `git
      write-tree` + `git commit-tree`, `REF=<hash>`
      build-aux/repro-probe.sh). Proof: every payload entry identical.
- [x] 1.3 Regenerate build-aux/cargo-sources.json with the RELEASE.md
      generator. Proof: the flatpak.yml metadata comparison passes.

## 2. Renovate
- [x] 2.1 renovate.yml: action SHA 0f8f1d776438c9c3eac685549bef128e74fc332d
      (# v48.0.2), renovate-version 45.23.2. Proof: `gh api` confirms the
      tag's SHA; ghcr.io serves the image tag; YAML parses.

## Notes
- Pre-build questions (fresh agent): none blocking. My calls: shlex
  leaving is checked on the real lock diff in 1.1 (stop rule applies);
  the generator from flatpak-builder-tools master may format slightly
  differently, the CI set check is what counts; the dashboard keeps
  listing ureq 3.6, intended. One commit for everything.
- 1.1 result (first run, see review 1 for cc): 98 crates moved;
  windows-link 0.101, windows-sys 0.59 / 0.101 added, reached only by
  Windows-cfg edges of polling, rustix, errno (`cargo tree --target all`
  finds no path to them). ureq stays 3.5.2, no aws-lc. Suites as on the
  base: 378 + 1737 passed, GTK 237 passed and the same 2 environment
  failures. Both clippy runs clean.
- 1.3 result: 700 registry crates (final lock), the CI set check passes.
- 2.1 result: v48.0.2 is a lightweight tag on 0f8f1d77; ghcr.io serves
  renovate 45.23.2 (HTTP 200); YAML parses.
- 1.2 probe ref: c43819f1 (temp commit, no branch, after the cc
  re-hold), log ~/.cache/repro-probe-lock.log. The first run on
  d2c1374e was stopped: it still had cc 1.13.
- Review 1 (our reviewer): (1) CRITICAL cc 1.2.60 -> 1.13.0 lifted the
  #209 hold: holds, fixed with `cargo update -p cc --precise 1.2.60`
  (shlex 1.3.0 back), cargo-sources.json regenerated, suites re-run as
  on the base (378 + 1737, GTK 237 + the 2 environment failures), probe
  re-run. (2) probe unfinished: holds, 1.2 waits for it. (3) #209 stale:
  fixed, it now names parlance and the refresh recipe.
- Review 1 (/code-review): (a) gettext-sys 0.27 and r-efi 7 unnamed:
  holds, now in proposal.md and told to Janek. (b) probe claim: same as
  reviewer (2). (c) the Rust 1.95 hold depends on an env var: holds;
  making it automatic touches Cargo.toml (build env), question to Janek.
  (d) `~3.5` freezes ureq: rejected, Janek chose the pin; 3.6 can avoid
  aws-lc only with rustls as a new direct dependency plus provider code,
  and the dashboard line keeps it visible.
- Probe 2 (c43819f1): APK build failed, bindgen 0.73.2 could not compile:
  the refresh moved its syn from 3.0.9 to 2.0.119 (its range is >=2,<4)
  while its prettyplease 0.3 needs syn 3. Cause (corrected in review 2):
  a `--precise` downgrade after the full update re-resolves syn, and
  bindgen lands on syn 2; a plain `cargo update` alone keeps syn 3. Fixed: lock rebuilt from the base,
  `cargo update -p name@old` for the 93 crates a plain update moves,
  except bindgen, syn, kstring, parlance, cc, shlex, ureq. Result:
  bindgen on syn 3.0.9; windows-sys 0.59 no longer added. #209's recipe
  says so. Rust 1.95 hold as a Cargo setting: not now, the Rust bump is
  next (Janek).
- 1.2 probe ref (final): 140d5d8b.
- 1.2 result (140d5d8b): 28/28 payload entries byte-identical. Final
  lock: suites as on the base (378 + 1737, GTK 237 + the same 2
  environment failures), both clippy runs clean.
- Review 2 (our reviewer): (1) "a full update moves bindgen to syn 2"
  is wrong: holds, reproduced: plain update keeps syn 3.0.10, the
  parlance `--precise` downgrade flips it. Fixed in proposal.md and #209.
  (2) #209 heading said two crates: fixed (three).
- Review 2 (/code-review): (a) the bindgen/syn hold has no end: #209 now
  says to check bindgen's syn after every lock change, whoever lifts
  which hold. (b) let syn 3 go to 3.0.10: tried, `cargo update -p
  syn@3.0.9` alone flips bindgen to syn 2 as well; syn stays 3.0.9,
  rejected. (c) exception lists differ: fixed, #209 says why shlex and
  ureq need no entry. Lock unchanged since the probe (cmp with 140d5d8b).
- /simplify: reuse: the bindgen check now names CI's android-apk job,
  done. Simplification: proposal said "three" Windows-only crates (two
  now), fixed; #209 recipe shortened (one exception list, the why in a
  clause), fixed; kstring-only sentence now covers every 1.96 crate,
  fixed. Efficiency: `--dry-run` instead of an update on a copy, fixed;
  two extra Windows-only tarballs in cargo-sources.json, accepted (only
  avoidable by holding polling/rustix/errno). Altitude: (1) the
  rust-version-aware resolver instead of the recipe: Janek deferred it to
  the Rust bump, #209 now says the recipe goes then; (2) bindgen's syn
  range is wrong upstream: an upstream issue is outward-facing, left to
  Janek. Docs only, suites unaffected.

## Hand-over
No behaviour change, so no device test; Janek's go on the message ships.
After the push: watch Flatpak CI on beta (with Janek's go, also
`gh workflow run renovate.yml --ref beta`). Then delete
~/.cache/meditate-repro and the probe log. Non-test lines: +1 (the ureq
comment); everything else is generated or docs.

Commit message:

    deps: lockfile refresh, ureq held at 3.5; Renovate 45

    93 indirect crates move to their latest versions that build with
    Rust 1.95. Held: kstring and parlance (newer ones need Rust 1.96),
    cc (#209), and syn 3.0.9, because re-resolving syn puts bindgen on
    syn 2 and the APK stops building. ureq is pinned to ~3.5: 3.6 moves
    rustls to aws-lc-rs, C code built with cmake. #209 has the refresh
    recipe until the Rust bump. cargo-sources.json regenerated.
    Renovate action v48.0.2, image 45.23.2. Repro probe identical.
