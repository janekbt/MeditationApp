//! `SessionSettings` — every input needed to construct an in-flight
//! `Session`. Built by the shell from its setup-view state and
//! consumed by `Session::start`.

use crate::bells::{ActiveBell, BellCue, BoxBreathCueConfig};
use crate::breath::BreathPattern;
use crate::db::{SessionMode, SignalMode};

/// Type-encoded shape of a session — the per-mode variant the
/// timer/box-breath/guided distinction collapses into. Each variant
/// carries only the fields that variant actually uses, so the
/// type system reflects what Box-Breath countdown vs Box-Breath
/// stopwatch vs Guided actually need at runtime. Replaces the four
/// loosely-correlated fields (`mode + target_secs + breath_pattern +
/// stopwatch_display`) on the old `SessionSettings`, eliminating
/// three `.expect("…")` panics in the tick loop.
///
/// Display rules baked into the variants:
///
/// - `TimerStopwatch` / `BoxBreathStopwatch` count up by definition.
/// - `BoxBreathCountdown` shows elapsed (count-up) regardless of
///   target; the cycle-aligned end still fires off `target_secs`.
/// - `TimerCountdown` shows ceiling-rounded remaining.
/// - `Guided` counts down its Duration, at least the track's length,
///   or with `stopwatch` counts up with no end; the track plays either way.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionShape {
    TimerCountdown { target_secs: u32 },
    TimerStopwatch,
    BoxBreathCountdown { pattern: BreathPattern, target_secs: u32 },
    BoxBreathStopwatch { pattern: BreathPattern },
    Guided { duration_secs: u32, track_secs: u32, stopwatch: bool },
}

impl SessionShape {
    /// The shape a Start builds from the Setup page: `target_secs` is
    /// the set length (Guided: the file's length); `None` when there is
    /// nothing to count down.
    pub fn new(mode: SessionMode, stopwatch_on: bool, target_secs: u32, pattern: BreathPattern) -> Option<Self> {
        let shape = match (mode, stopwatch_on) {
            (SessionMode::Timer, true) => Self::TimerStopwatch,
            (SessionMode::Timer, false) => Self::TimerCountdown { target_secs },
            (SessionMode::BoxBreath, true) => Self::BoxBreathStopwatch { pattern },
            // Ends on a full cycle, never mid-breath.
            (SessionMode::BoxBreath, false) => Self::BoxBreathCountdown {
                pattern,
                target_secs: u32::try_from(pattern.cycle_aligned_target_secs(u64::from(target_secs))).unwrap_or(u32::MAX),
            },
            // A Duration at the file's length.
            (SessionMode::Guided, stopwatch) => return Self::guided(stopwatch, target_secs, target_secs),
        };
        (shape.target_secs() != Some(0)).then_some(shape)
    }

    /// A Guided session of `duration_secs` playing a `track_secs` file;
    /// `None` for a 0 s file.
    pub fn guided(stopwatch: bool, duration_secs: u32, track_secs: u32) -> Option<Self> {
        (track_secs != 0).then_some(Self::Guided { duration_secs, track_secs, stopwatch })
    }

    /// The shape a Start builds from what is stored for `mode` (its
    /// Stopwatch switch, length and breath pattern; Guided: the `guided`
    /// file and its Duration), never from a page's copy. `Ok(None)` when
    /// there is nothing to count down; a failed read is an error.
    pub fn from_db(db: &crate::db::Database, mode: SessionMode, guided: &crate::guided::GuidedChoice) -> crate::db::Result<Option<Self>> {
        use crate::settings_keys::{breathing_from_db, stopwatch_from_db, timer_session_secs_from_db};
        let stopwatch = stopwatch_from_db(db, mode)?;
        // Only Box Breath has a pattern; the others pass a stand-in `new` drops.
        let (pattern, secs) = match mode {
            SessionMode::BoxBreath => breathing_from_db(db)?,
            SessionMode::Timer => (BreathPattern::box_breath(), timer_session_secs_from_db(db)?),
            // The choice keeps the Duration at least the file's length.
            SessionMode::Guided => {
                return Ok(guided.pick().zip(guided.session_secs()).and_then(|(p, secs)| Self::guided(stopwatch, secs, p.duration_secs)));
            }
        };
        Ok(Self::new(mode, stopwatch, secs, pattern))
    }

