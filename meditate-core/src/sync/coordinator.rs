//! Sync-attempt coordinator.
//!
//! Encodes the "at most one sync in flight; bursts collapse to
//! exactly one follow-up" rule both shells' `trigger_sync` use.
//! Pure `AtomicBool` choreography over a sync-callable closure —
//! the shell owns the threading model (both spawn a worker thread
//! that calls `drain`), this module owns the ordering invariants:
//!
//! 1. `re_trigger.store(true)` BEFORE `in_flight.swap(true)` so a
//!    sync finishing mid-call still picks the new request up via
//!    its completion check.
//! 2. The drain loop clears `re_trigger` BEFORE each pass so a
//!    trigger arriving DURING the pass survives to schedule another
//!    pass.
//! 3. The in-flight slot is released BEFORE the post-completion
//!    callback so a trigger that lands while the callback is
//!    running can spawn a fresh worker.

use std::sync::atomic::{AtomicBool, Ordering};

/// Two-flag coordinator: `in_flight` blocks concurrent passes,
/// `re_trigger` carries the "another request arrived" signal
/// across the running pass.
#[derive(Debug, Default)]
pub struct SyncCoordinator {
    in_flight: AtomicBool,
    re_trigger: AtomicBool,
}

/// What the shell should do in response to a `request()` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinatorAction {
    /// Caller now owns the in-flight slot — spawn a worker that
    /// calls `drain` with the sync pass.
    Spawn,
    /// Another pass is already running. The re-trigger flag is set
    /// so that pass will run another iteration when it finishes;
    /// caller has nothing to do.
    AlreadyRunning,
}

impl SyncCoordinator {
    pub const fn new() -> Self {
        Self {
            in_flight: AtomicBool::new(false),
            re_trigger: AtomicBool::new(false),
        }
    }

    /// Whether a sync is currently in flight. Used by the shell's
    /// status indicator to render the spinner.
    pub fn is_in_flight(&self) -> bool {
        self.in_flight.load(Ordering::SeqCst)
    }

    /// User (or system) wants a sync to run. Returns `Spawn` when
    /// the caller now owns the in-flight slot, `AlreadyRunning`
    /// otherwise. Sets the re-trigger flag BEFORE attempting to
    /// take the slot so a sync finishing concurrently still picks
    /// us up.
    pub fn request(&self) -> CoordinatorAction {
        self.re_trigger.store(true, Ordering::SeqCst);
        if self.in_flight.swap(true, Ordering::SeqCst) {
            CoordinatorAction::AlreadyRunning
        } else {
            CoordinatorAction::Spawn
        }
    }

    /// Called at the START of each pass to clear the re-trigger
    /// flag. A trigger arriving DURING the pass sets it back,
    /// which `should_run_again_after_pass` then observes.
    fn start_pass(&self) {
        self.re_trigger.store(false, Ordering::SeqCst);
    }

    /// Called at the END of each pass to check whether a fresh
    /// trigger landed in the meantime. `true` → run another pass
    /// (loop body continues); `false` → release the in-flight slot
    /// and return.
    fn should_run_again_after_pass(&self) -> bool {
        self.re_trigger.load(Ordering::SeqCst)
    }

    /// Free the in-flight slot at the end of the drain loop. `false`
    /// when a request arrived between `should_run_again_after_pass`
    /// and this call and this worker took the slot back: it must run
    /// another pass, or that request would wait for the next one.
    /// `true` also when another thread's `request` took the slot: it
    /// runs the pass.
    #[must_use = "caller must run another pass when release returns false"]
    fn release(&self) -> bool {
        self.in_flight.store(false, Ordering::SeqCst);
        !self.re_trigger.load(Ordering::SeqCst) || self.in_flight.swap(true, Ordering::SeqCst)
    }

    /// The worker loop: run `pass` until no request is waiting,
    /// then free the slot. Call it only after `request()` returned
    /// `Spawn`. A request made during a pass (from any thread) gets
    /// exactly one more pass; a burst of them still gets one.
    /// `pass(new_sync)`: one flag for the whole drain, true at its start,
    /// which the runner clears once a pass started the sync, so the
    /// drain's passes are one sync.
    pub fn drain(&self, mut pass: impl FnMut(&mut bool)) {
        let mut new_sync = true;
        loop {
            self.start_pass();
            pass(&mut new_sync);
            if !self.should_run_again_after_pass() && self.release() {
                break;
            }
        }
    }

