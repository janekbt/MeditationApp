# page-stack

## Why
Part 2 of P12 (Android screens). The Android app has 14 slide-in pages, each with its own on/off flag. Two hand-written lists name them all: one closes everything when a session starts from the widget (bug-audit #9: a page left out covers the session), one decides which page Back closes first. Back copies the close code of most pages instead of calling it, and the copies already differ (#417). A closed page is still walked on every frame (#464). Each page lets go of a focused field its own way, and a new page with a field has to remember to (#460's focus half). The app and navigation bars vanish at once while Edit Session slides in and paint over it while it slides out (#472). The page-level small items of #471 are the rest. REFACTORING #404, #417, #464, #460 (focus half), #471 (pages half); OPEN-ISSUES #472.

## What Changes
- Android keeps the open pages as one stack, in the order they opened. Opening a page pushes it; every way out of a page (its back arrow, Cancel, Save, the phone's Back) goes through that page's own close, which takes it off the stack. Back closes the top page through its own close. A widget start empties the stack. A session started from a start bar empties it once the running screen has slid over.
- Every page close lets go of a focused field in one place (the window's focus scope takes the focus), so no cut/copy/paste bar or cursor stays behind on the next page. The per-page release helpers go; a number row that slides shut inside a page keeps its own release (shared-rows).
- A page that is fully closed is not drawn; it is drawn while it slides.
- The app and navigation bars are declared before Edit Session (today they come after it), so Edit Session and the running screen both slide over them and the bars are never hidden; today they vanish at once when either opens and paint over it while it slides out (#472; the running screen has the same pop and the same fix).
- #471, pages half: the AppBar paints its colour once, its two Log-only blocks become one, the sync state is a Slint enum instead of an int read by three `if`s, the NavigationBar items drop `selected-icon` equal to `icon`; the three StartBars take their shared bindings from one place; the window watcher becomes `changed width` on the window next to its existing `changed height`; Box Breath's halo and dot move as one 22x22 item with one animation; the running page's `root.height < 560px` is one property; Recovery's Wipe opens its confirm directly; the interval-bell delete confirm keeps its uuid in Rust and closes from Rust like every other delete confirm.
- #458 (the ring redraws every frame) is already fixed by ring-steps (9237d151, 2026-11-13): the ring is set only when it moves a step, so its 200 ms glide ends between steps. It leaves the list with that note; the glide stays (smooth-ring, Janek's wish).
- Left out: the running screen as a stack page (it is the session, not a page Back closes; Back is swallowed while it runs); #478 and the rest of GG (part 3).

## Decisions
- Part 2 as said back, without the ring (Janek, 2026-12-05: "Go" after #458 turned out done).
- The stack lives in Rust; Slint keeps one flag per page as the view of it, set only from the stack, so the slide animations stay as they are. The page enum is matched exhaustively in Rust, so a new page that isn't wired fails to compile instead of being left out of a list (my call).
- Back on the vibration editor now runs its Cancel, which stops every preview (what Back did), not only the editor's (my call: the wider stop is what users got from Back).
- Back on a page closes only that page; pages under it stay (as today).

## Capabilities
### Modified Capabilities
- `appearance`: Back closes the page opened last, by that page's own close; a closed page lets go of its field; Edit Session and the running screen slide over the bars.

## Impact
- Core: none.
- GTK: none (Linux uses AdwNavigationView, which already is a stack).
- Android: `meditate-android/ui/main.slint` (Page enum, page flags as `in`, open/close callbacks for the pages Slint opened itself, `visible` per page, the bars moved before Edit Session, #471 items), `meditate-android/src/ui.rs` (page stack, open/close, Back, widget start, interval-bell delete, sync state), `meditate-android/src/app.rs` (the stack's logic and tests).
- Translations: none.
- Data: none.
- Android build environment: untouched.
- Docs: REFACTORING.md (#404, #417, #464, #460, #471 pages half, #458 done; P12 row), OPEN-ISSUES.md (#472 out of GG), `appearance` spec.