    /// Whether Start can be tapped: Stopwatch or a length to count
    /// down; Guided a chosen file that isn't still opening (one of 0 s
    /// too, whose tap says it can't play).
    pub fn can_start(mode: SessionMode, stopwatch_on: bool, target_secs: u32, file_ready: bool) -> bool {
        match mode {
            SessionMode::Guided => file_ready,
            // `new`'s own rule; the breath pattern only aligns a length.
            SessionMode::Timer | SessionMode::BoxBreath => Self::new(mode, stopwatch_on, target_secs, BreathPattern::box_breath()).is_some(),
        }
    }

    /// The legacy `SessionMode` enum tag, derived from the variant.
    /// Kept around for the small handful of code paths (notifications,
    /// stats categorisation) that key off the user-visible mode label
    /// rather than the per-variant payload.
    pub fn mode(&self) -> SessionMode {
        match self {
            Self::TimerCountdown { .. } | Self::TimerStopwatch => SessionMode::Timer,
            Self::BoxBreathCountdown { .. } | Self::BoxBreathStopwatch { .. } => {
                SessionMode::BoxBreath
            }
            Self::Guided { .. } => SessionMode::Guided,
        }
    }

    /// Whether the mode's stopwatch toggle is on: the stopwatch shapes,
    /// and Guided counting up. Interval and end bells key off it.
    pub fn stopwatch_on(&self) -> bool {
        match self {
            Self::TimerStopwatch | Self::BoxBreathStopwatch { .. } => true,
            Self::Guided { stopwatch, .. } => *stopwatch,
            Self::TimerCountdown { .. } | Self::BoxBreathCountdown { .. } => false,
        }
    }

    /// Target session length in seconds when the shape has one;
    /// `None` for stopwatch sessions. Drives the Running→Overtime
    /// transition and Box-Breath's cycle-aligned end.
    pub fn target_secs(&self) -> Option<u32> {
        match self {
            Self::TimerCountdown { target_secs }
            | Self::BoxBreathCountdown { target_secs, .. } => Some(*target_secs),
            Self::Guided { duration_secs, stopwatch: false, .. } => Some(*duration_secs),
            Self::TimerStopwatch | Self::BoxBreathStopwatch { .. } | Self::Guided { stopwatch: true, .. } => None,
        }
    }

    /// Box Breath's pattern; `None` in the other modes.
    pub fn pattern(&self) -> Option<BreathPattern> {
        match self {
            Self::BoxBreathCountdown { pattern, .. } | Self::BoxBreathStopwatch { pattern } => Some(*pattern),
            _ => None,
        }
    }
}

/// All the configuration a fresh session needs. Built by the shell
/// from its setup-view state and handed to `Session::start`.
#[derive(Debug, Clone)]
pub struct SessionSettings {
    /// Per-mode shape — replaces the prior loose tuple of
    /// `mode + target_secs + breath_pattern + stopwatch_display`.
    /// See [`SessionShape`] for the per-variant payload contract.
    pub shape: SessionShape,
    /// Some(secs) when prep silence is enabled; None otherwise.
    /// `Session::start` opens in Prep when set, in Running when not.
    pub prep_secs: Option<u32>,
    /// Per-session bell schedule. Pre-built by the shell (typically
    /// from the `interval_bells` table filtered by enabled-flag and
    /// the active mode's stopwatch toggle); moves into Session at
    /// construction. Empty Vec is fine — means no interval bells.
    pub bells: Vec<ActiveBell>,
    /// Seed for the xorshift64 used by interval bells' jitter draws.
    /// Caller picks: production usually seeds from wall-clock nanos,
    /// tests pass a fixed value for determinism. `bells::xorshift64`
    /// guards a 0.
    pub bell_rng_seed: u64,
    /// Per-mode signal-mode override the user picked on the Setup
    /// view's "Cues" ToggleGroup. AND'd with each bell / phase-cue's
    /// own `signal_mode` at fire time to compute the effective
    /// channel mix. Defaults to `Both` (no extra cap).
    pub signal_mode_override: SignalMode,
    /// Starting-bell cue, if the user enabled it. Fired at the
    /// prep→Running boundary (or immediately when there's no prep).
    /// `None` means the starting bell is off.
    pub starting_bell: Option<BellCue>,
    /// End-bell cue, if the user enabled it. Fired when a countdown
    /// reaches its end (overtime, Auto-Finish, Box Breath's
    /// cycle-aligned end).
    /// Stopwatch-only sessions never reach those boundaries so the
    /// end bell stays silent without an explicit `None` check.
    pub end_bell: Option<BellCue>,
    /// Box-Breath per-phase cue config. Only `Some` for BoxBreath
    /// sessions; ignored otherwise.
    pub box_breath_cues: Option<BoxBreathCueConfig>,
    /// Auto-Finish: a countdown saves itself at its end instead of
    /// going into overtime (`Effect::Ended` with `save_now`).
    pub auto_finish: bool,
}