    /// Bail variant of `release` for the caller's error-path:
    /// take-the-slot then immediately fail to start the worker
    /// (e.g. DB path unavailable). Unconditionally clears
    /// `in_flight` — no re-trigger handling because no worker
    /// was actually running, so there's no drain loop to continue.
    pub fn abort(&self) {
        self.in_flight.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_request_spawns_and_takes_slot() {
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        assert!(c.is_in_flight());
    }

    #[test]
    fn second_concurrent_request_says_already_running() {
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        assert_eq!(c.request(), CoordinatorAction::AlreadyRunning);
    }

    #[test]
    fn re_trigger_survives_pass_boundary() {
        let c = SyncCoordinator::new();
        let _ = c.request();
        c.start_pass();
        // Trigger arrives during the pass.
        let _ = c.request();
        assert!(c.should_run_again_after_pass(), "re-trigger must be observable");
    }

    #[test]
    fn loop_drains_when_no_re_trigger_during_pass() {
        let c = SyncCoordinator::new();
        let _ = c.request();
        c.start_pass();
        // No re-trigger arrived.
        assert!(!c.should_run_again_after_pass());
        assert!(c.release(), "no re-trigger → release returns true");
        assert!(!c.is_in_flight());
    }

    #[test]
    fn release_frees_slot_for_next_request() {
        let c = SyncCoordinator::new();
        let _ = c.request();
        c.start_pass();
        assert!(c.release());
        assert_eq!(c.request(), CoordinatorAction::Spawn);
    }

    // ── Drop-trigger race: the reason `release` does a double-check ─────────

    #[test]
    fn release_catches_trigger_that_lands_between_check_and_release() {
        // Synthesise the race deterministically (without threads):
        //   1. Worker reads should_run_again_after_pass → false.
        //   2. External thread calls request() — sets re_trigger,
        //      sees in_flight still true, returns AlreadyRunning.
        //   3. Worker calls release().
        // Pre-fix: release just cleared in_flight and the re-trigger
        // was stranded. Now: release re-takes the slot and returns
        // false, signalling the loop to run another pass.
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        c.start_pass();
        assert!(!c.should_run_again_after_pass(),
            "no trigger during pass yet");
        // Trigger lands in the narrow window.
        assert_eq!(c.request(), CoordinatorAction::AlreadyRunning);
        // Worker calls release without re-checking the flag itself.
        assert!(!c.release(),
            "release must signal 'loop again' when re-trigger snuck in");
        assert!(c.is_in_flight(),
            "slot stays held — the worker continues without anyone else taking it");
    }

    // ── Multi-thread stochastic tests ─────────────────────────────────────────
    //
    // The single-threaded tests above walk the state machine manually
    // and assume the atomic ordering pairs are correctly placed. These
    // tests run the API under real thread contention so a future
    // refactor that loosens an `Ordering::SeqCst` or transposes a
    // store-then-load pair surfaces as a failure rather than a silent
    // drop-trigger regression like the one the `release` double-check
    // was eventually added to defend against.
    //
    // Stochastic, not exhaustive — every test loops MANY_ITERATIONS
    // times to raise the probability of catching a misordering.
    // `loom` would prove correctness across every interleaving but
    // adds dependency weight; for two flags + five methods, threads-
    // and-barrier is the right calibration.

    use std::sync::{Arc, Barrier};
    use std::thread;

    /// How many times each multi-thread scenario re-runs. Random
    /// scheduling means a single iteration might miss the racy
    /// window; iterating raises the catch probability without
    /// blowing past sub-second test runtimes.
    const MANY_ITERATIONS: usize = 1000;

    /// How many concurrent producer threads fan into `request()` per
    /// iteration. 8 is enough to surface ordering errors on a 4-core
    /// laptop without overwhelming the test scheduler.
    const PRODUCERS: usize = 8;

    #[test]
    fn burst_of_concurrent_requests_has_exactly_one_spawn_winner() {
        for _ in 0..MANY_ITERATIONS {
            let c = Arc::new(SyncCoordinator::new());
            let barrier = Arc::new(Barrier::new(PRODUCERS));
            let producers: Vec<_> = (0..PRODUCERS).map(|_| {
                let c = c.clone();
                let barrier = barrier.clone();
                thread::spawn(move || {
                    barrier.wait();
                    c.request()
                })
            }).collect();

            let mut spawns = 0;
            let mut already = 0;
            for p in producers {
                match p.join().unwrap() {
                    CoordinatorAction::Spawn => spawns += 1,
                    CoordinatorAction::AlreadyRunning => already += 1,
                }
            }
            assert_eq!(spawns, 1, "exactly one thread wins the slot");
            assert_eq!(already, PRODUCERS - 1, "the rest see AlreadyRunning");
            assert!(c.is_in_flight(), "the winning thread now owns the slot");
        }
    }

    #[test]
    fn drain_loop_leaves_no_orphan_re_trigger_under_concurrent_requests() {
        // The worker runs the drain loop. Producers race
        // request() against it. After producers + worker both quiesce,
        // re_trigger MUST be false — a stranded `true` IS the lost-
        // trigger symptom the release double-check defends against.
        // One racer hits the window between the worker's last check
        // and its release (the `release` double-check); many race the
        // whole loop.
        for racers in [1, PRODUCERS] {
        for _ in 0..MANY_ITERATIONS {
            let c = Arc::new(SyncCoordinator::new());
            assert_eq!(c.request(), CoordinatorAction::Spawn);

            let worker = thread::spawn({
                let c = c.clone();
                // yield_now lets racers schedule their request() at
                // varying points of the pass.
                move || c.drain(|_| thread::yield_now())
            });

            let barrier = Arc::new(Barrier::new(racers));
            let producers: Vec<_> = (0..racers).map(|_| {
                let c = c.clone();
                let barrier = barrier.clone();
                thread::spawn(move || {
                    barrier.wait();
                    c.request();
                })
            }).collect();

            for p in producers { p.join().unwrap(); }
            worker.join().unwrap();

            // The post-drain invariant: `re_trigger=true` with
            // `in_flight=false` is a lost trigger, release() exited
            // leaving a request stranded. A request that lands after the
            // drain can leave both set: its Spawn winner holds the slot.
            assert!(c.is_in_flight() || !c.re_trigger.load(Ordering::SeqCst),
                "lost trigger: re_trigger=true with in_flight=false");
        }
        }
    }

    // ── drain: the worker loop both shells run ──────────────────────

    #[test]
    fn drain_runs_one_pass_when_nothing_else_arrives() {
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        let mut passes = 0;
        c.drain(|_| passes += 1);
        assert_eq!(passes, 1);
        assert!(!c.is_in_flight(), "drain must free the slot");
    }

    #[test]
    fn drain_hands_its_passes_one_new_sync_flag() {
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        let mut seen = Vec::new();
        c.drain(|new_sync| {
            if seen.is_empty() {
                let _ = c.request();
                *new_sync = false; // the runner started the sync
            }
            seen.push(*new_sync);
        });
        assert_eq!(seen, [false, false]);
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        let mut first = None;
        c.drain(|new_sync| first = Some(*new_sync));
        assert_eq!(first, Some(true), "a new drain is a new sync");
    }

    #[test]
    fn drain_runs_another_pass_for_a_request_made_during_a_pass() {
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        let mut passes = 0;
        c.drain(|_| {
            passes += 1;
            if passes == 1 {
                assert_eq!(c.request(), CoordinatorAction::AlreadyRunning);
            }
        });
        assert_eq!(passes, 2);
        assert!(!c.is_in_flight());
    }

    #[test]
    fn drain_collapses_a_burst_during_one_pass_into_one_follow_up() {
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        let mut passes = 0;
        c.drain(|_| {
            passes += 1;
            if passes == 1 {
                for _ in 0..5 {
                    let _ = c.request();
                }
            }
        });
        assert_eq!(passes, 2, "five requests in one pass need one more pass, not five");
    }

    #[test]
    fn drain_keeps_going_while_every_pass_gets_a_new_request() {
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        let mut passes = 0;
        c.drain(|_| {
            passes += 1;
            if passes < 4 {
                let _ = c.request();
            }
        });
        assert_eq!(passes, 4);
        assert!(!c.is_in_flight());
    }

    #[test]
    fn after_drain_the_next_request_spawns_again() {
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        c.drain(|_| {});
        assert_eq!(c.request(), CoordinatorAction::Spawn);
    }

    #[test]
    fn drain_reports_in_flight_during_the_pass() {
        let c = SyncCoordinator::new();
        assert_eq!(c.request(), CoordinatorAction::Spawn);
        let mut seen = false;
        c.drain(|_| seen = c.is_in_flight());
        assert!(seen, "the spinner must show while a pass runs");
    }

    #[test]
    fn drain_never_loses_a_request_from_another_thread() {
        use std::sync::Arc;
        use std::sync::atomic::AtomicUsize;
        for _ in 0..200 {
            let c = Arc::new(SyncCoordinator::new());
            let passes = Arc::new(AtomicUsize::new(0));
            let requests = 8;
            let handles: Vec<_> = (0..requests)
                .map(|_| {
                    let c = Arc::clone(&c);
                    let passes = Arc::clone(&passes);
                    std::thread::spawn(move || {
                        if c.request() == CoordinatorAction::Spawn {
                            c.drain(|_| {
                                passes.fetch_add(1, Ordering::SeqCst);
                            });
                        }
                    })
                })
                .collect();
            for h in handles {
                h.join().unwrap();
            }
            // Every request either ran a pass itself or was served
            // by a pass that started after it; nothing is left
            // waiting with no worker.
            assert!(!c.is_in_flight());
            assert!(!c.should_run_again_after_pass(),
                "a request was left behind with no worker to run it");
            assert!(passes.load(Ordering::SeqCst) >= 1);
        }
    }

    #[test]
    fn a_coordinator_can_live_in_a_static() {
        static C: SyncCoordinator = SyncCoordinator::new();
        assert!(!C.is_in_flight());
    }
}
