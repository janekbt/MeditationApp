# Lessons: core-sync-statements, attempt 1 (2026-12-06)

Stopped after five review rounds (Janek: "Anhalten, neu planen"). The
whole attempt is saved outside the repo as
`~/.cache/meditate/p15-part2-attempt1.patch` (against a857f26a, core
1730 green, Android 370, GTK 243, clippy clean at that point).

## What was built
- Device row seeded at open, one-row trigger, clock step as one
  `UPDATE ... RETURNING`, device id kept on `Database`; duplicate rows
  from older builds folded to one.
- Index `events(target_id, lamport_ts, device_id)` replacing
  `events(target_id)`; `mark_events_synced` as one `json_each` UPDATE;
  import in one scan; transaction statements through the cache.
- #219: a `null` file name clears, only a missing key falls back.
- Generic rebuild for the synced rows (`from_payload`, `columns()`,
  one cached `upsert_sql` that writes nothing when the row matches),
  labels made a `SyncedRow`, sessions/Box Breath/settings on the same
  upsert, `winning_mutate` by entity, reclaim without its own rule,
  label re-link only on create, single-pass replay.
- #223 cleanups and docs.

## What the rounds found
1. Round 1: the #219 spec claimed "every device"; 26.11.x reads a
   null as missing. No upgrade test for the index/trigger.
2. Round 2 (/simplify fixes): two device rows from older builds;
   `mark_events_synced` outside `tx()`.
3. Round 3: `claim_name` logged on any column change of a settled row;
   peer vibration points out of range became `null` and unreadable.
4. Round 4: rows stored unclamped by older builds; after Wipe Local a
   bundled pattern has no events, and the reclaim without its own rule
   rebuilt it from nothing and DELETED it.
5. Round 5: the guard for that kept it suffixed for good; an event of
   an unknown kind counted as "has events" and deleted it anyway;
   importing a label that is a conflict copy renamed the local label.

## The classes behind them
- **A row that is not the rebuild of its events.** Wipe Local keeps
  the bundled bell sounds and vibration patterns but deletes their
  events. Every rebuild assumes "row = f(events)"; the moment reclaim
  rebuilt rows the batch didn't touch, that broken invariant surfaced,
  and each guard for it met the next case (rounds 4 and 5).
- **Behaviour changes riding on cleanups.** /simplify's "labels as a
  `SyncedRow`" stripped a label's own conflict suffix on insert, which
  changed what an import does (round 5) and broke a test's setup.
  Done as a refactor, it was never planned as behaviour.
- **Fix flip-flops.** `claim_name`'s "settled" check went from a read
  to the upsert's count (simplify) and back (round 3).
- **Peer data shape not pinned up front.** Unknown values, points out
  of range, f32 overflow came up one round at a time.

## Redesign
- Split part 2. **2a, statements:** device row (with duplicate rows),
  index, `mark_events_synced`, import scan, transaction cache, #219
  (wording for 26.11.x peers), #223 cleanups. These drew only doc and
  proof findings.
- **2b, rebuild,** after 2a, with the invariant first: every synced
  row is the rebuild of its events. Wipe Local keeps the events of the
  rows it keeps (and the clock at their maximum, so a later local edit
  still wins), proved by a test that rebuilding every row after a wipe
  changes nothing. Only then the generic rebuild, reclaim without its
  own rule and #227, so no rebuild ever meets a row without events.
- Plan as scenarios up front, not found in review: Wipe Local plus a
  peer's same-named item; a case-only rename; an unknown value, an
  unknown event kind on a kept row; points out of range from a peer
  and from an older build's stored row; importing a conflict copy of
  a label; two device rows.
- Labels as a `SyncedRow` only as planned behaviour, with its
  suffix-stripping and import scenarios in the proposal.

## Agreed next steps (Janek, 2026-12-06: "danach machen wir das so")
State now: the attempt is still in the working tree (not yet reverted);
the patch copy is in `~/.cache/meditate/p15-part2-attempt1.patch`.

1. **Part 2a first**, a fresh /spec: device row (seed at open, one-row
   trigger, fold duplicate rows of older builds), the index swap, one
   `mark_events_synced` statement (inside `tx()`), the import in one
   scan, transaction statements through the cache, #219 (spec worded
   for 26.11.x peers, which read a null as missing), #223 cleanups.
   Before it: revert the working tree to a857f26a (keep this folder).
2. **Then a design proposal (design.md, migration)** that removes the
   error classes by construction instead of the old rebuild with more
   edge cases:
   - **Conflict names as a read, not stored state.** Rows keep the name
     their events say; the name columns lose UNIQUE (labels, presets,
     guided files, vibration patterns); the "(conflict-…)" suffix is
     added by the reading query (the larger uuid of a same-name pair,
     the same on every device). Local create/rename keeps its name
     check. Gone: `claim_name`, `reclaim_suffixed_names`, suffix
     stripping on emit, renames without events. Cost: a real schema
     migration (table rebuild, stored suffixes cleaned) tested against
     a 26.11.1 database; every lookup by name must handle two hits
     (not yet surveyed in GTK and Android); check how 26.11.x peers
     handle same names arriving.
   - **Bundled items as fixed seed events** (fixed event ids, the same
     on every device), so a bundled row always has events; Wipe Local
     re-creates them. Removes the "row without events" class.
   - **One description per table via serde** (payload and
     `from_payload` derived from the struct, defaults by serde, a test
     pinning old payload shapes); serde's double Option tells a
     missing key from a null (#219 cleanly).
   - Then the generic rebuild, #227, #238, #494-style items that are
     left, on top of that. The guided-name fallback in `recompute_session`
     repeats `LATEST_MUTATE`'s winner order (2a /simplify): fold it into
     the shared lookup.