impl SessionSettings {
    /// Everything a session of `shape` needs from the stored settings:
    /// preparation (Timer only, and only with the starting bell), the
    /// interval-bell schedule, signal mode, starting and end bell, and
    /// Box Breath's phase cues. Both shells start every session with it.
    /// A Start of `mode` as stored (`SessionShape::from_db`, then this):
    /// `Ok(None)` when there is nothing to start.
    pub fn start_from_db(db: &crate::db::Database, mode: SessionMode, guided: &crate::guided::GuidedChoice) -> crate::db::Result<Option<Self>> {
        SessionShape::from_db(db, mode, guided)?.map(|shape| Self::from_db(db, shape)).transpose()
    }

    pub fn from_db(db: &crate::db::Database, shape: SessionShape) -> crate::db::Result<Self> {
        use crate::bells;
        let mode = shape.mode();
        let display = bells::DisplayMode::from_stopwatch_flag(shape.stopwatch_on());
        let prep_secs = if mode == SessionMode::Timer {
            crate::format::prep_plan_from_db(db)?.map(|d| d.as_secs() as u32)
        } else {
            None
        };
        let (bells, bell_rng_seed) =
            bells::session_bells_from_db(db, shape.target_secs().map(u64::from), mode)?;
        Ok(Self {
            prep_secs,
            bells,
            bell_rng_seed,
            signal_mode_override: bells::signal_mode_override_from_db(db, mode)?,
            starting_bell: bells::starting_bell_cue_from_db(db, mode)?,
            end_bell: bells::end_bell_cue_from_db(db, display, mode)?,
            box_breath_cues: if mode == SessionMode::BoxBreath { Some(bells::box_breath_cues_from_db(db)?) } else { None },
            auto_finish: crate::settings_keys::auto_finish_from_db(db, mode)?,
            shape,
        })
    }
}

