# Text is measured again after it changes (Slint #15414)

## Why
#563: the Diagnostics page shows only the first line of the log, and the
running session's Pause/Resume labels break inside the word. Cause:
Slint 1.19.1 (issue slint-ui/slint#15205). The first layout measures
every text before the window has its surface; the renderer then clears
its text layout cache, and the bindings that measured a text lose their
link to it. A text that changes afterwards draws in full while every
layout around it keeps the old size: the log stays one empty line high
(13 px), a label keeps the minimum width of an earlier, shorter text.

## What Changes
- `third_party/i-slint-core`: open pull request slint-ui/slint#15414
  (by Slint maintainer tronical, head d206b114) applied unchanged, pinned at that head:
  `ItemCache::clear_all` and `release` mark dirty whatever read the
  removed entries, so the size is measured again. Its test file
  (Skia) is left out: our copy is a crate, not Slint's tree.
- `third_party/README.md` lists it, to drop once a release carries it.
- No change to `main.slint`: the app's code is not wrong.

## Decisions
- Vendor #15414 rather than patch the two places or wait (maintainer,
  2026-12-09).
- #15414 over the alternative #15411 (my call): it is the maintainer's,
  and it fixes the cache in general instead of keeping entries alive.

## Capabilities
### Modified Capabilities
- `appearance`: a text that changes after the start shows at its full size.

## Impact
- Core, GTK, translations, data: none.
- Android: `third_party/i-slint-core/item_rendering.rs`, `properties.rs`.
- Android build environment: `third_party/` (approved by the decision
  above); repro probe required. `cargo-sources.json` unchanged (no crate
  version changes).
- Docs: `third_party/README.md`; OPEN-ISSUES #563 removed (T).
