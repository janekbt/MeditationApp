# Local Folder tidy

## Why
local-folder-run left five follow-ups on REFACTORING.md (#538-#542) and grew the code by 201 lines. Janek: do them now, and the code must get more compact and simpler. Behaviour may change where it makes the code simpler and the user's experience stays as good or gets better; each such change is named at the hand-over, and one that would make it worse is asked first.

## What Changes
- #538: Android ends a walk that can't start through `walk_finished(db, &FolderScan::Unreachable)`, as GTK does; `walk_failed` goes. `Run.unreachable` goes if the unreachable tests stay green with `run.tapped && self.unreachable`; otherwise it stays and the reason goes into tasks.md.
- #539: the refresh mark is cleared in one place, `settle(db)`, which both apps already call after every change; `refresh_ended`, `store_read` and the two call-site checks go.
- #540: `scan_done` takes the database result as it is (the split-and-join in `walk_finished` goes); Android's start check runs once in `build_ui` (`LOCAL_STARTED` goes); the Start lookup stays in the shell unless moving it to core makes the code shorter.
- #541: one `scanned`/`found` test helper in `db::test_helpers` for every Local Folder test.
- #542: one snackbar action on the phone (one label, one callback) instead of the copied Undo and Refresh blocks.
- Goal: fewer non-test lines than acfdca8 (58,740). `/simplify`'s suggestions are all done here (Janek: only rare exceptions).

## Decisions
- Janek, 2026-11-28: "Jetzt nachziehen, aber gib bitte darauf acht, dass der Code wirklich kompakter und simpler wird"; and "alle Vorschlaege von Simplify umgesetzt werden sollten und nur in selten ausnahmefaellen nicht".
- Janek: a behaviour change from these steps or from `/simplify` is fine ("auch ein geandertes Verhalten waere okay") if the UX doesn't get worse; one that would make it worse is a short question first ("er darf die UX nur besser, nicht schlechter machen"). A test whose claim changes says why in tasks.md, and the change is named at the hand-over.

## Impact
- Core: `local_folder.rs`, `db/test_helpers.rs` and the tests that build `ScannedFile`.
- GTK: `src/local_folder.rs` (`settle` with the database).
- Android: `src/ui.rs`, `ui/main.slint` (the snackbar action).
- Translations, data, Android build environment: none.
- Docs: REFACTORING.md (#538-#542 out).