impl Default for SessionSettings {
    /// A no-frills Timer session: 10-minute countdown, no prep, no
    /// bells, no cues, signal-mode wide open. Useful as a starting
    /// point in doctests and for shells that want to mutate one or
    /// two fields without spelling out the other ten.
    fn default() -> Self {
        Self {
            shape: SessionShape::TimerCountdown { target_secs: 600 },
            prep_secs: None,
            bells: Vec::new(),
            bell_rng_seed: 1,
            signal_mode_override: SignalMode::Both,
            starting_bell: None,
            end_bell: None,
            box_breath_cues: None,
            auto_finish: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::bells;
    use crate::db::{Database, IntervalBellKind};

    #[test]
    fn start_needs_something_to_count() {
        use SessionMode::{BoxBreath, Guided, Timer};
        for mode in [Timer, BoxBreath] {
            assert!(!SessionShape::can_start(mode, false, 0, false), "{mode:?} at 0:00");
            assert!(SessionShape::can_start(mode, true, 0, false), "{mode:?} Stopwatch");
            assert!(SessionShape::can_start(mode, false, 60, false), "{mode:?} 1 min");
        }
        assert!(!SessionShape::can_start(Guided, false, 600, false), "no file, or still opening");
        assert!(SessionShape::can_start(Guided, false, 600, true), "a file");
        // Start stays on: the tap says the file can't play.
        assert!(SessionShape::can_start(Guided, false, 0, true), "a 0 s file");
    }

    #[test]
    fn each_mode_builds_its_shape() {
        use SessionMode::{BoxBreath, Guided, Timer};
        let p = BreathPattern::clamp_from_raw(4, 4, 4, 4);
        let new = |mode, stopwatch_on, secs| SessionShape::new(mode, stopwatch_on, secs, p);
        assert_eq!(new(Timer, false, 600), Some(SessionShape::TimerCountdown { target_secs: 600 }));
        assert_eq!(new(Timer, true, 600), Some(SessionShape::TimerStopwatch));
        assert_eq!(new(BoxBreath, false, 60), Some(SessionShape::BoxBreathCountdown { pattern: p, target_secs: 64 }));
        assert_eq!(new(BoxBreath, true, 60), Some(SessionShape::BoxBreathStopwatch { pattern: p }));
        assert_eq!(new(Guided, false, 900), Some(SessionShape::Guided { duration_secs: 900, track_secs: 900, stopwatch: false }));
        let longer = SessionShape::guided(false, 1500, 900);
        assert_eq!(longer, Some(SessionShape::Guided { duration_secs: 1500, track_secs: 900, stopwatch: false }));
        assert_eq!(longer.and_then(|s| s.target_secs()), Some(1500), "counts down the Duration");
        let stopwatch = new(Guided, true, 900);
        assert_eq!(stopwatch, Some(SessionShape::Guided { duration_secs: 900, track_secs: 900, stopwatch: true }));
        assert_eq!(stopwatch.and_then(|s| s.target_secs()), None, "a guided stopwatch has no end");
        assert_eq!(new(Timer, false, 0), None);
        assert_eq!(new(Guided, false, 0), None);
        assert_eq!(new(Guided, true, 0), None);
    }

    fn configured_db() -> Database {
        let db = Database::open_in_memory().unwrap();
        for (k, v) in [
            ("preparation_time_active", "true"),
            ("starting_bell_active", "true"),
            ("interval_bells_active", "true"),
            ("boxbreath_cues_active", "true"),
            ("timer_end_bell_active", "true"),
            ("guided_end_bell_active", "true"),
            ("boxbreath_end_bell_active", "true"),
        ] {
            db.set_setting(k, v).unwrap();
        }
        db.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::Interval, time: crate::bells::BellTime::new(2, crate::bells::TimeUnit::Min), ..crate::db::IntervalBell::new_default() })
        .unwrap();
        db
    }

    /// A bell the Timer's signal setting mutes is left out of the
    /// Bells count and of the session's ring and counter.
    #[test]
    fn a_muted_bell_is_left_out() {
        use crate::bells::{BellTime, TimeUnit};
        let db = Database::open_in_memory().unwrap();
        db.set_setting("interval_bells_active", "true").unwrap();
        db.set_setting(crate::settings_keys::signal_mode_key_for_mode(SessionMode::Timer), SignalMode::Vibration.as_db_str()).unwrap();
        for (min, signal) in [(5, SignalMode::Sound), (6, SignalMode::Vibration)] {
            db.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::FixedFromStart, time: BellTime::new(min, TimeUnit::Min), signal_mode: signal, ..crate::db::IntervalBell::new_default() })
            .unwrap();
        }
        assert_eq!(bells::interval_bells_count(&db).unwrap(), 1);
        let settings = SessionSettings::from_db(&db, SessionShape::TimerCountdown { target_secs: 600 }).unwrap();
        let (s, _) = crate::session::Session::start(settings, std::time::Duration::ZERO);
        let ring = s.bell_ring(std::time::Duration::ZERO, crate::session::RingPixels { ring: 2000.0, prep: 200.0 });
        assert_eq!(ring.ring.map(|r| r.beads.len()), Some(1));
        assert_eq!(ring.counters, [crate::session::BellCounter { rung: 0, total: Some(1) }]);
    }

    #[test]
    fn a_start_takes_its_shape_from_what_is_stored() {
        let db = Database::open_in_memory().unwrap();
        crate::settings_keys::set_timer_session_secs(&db, 1500).unwrap();
        let mut guided = crate::guided::GuidedChoice::default();
        assert_eq!(SessionShape::from_db(&db, SessionMode::Timer, &guided).unwrap(), Some(SessionShape::TimerCountdown { target_secs: 1500 }));
        assert_eq!(SessionShape::from_db(&db, SessionMode::Guided, &guided).unwrap(), None, "no file");
        guided.select(Some(crate::guided::GuidedPick::from_open_file("a".into(), "/a.ogg".into(), 900)));
        guided.set_session_secs(1500);
        assert_eq!(SessionShape::from_db(&db, SessionMode::Guided, &guided).unwrap(), Some(SessionShape::Guided { duration_secs: 1500, track_secs: 900, stopwatch: false }));
        db.set_setting(crate::settings_keys::stopwatch_key_for_mode(SessionMode::Guided), "true").unwrap();
        assert_eq!(SessionShape::from_db(&db, SessionMode::Guided, &guided).unwrap(), Some(SessionShape::Guided { duration_secs: 1500, track_secs: 900, stopwatch: true }));
        guided.select(Some(crate::guided::GuidedPick::from_open_file("b".into(), "/b.ogg".into(), 0)));
        assert_eq!(SessionShape::from_db(&db, SessionMode::Guided, &guided).unwrap(), None, "nothing to count down");
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        assert!(SessionShape::from_db(&db, SessionMode::Timer, &guided).is_err(), "never the page's 10 minutes");
    }

    #[test]
    fn unreadable_settings_are_an_error_not_a_session_without_bells() {
        let db = configured_db();
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        let shape = SessionShape::TimerCountdown { target_secs: 600 };
        assert!(SessionSettings::from_db(&db, shape).is_err());
    }

    #[test]
    fn from_db_gates_prep_starting_bell_and_cues_by_mode() {
        let db = configured_db();
        db.set_setting(crate::settings_keys::signal_mode_key_for_mode(SessionMode::Timer), SignalMode::Vibration.as_db_str()).unwrap();
        db.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::FixedFromEnd, time: crate::bells::BellTime::new(1, crate::bells::TimeUnit::Min), ..crate::db::IntervalBell::new_default() })
        .unwrap();
        let timer = SessionSettings::from_db(&db, SessionShape::TimerCountdown { target_secs: 600 }).unwrap();
        assert!(timer.prep_secs.is_some() && timer.starting_bell.is_some());
        assert_eq!(timer.bells.len(), 2, "the interval bell and the one before the end");
        assert!(timer.box_breath_cues.is_none());
        assert_eq!(timer.signal_mode_override, SignalMode::Vibration, "the Timer's stored signal");
        let stopwatch = SessionSettings::from_db(&db, SessionShape::TimerStopwatch).unwrap();
        assert_eq!(stopwatch.bells.len(), 1, "a stopwatch has no end to count back from");
        let breath = SessionSettings::from_db(
            &db,
            SessionShape::BoxBreathCountdown { pattern: BreathPattern::default(), target_secs: 320 },
        ).unwrap();
        assert!(breath.prep_secs.is_none(), "prep is Timer-only");
        assert!(breath.box_breath_cues.is_some());
        let guided = SessionSettings::from_db(&db, SessionShape::Guided { duration_secs: 900, track_secs: 900, stopwatch: false }).unwrap();
        assert!(guided.starting_bell.is_none(), "the file is the start");
        let pattern = BreathPattern::default();
        for (shape, rings_at_the_end) in [
            (SessionShape::TimerCountdown { target_secs: 600 }, true),
            (SessionShape::TimerStopwatch, false),
            (SessionShape::BoxBreathCountdown { pattern, target_secs: 320 }, true),
            (SessionShape::BoxBreathStopwatch { pattern }, false),
            (SessionShape::Guided { duration_secs: 900, track_secs: 900, stopwatch: false }, true),
            (SessionShape::Guided { duration_secs: 900, track_secs: 900, stopwatch: true }, false),
        ] {
            let end_bell = SessionSettings::from_db(&db, shape.clone()).unwrap().end_bell;
            assert_eq!(end_bell.is_some(), rings_at_the_end, "a stopwatch has no end to ring: {shape:?}");
        }
    }
}
