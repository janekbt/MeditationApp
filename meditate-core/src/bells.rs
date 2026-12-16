//! Per-session bell schedule + per-tick decision.
//!
//! Two schedule shapes — `Interval` (recurring, jittered) and `Fixed`
//! (one-shot at a target) — wrapped in an `ActiveBell` that also
//! carries the sound / vibration UUIDs and the signal-mode the shell
//! needs to dispatch the actual playback when this bell fires.
//!
//! Pure decision logic. The shell that owns the audio device and the
//! vibration motor passes `tick(elapsed, rng)` once per session tick,
//! reads the boolean it returns, and dispatches side effects (play
//! sound, fire vibration) externally. RNG is supplied by the caller —
//! the schedule doesn't carry its own state — so the shell stays
//! free to pick its own deterministic source for tests / replay.

use crate::db::{
    BellSound, Phase, Database, IntervalBell, IntervalBellKind, SessionMode,
    VibrationPattern,
};
use crate::seeds::{BUNDLED_BOWL_UUID, BUNDLED_PATTERN_PULSE_UUID};
use crate::bell_volume::BellSlot;
use crate::settings_keys::{read_bool, read_signal_mode};

/// Whether the active session runs as a countdown (target_secs > 0)
/// or as a stopwatch (no natural end). Several setup-tier decisions
/// branch on this — end-bell row state, fixed-from-end bell
/// inertness, hero label format. Passing it around as a typed enum
/// instead of `stopwatch_on: bool` removes the `foo(true)` footgun
/// at every call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DisplayMode {
    Countdown,
    Stopwatch,
}

impl DisplayMode {
    /// Build from the persisted-flag shape. Shells read a bool from
    /// their GTK property cell or a settings-KV row at the very edge
    /// of the call tree; this is the single boundary that maps the
    /// bool to the typed enum.
    pub fn from_stopwatch_flag(stopwatch_on: bool) -> Self {
        if stopwatch_on { DisplayMode::Stopwatch } else { DisplayMode::Countdown }
    }

    pub fn is_stopwatch(self) -> bool {
        matches!(self, DisplayMode::Stopwatch)
    }
}

/// What channels a bell or phase plays through. Mirrors the
/// Sound / Vibration / Both `Adw.ToggleGroup` segments in the timer
/// setup. Used as the persisted enum behind every per-bell signal-mode
/// setting key + the `interval_bells.signal_mode` column +
/// the `box_breath_phases.signal_mode` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SignalMode {
    #[default]
    Sound,
    Vibration,
    Both,
}

impl SignalMode {
    pub fn as_db_str(self) -> &'static str {
        match self {
            SignalMode::Sound     => "sound",
            SignalMode::Vibration => "vibration",
            SignalMode::Both      => "both",
        }
    }
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "sound"     => Some(SignalMode::Sound),
            "vibration" => Some(SignalMode::Vibration),
            "both"      => Some(SignalMode::Both),
            _           => None,
        }
    }

    /// Does this mode include the sound channel? `Sound | Both`.
    pub fn includes_sound(self) -> bool {
        matches!(self, SignalMode::Sound | SignalMode::Both)
    }

    /// Does this mode include the vibration channel? `Vibration | Both`.
    pub fn includes_vibration(self) -> bool {
        matches!(self, SignalMode::Vibration | SignalMode::Both)
    }
}

// ── Bell-scheduling helpers ─────────────────────────────────────────
// Pure functions the running tick uses to decide when each configured
// bell should fire. random_unit is a caller-supplied [0, 1) random for
// the jittered intervals — keeps the helpers deterministic + testable
// while letting the shell choose its RNG (xorshift, system time, ...).

/// The elapsed-secs mark a repeating bell's ring planned at
/// `planned_secs` lands on: anywhere in `planned ± jitter_secs`
/// (the jitter already capped), picked linearly from `random_unit`,
/// a caller-supplied uniform in `[0, 1)`, and at least 1 s. When that
/// window opens before `end_secs`, its top is cut to the last second
/// before the end, so a ring that can come before the end does.
///
/// With no jitter the ring is exactly `planned_secs` and
/// `random_unit` is ignored.
pub fn grid_ring_secs(planned_secs: u64, jitter_secs: u32, end_secs: Option<u64>, random_unit: f64) -> u64 {
    let jitter = u64::from(jitter_secs);
    let low = earliest_ring_secs(planned_secs, jitter_secs);
    let mut high = (planned_secs + jitter).max(1);
    if let Some(end) = end_secs.filter(|&end| jitter > 0 && low < end) {
        high = high.min(end - 1);
    }
    low + ((high - low) as f64 * random_unit).round() as u64
}

/// The earliest second a ring planned at `planned_secs` can come.
pub(crate) fn earliest_ring_secs(planned_secs: u64, jitter_secs: u32) -> u64 {
    planned_secs.saturating_sub(u64::from(jitter_secs)).max(1)
}

/// The planned time `gaps` gaps in, after `planned_secs`; at least a
/// second on, so a bell with no time can't stall the tick.
fn next_planned_secs(planned_secs: u64, base_secs: u32, step_secs: u32, gaps: u32) -> u64 {
    planned_secs + interval_gap_secs(base_secs, step_secs, gaps).max(1)
}

/// Compute the elapsed-secs boundary for a "T from session
/// start" bell, or `None` if the bell would overlap the starting bell
/// (offset==0) or the completion sound (offset>=target).
///
/// In stopwatch mode, `total_target_secs` is `None` — only the
/// zero-offset overlap rule applies.
pub fn fixed_from_start_target_secs(
    offset_secs: u32,
    total_target_secs: Option<u64>,
) -> Option<u64> {
    let offset_secs = u64::from(offset_secs);
    if offset_secs == 0 {
        return None;
    }
    match total_target_secs {
        Some(t) if offset_secs >= t => None,
        _ => Some(offset_secs),
    }
}

/// Compute the elapsed-secs boundary for a "T before session
/// end" bell. Only meaningful in countdown mode — stopwatch mode has
/// no end so the shell skips this kind altogether. Returns `None` if
/// the bell would overlap the completion sound (offset==0) or land
/// at/before session start (offset>=total).
pub fn fixed_from_end_target_secs(
    offset_secs: u32,
    total_target_secs: u64,
) -> Option<u64> {
    let offset_secs = u64::from(offset_secs);
    if offset_secs == 0 || offset_secs >= total_target_secs {
        return None;
    }
    Some(total_target_secs - offset_secs)
}

/// One bell's per-session schedule. Built once at the moment a session
/// enters Running (after prep, if any) and mutated in place by
/// `ActiveBell::tick` thereafter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BellSchedule {
    /// Recurring interval bell — planned every `base_secs`, growing
    /// by `step_secs` per gap; each ring lands within `jitter_secs`
    /// (already capped at half the base) of its own planned time,
    /// whenever the ring before it came. `gaps` counts the planned
    /// times so far, `planned_secs` is the latest of them, and
    /// `next_ring_secs` the drawn elapsed-since-Running mark of its
    /// ring. In a countdown, `end_secs` keeps a ring that can come
    /// before the end before it. `rang` holds `(planned index,
    /// elapsed secs)` of every ring that was heard.
    Interval {
        base_secs: u32,
        jitter_secs: u32,
        step_secs: u32,
        gaps: u32,
        planned_secs: u64,
        next_ring_secs: u64,
        end_secs: Option<u64>,
        rang: Vec<(u32, u64)>,
    },
    /// One-shot bell pinned to a known offset from session start
    /// (fixed-from-start) or session end (fixed-from-end, resolved to
    /// an absolute target at build time). Sets `fired` on first
    /// match so subsequent ticks skip it.
    Fixed {
        target_secs: u64,
        /// `Some(heard)` once due: `false` when passed over at the end.
        fired: Option<bool>,
    },
}

/// Per-bell active state for the running tick. Sound, vibration
/// pattern, and signal-mode travel with the schedule so the shell's
/// dispatch loop has everything it needs without a second DB lookup.
#[derive(Debug, Clone)]
pub struct ActiveBell {
    pub cue: BellCue,
    pub schedule: BellSchedule,
}

impl BellSchedule {
    /// A repeating bell with no time (old data): it rings each second, and
    /// a bead a second would say nothing, so the ring leaves it out.
    pub(crate) fn untimed(&self) -> bool {
        matches!(self, BellSchedule::Interval { base_secs: 0, step_secs: 0, .. })
    }

    /// A repeating bell's planned rings whose earliest time is before
    /// `end_secs`, as `(index, earliest secs)`; none for a one-off bell.
    pub(crate) fn rings_before(&self, end_secs: u64) -> impl Iterator<Item = (u32, u64)> {
        let interval = match *self {
            BellSchedule::Interval { base_secs, jitter_secs, step_secs, .. } => Some((base_secs, jitter_secs, step_secs)),
            BellSchedule::Fixed { .. } => None,
        };
        interval.into_iter().flat_map(move |(base_secs, jitter_secs, step_secs)| {
            let first = (0u32, u64::from(base_secs));
            std::iter::successors(Some(first), move |&(index, planned)| {
                Some((index + 1, next_planned_secs(planned, base_secs, step_secs, index + 1)))
            })
            .map(move |(index, planned)| (index, earliest_ring_secs(planned, jitter_secs)))
            .take_while(move |&(_, earliest)| earliest < end_secs)
        })
    }

    /// A repeating bell's schedule before its first ring, drawn by
    /// `r`: planned every `base_secs` ± `jitter_secs`, `step_secs` more
    /// per gap, and in a countdown kept before `end_secs`.
    pub fn every(base_secs: u32, jitter_secs: u32, step_secs: u32, end_secs: Option<u64>, r: f64) -> Self {
        let planned_secs = u64::from(base_secs);
        BellSchedule::Interval {
            base_secs,
            jitter_secs,
            step_secs,
            gaps: 1,
            planned_secs,
            next_ring_secs: grid_ring_secs(planned_secs, jitter_secs, end_secs, r),
            end_secs,
            rang: Vec::new(),
        }
    }
}

impl ActiveBell {
    /// Per-tick decision: did this bell's ring boundary just get crossed?
    /// Mutates the schedule so the next tick won't double-fire:
    ///   - `Interval`: moves to the next planned time and draws its
    ///     ring (one `rng()` draw per step) until it is past
    ///     `elapsed_secs`, so a time jump rings once, and records the
    ///     ring in `rang`.
    ///   - `Fixed`: sets `fired`.
    ///
    /// Returns `true` if the caller should dispatch this bell's
    /// playback now. `rng()` is only called on an `Interval` fire;
    /// `Fixed` and the no-fire branches never touch it.
    pub fn tick(&mut self, elapsed_secs: u64, rng: &mut impl FnMut() -> f64) -> bool {
        self.advance(elapsed_secs, rng, true)
    }

    /// `tick` for rings nobody hears (the end bell stands for them):
    /// the schedule moves on, `rang` stays as it was.
    pub fn skip_due(&mut self, elapsed_secs: u64, rng: &mut impl FnMut() -> f64) {
        self.advance(elapsed_secs, rng, false);
    }

    fn advance(&mut self, elapsed_secs: u64, rng: &mut impl FnMut() -> f64, heard: bool) -> bool {
        match &mut self.schedule {
            BellSchedule::Interval {
                base_secs,
                jitter_secs,
                step_secs,
                gaps,
                planned_secs,
                next_ring_secs,
                end_secs,
                rang,
            } => {
                if elapsed_secs < *next_ring_secs {
                    return false;
                }
                // After a time jump: ring once, for the latest due time,
                // then continue from the first one still ahead.
                let index = loop {
                    let index = *gaps - 1;
                    let r = rng();
                    *planned_secs = next_planned_secs(*planned_secs, *base_secs, *step_secs, *gaps);
                    *gaps = gaps.saturating_add(1);
                    *next_ring_secs = grid_ring_secs(*planned_secs, *jitter_secs, *end_secs, r);
                    if elapsed_secs < *next_ring_secs {
                        break index;
                    }
                };
                if heard {
                    rang.push((index, elapsed_secs));
                }
                true
            }
            BellSchedule::Fixed { target_secs, fired } => {
                if fired.is_none() && elapsed_secs >= *target_secs {
                    *fired = Some(heard);
                    true
                } else {
                    false
                }
            }
        }
    }
}

/// Typed key identifying which translated string the shell should
/// render for an interval-bell row's title. Variants carry the
/// numbers to substitute into the gettext template at the call
/// site — keeps the english string fragments out of core (the
/// gettext catalogue lives in the shell) while letting the shell
/// match exhaustively on the variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BellTitleKey {
    /// Recurring bell, e.g. "Every 60 s ±1 min, +5 s". `jitter` (as it
    /// rings, capped at half the time) and `step` are `None` when 0.
    Every { time: BellTime, jitter: Option<BellTime>, step: Option<BellTime> },
    /// One-shot bell at a fixed offset from start. e.g. "At 10 min".
    At { time: BellTime },
    /// One-shot bell at a fixed offset before end. e.g. "5 min before end".
    BeforeEnd { time: BellTime },
}

/// Pick the right typed title key for an interval-bell row.
/// The shell maps each variant to a translated string at the call
/// site (see `feedback_meditate_i18n_typed_keys.md`).
pub fn bell_title_key(bell: &IntervalBell) -> BellTitleKey {
    let some = |t: BellTime| (t.secs > 0).then_some(t);
    match bell.kind {
        IntervalBellKind::Interval => BellTitleKey::Every {
            time: bell.time,
            jitter: some(ringing_jitter(bell.time, bell.jitter)),
            step: some(bell.step),
        },
        IntervalBellKind::FixedFromStart => BellTitleKey::At { time: bell.time },
        IntervalBellKind::FixedFromEnd => BellTitleKey::BeforeEnd { time: bell.time },
    }
}

/// The unit an interval bell's time, jitter or step was set in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TimeUnit {
    Sec,
    Min,
}

impl TimeUnit {
    pub fn as_db_str(self) -> &'static str {
        match self {
            TimeUnit::Sec => "s",
            TimeUnit::Min => "min",
        }
    }
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "s" => Some(TimeUnit::Sec),
            "min" => Some(TimeUnit::Min),
            _ => None,
        }
    }
    fn secs(self) -> u32 {
        match self {
            TimeUnit::Sec => 1,
            TimeUnit::Min => 60,
        }
    }
}

/// A bell time as the user set it: seconds, and the unit it shows in.
/// In `Min` it is always a whole number of minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BellTime {
    pub secs: u32,
    pub unit: TimeUnit,
}

impl BellTime {
    pub const ZERO: Self = Self { secs: 0, unit: TimeUnit::Sec };

    /// `number` in `unit`, e.g. `new(5, Min)` is 300 s shown as 5 min.
    pub fn new(number: u32, unit: TimeUnit) -> Self {
        Self { secs: number.saturating_mul(unit.secs()), unit }
    }

    /// The number shown next to the unit.
    pub fn number(self) -> u32 {
        self.secs / self.unit.secs()
    }

    /// Whole minutes show in min, anything else in s.
    fn from_secs(secs: u32) -> Self {
        let unit = if secs > 0 && secs.is_multiple_of(60) { TimeUnit::Min } else { TimeUnit::Sec };
        Self { secs, unit }
    }
}

/// Which of a bell's three times a number belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BellTimeField {
    Time,
    Jitter,
    Step,
}

/// The numbers a bell editor accepts for `field` in `unit`:
/// time 5 s to 120 min, jitter 0 to 60 min (it rings with at most
/// half the time), step 0 to 60 min.
pub fn bell_number_range(field: BellTimeField, unit: TimeUnit) -> (u32, u32) {
    match (field, unit) {
        (BellTimeField::Time, TimeUnit::Sec) => (5, 7200),
        (BellTimeField::Time, TimeUnit::Min) => (1, 120),
        (BellTimeField::Jitter | BellTimeField::Step, TimeUnit::Sec) => (0, 3600),
        (BellTimeField::Jitter | BellTimeField::Step, TimeUnit::Min) => (0, 60),
    }
}

/// `number` in `unit`, clamped to what the editor accepts for `field`.
pub fn clamp_bell_time(field: BellTimeField, number: u32, unit: TimeUnit) -> BellTime {
    let (lo, hi) = bell_number_range(field, unit);
    BellTime::new(number.clamp(lo, hi), unit)
}

/// The jitter a bell rings with: at most half its time.
fn ringing_jitter(time: BellTime, jitter: BellTime) -> BellTime {
    if jitter.secs <= time.secs / 2 {
        return jitter;
    }
    let half = time.secs / 2;
    let unit = if jitter.unit == TimeUnit::Min && half.is_multiple_of(60) { TimeUnit::Min } else { TimeUnit::Sec };
    BellTime { secs: half, unit }
}

/// The jitter and step a bell of `kind` keeps: only a repeating bell
/// has them.
pub fn bell_kind_offsets(kind: IntervalBellKind, jitter: BellTime, step: BellTime) -> (BellTime, BellTime) {
    if kind == IntervalBellKind::Interval {
        (jitter, step)
    } else {
        (BellTime::ZERO, BellTime::ZERO)
    }
}

/// Gap number `gaps` (0 for the first) of a bell every `base_secs`
/// growing by `step_secs`.
fn interval_gap_secs(base_secs: u32, step_secs: u32, gaps: u32) -> u64 {
    u64::from(base_secs) + u64::from(step_secs) * u64::from(gaps)
}

/// The whole minutes a version before seconds reads for `time`:
/// rounded half up, at least 1.
pub fn legacy_minutes(time: BellTime) -> u32 {
    crate::format::round_mins(i64::from(time.secs)).max(1) as u32
}

/// The percent jitter a version before seconds reads: rounded half
/// up from the real seconds, at most its 50 % cap.
pub fn legacy_jitter_pct(time: BellTime, jitter: BellTime) -> u32 {
    if time.secs == 0 {
        return 0;
    }
    let pct = (f64::from(jitter.secs) * 100.0 / f64::from(time.secs)).round() as u32;
    pct.min(50)
}

/// A bell's time, jitter and step from its stored fields. `stored` is
/// the seconds fields when present. They are used only while
/// `minutes` and `jitter_pct` still match them; otherwise (a bell from
/// before seconds, or one an older version changed since) the times
/// come from `minutes` and `jitter_pct`, with no step.
pub fn resolve_bell_times(
    minutes: u32,
    jitter_pct: u32,
    stored: Option<(BellTime, BellTime, BellTime)>,
) -> (BellTime, BellTime, BellTime) {
    if let Some((time, jitter, step)) = stored {
        if legacy_minutes(time) == minutes && legacy_jitter_pct(time, jitter) == jitter_pct {
            return (time, jitter, step);
        }
    }
    let time = BellTime::new(minutes, TimeUnit::Min);
    let jitter_secs = (f64::from(time.secs) * f64::from(jitter_pct) / 100.0).round() as u32;
    (time, BellTime::from_secs(jitter_secs), BellTime::ZERO)
}

/// A name looked up in a bell-sound or vibration-pattern library.
/// Two states: the row was found and we have its display name, or
/// the row is missing (uuid empty, or set but referent gone — e.g.
/// the user deleted a custom pattern or the bundled row got
/// tombstoned via sync).
///
/// Returned from `sound_name`, `pattern_name`, and their `resolve_*`
/// counterparts in place of the older `""`-as-missing sentinel.
/// Shells decide how to render `Missing` — typically a localized
/// "Missing" subtitle plus an a11y announcement so a screen-reader
/// user knows the row needs re-picking, not just that the subtitle
/// is blank. Keeping it a two-variant enum (rather than splitting
/// `Unset` vs `Missing`) reflects the current code's behaviour;
/// shells already conflate both into the same affordance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedName {
    Resolved(String),
    Missing,
}

impl ResolvedName {
    fn from_lookup<T: AsRef<str>>(uuid: &str, found: Option<T>) -> Self {
        match (uuid.is_empty(), found) {
            (true, _) => ResolvedName::Missing,
            (false, None) => ResolvedName::Missing,
            (false, Some(name)) => ResolvedName::Resolved(name.as_ref().to_owned()),
        }
    }
}

/// Look up a bell-sound's display name from a library snapshot.
/// `Missing` when the uuid is empty or stale (post-wipe or
/// post-sync the stored uuid may point at no row); shells map that
/// to a localized "Missing" affordance so the user can re-pick.
pub fn sound_name(uuid: &str, library: &[BellSound]) -> ResolvedName {
    let found = library.iter().find(|s| s.uuid == uuid).map(|s| s.name.clone());
    ResolvedName::from_lookup(uuid, found)
}

/// Same as `sound_name` but for vibration patterns.
pub fn pattern_name(uuid: &str, library: &[VibrationPattern]) -> ResolvedName {
    let found = library.iter().find(|p| p.uuid == uuid).map(|p| p.name.clone());
    ResolvedName::from_lookup(uuid, found)
}

/// A sound's display name, read by its uuid. `Missing` when the uuid
/// is empty or the row is gone; a failed read is an error, so the
/// shell doesn't name a working sound "Missing".
pub fn resolve_sound_name(db: &Database, uuid: &str) -> crate::db::Result<ResolvedName> {
    let found = if uuid.is_empty() { None } else { db.find_bell_sound(uuid)?.map(|s| s.name) };
    Ok(ResolvedName::from_lookup(uuid, found))
}

/// Same as `resolve_sound_name` for a vibration pattern.
pub fn resolve_pattern_name(db: &Database, uuid: &str) -> crate::db::Result<ResolvedName> {
    let found = if uuid.is_empty() {
        None
    } else {
        crate::db::find_vibration_pattern_by_uuid_from_db(db, uuid)?.map(|p| p.name)
    };
    Ok(ResolvedName::from_lookup(uuid, found))
}

/// The line a device without vibration shows under a Sound /
/// Vibration / Both choice. The choice itself stays as set, so a
/// session there plays what the phone would, minus the vibration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoVibrationNote {
    /// Vibration only: nothing plays.
    Silent,
    /// Both: only the sound plays.
    SoundOnly,
}

pub fn no_vibration_note(mode: SignalMode, haptic_available: bool) -> Option<NoVibrationNote> {
    match mode {
        _ if haptic_available => None,
        SignalMode::Sound => None,
        SignalMode::Vibration => Some(NoVibrationNote::Silent),
        SignalMode::Both => Some(NoVibrationNote::SoundOnly),
    }
}

/// The channels a bell fires: each needs both the bell's own choice
/// and the mode's cap (Box Breath cues "Vibration", say). `None`:
/// neither fires, and the caller emits nothing.
pub fn effective_signal_mode(per_bell: SignalMode, per_mode: SignalMode) -> Option<SignalMode> {
    let sound = per_bell.includes_sound() && per_mode.includes_sound();
    let vib = per_bell.includes_vibration() && per_mode.includes_vibration();
    match (sound, vib) {
        (true, true) => Some(SignalMode::Both),
        (true, false) => Some(SignalMode::Sound),
        (false, true) => Some(SignalMode::Vibration),
        (false, false) => None,
    }
}

/// One audio + haptic cue config — used uniformly across starting
/// bell, end bell, and Box-Breath per-phase cues. The `signal_mode`
/// here is the *per-bell* / *per-phase* user choice; the per-mode
/// override gets ANDed in when the Session computes the effective
/// SignalMode at fire time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BellCue {
    pub sound_uuid: crate::db::BellSoundUuid,
    pub vibration_pattern_uuid: crate::db::VibrationPatternUuid,
    pub signal_mode: SignalMode,
    pub volume: crate::bell_volume::BellVolume,
}

/// What one bell slot stores: its switch and its cue. Raw: whether the
/// mode or the stopwatch lets it ring is the cue readers' call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SlotBell {
    pub on: bool,
    pub cue: BellCue,
}

/// Where the starting or end bell stores each field in `settings`.
struct SlotKeys {
    on: &'static str,
    sound: &'static str,
    pattern: &'static str,
    signal_mode: &'static str,
    volume: &'static str,
}

fn starting_keys() -> SlotKeys {
    use crate::settings_keys as k;
    SlotKeys {
        on: k::STARTING_BELL_ACTIVE_KEY,
        sound: k::STARTING_BELL_SOUND_KEY,
        pattern: k::STARTING_BELL_PATTERN_KEY,
        signal_mode: k::STARTING_BELL_SIGNAL_MODE_KEY,
        volume: k::STARTING_BELL_VOLUME_KEY,
    }
}

fn end_keys(mode: SessionMode) -> SlotKeys {
    use crate::settings_keys as k;
    SlotKeys {
        on: k::end_bell_active_key_for_mode(mode),
        sound: k::end_bell_sound_key_for_mode(mode),
        pattern: k::end_bell_pattern_key_for_mode(mode),
        signal_mode: k::end_bell_signal_mode_key_for_mode(mode),
        volume: k::end_bell_volume_key_for_mode(mode),
    }
}

/// The slot's stored bell, with today's defaults for what isn't stored
/// (bowl, pulse, Sound, the middle volume); a Box Breath phase whose
/// row is missing reads as off.
pub fn slot_bell(db: &Database, slot: BellSlot) -> crate::db::Result<SlotBell> {
    let unset = SlotBell::default_for(slot);
    let keys = match slot {
        BellSlot::Starting => starting_keys(),
        BellSlot::End(mode) => end_keys(mode),
        BellSlot::BoxBreathCue(phase) => {
            let Some(p) = db.get_box_breath_phase(phase)? else { return Ok(unset) };
            // A sound that doesn't fit the phase (the Singing Bowl every
            // phase had before the breath sounds) plays its default.
            let fits = db.find_bell_sound(p.sound_uuid.as_str())?.is_some_and(|s| BellSlot::fits(Some(slot), &s));
            return Ok(SlotBell {
                on: p.enabled,
                cue: BellCue {
                    sound_uuid: if fits { p.sound_uuid } else { unset.cue.sound_uuid },
                    vibration_pattern_uuid: p.pattern_uuid,
                    signal_mode: p.signal_mode,
                    volume: p.volume,
                },
            });
        }
    };
    let d = &unset.cue;
    Ok(SlotBell {
        on: crate::settings_keys::read_bool(db, keys.on, unset.on)?,
        cue: BellCue {
            sound_uuid: db.get_setting(keys.sound, d.sound_uuid.as_str())?.into(),
            vibration_pattern_uuid: db.get_setting(keys.pattern, d.vibration_pattern_uuid.as_str())?.into(),
            signal_mode: crate::settings_keys::read_signal_mode(db, keys.signal_mode, d.signal_mode)?,
            volume: crate::bell_volume::BellVolume::parse(&db.get_setting(keys.volume, "")?),
        },
    })
}

/// A Setup row's sound name, read by the slot's stored uuid; a failed
/// read is an error, never "Missing".
pub fn slot_sound_name(db: &Database, slot: BellSlot) -> crate::db::Result<ResolvedName> {
    resolve_sound_name(db, slot_bell(db, slot)?.cue.sound_uuid.as_str())
}

/// Same as `slot_sound_name` for the slot's pattern.
pub fn slot_pattern_name(db: &Database, slot: BellSlot) -> crate::db::Result<ResolvedName> {
    resolve_pattern_name(db, slot_bell(db, slot)?.cue.vibration_pattern_uuid.as_str())
}

/// The fields of a slot an edit sets; `None` leaves one as stored.
#[derive(Debug, Clone, Default)]
pub struct SlotEdit {
    pub on: Option<bool>,
    pub sound_uuid: Option<crate::db::BellSoundUuid>,
    pub pattern_uuid: Option<crate::db::VibrationPatternUuid>,
    pub signal_mode: Option<SignalMode>,
    pub volume: Option<crate::bell_volume::BellVolume>,
}

/// Set the fields `edit` names, in one write. A field set is stored
/// even when it equals the default, so the choice syncs; one left
/// alone is not touched.
pub fn edit_slot_bell(db: &Database, slot: BellSlot, edit: &SlotEdit) -> crate::db::Result<()> {
    match slot {
        BellSlot::BoxBreathCue(phase) => db.edit_box_breath_phase(phase, |row| edit_phase(row, edit)),
        _ => db.set_settings(&slot_settings(slot, edit)),
    }
}

/// The settings `edit` writes for a Starting or End slot; none for a
/// phase, which is a row (`edit_phase`).
pub(crate) fn slot_settings(slot: BellSlot, edit: &SlotEdit) -> Vec<(&'static str, String)> {
    let keys = match slot {
        BellSlot::Starting => starting_keys(),
        BellSlot::End(mode) => end_keys(mode),
        BellSlot::BoxBreathCue(_) => return Vec::new(),
    };
    [
        (keys.on, edit.on.map(|on| crate::settings_keys::format_bool(on).to_owned())),
        (keys.sound, edit.sound_uuid.as_ref().map(|u| u.as_str().to_owned())),
        (keys.pattern, edit.pattern_uuid.as_ref().map(|u| u.as_str().to_owned())),
        (keys.signal_mode, edit.signal_mode.map(|m| m.as_db_str().to_owned())),
        (keys.volume, edit.volume.map(|v| v.percent().to_string())),
    ]
    .into_iter()
    .filter_map(|(key, value)| Some((key, value?)))
    .collect()
}

/// `edit` on a Box Breath phase row.
pub(crate) fn edit_phase(row: &mut crate::breath::BoxBreathPhase, edit: &SlotEdit) {
    if let Some(on) = edit.on { row.enabled = on; }
    if let Some(sound) = &edit.sound_uuid { row.sound_uuid = sound.clone(); }
    if let Some(pattern) = &edit.pattern_uuid { row.pattern_uuid = pattern.clone(); }
    if let Some(mode) = edit.signal_mode { row.signal_mode = mode; }
    if let Some(volume) = edit.volume { row.volume = volume; }
}

/// Box-Breath per-phase cue config. Each phase carries its own
/// `BellCue` (or `None` when the phase row is disabled);
/// `master_enabled` is the user-facing "cues on / off" toggle the
/// Setup view shows above the per-phase rows.
#[derive(Debug, Clone, Default)]
pub struct BoxBreathCueConfig {
    pub master_enabled: bool,
    pub in_phase: Option<BellCue>,
    pub hold_in: Option<BellCue>,
    pub out_phase: Option<BellCue>,
    pub hold_out: Option<BellCue>,
}

impl BoxBreathCueConfig {
    /// Resolve a `Phase` to the configured cue, or
    /// `None` when the master toggle is off or the phase has no
    /// row configured.
    pub fn cue_for(&self, phase: Phase) -> Option<&BellCue> {
        if !self.master_enabled {
            return None;
        }
        match phase {
            Phase::In => self.in_phase.as_ref(),
            Phase::HoldIn => self.hold_in.as_ref(),
            Phase::Out => self.out_phase.as_ref(),
            Phase::HoldOut => self.hold_out.as_ref(),
        }
    }
}

// ── Cue config loaders ──────────────────────────────────────────────
//
// `*_cue_from_db` rebuild the per-cue config the Session needs at
// start time, from the settings rows the user has been editing in
// the Setup view. Centralised so the Android shell can build the
// same `BellCue` / `BoxBreathCueConfig` without re-implementing the
// per-key fallback / parse rules each time. Reads route through
// `settings_keys::read_*` so there's one canonical implementation
// of the get-or-default recipe.

/// Read the per-mode signal-mode override the user picked on the
/// Setup view's "Cues" toggle group. Defaults to `Both` (no extra
/// cap on top of per-bell signal_mode). Resolves the mode-keyed
/// setting internally via `settings_keys::signal_mode_key_for_mode`
/// so call sites stay in the `(db, SessionMode)` shape that every
/// other per-mode reader uses.
pub fn signal_mode_override_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<SignalMode> {
    let key = crate::settings_keys::signal_mode_key_for_mode(mode);
    read_signal_mode(db, key, SignalMode::Both)
}

impl SlotBell {
    /// What a slot reads as with nothing stored: off, except the end
    /// bell; bowl, pulse, Sound, the middle volume.
    pub fn default_for(slot: BellSlot) -> Self {
        Self {
            on: matches!(slot, BellSlot::End(_)),
            cue: BellCue {
                sound_uuid: match slot {
                    BellSlot::BoxBreathCue(Phase::In | Phase::Out) => crate::seeds::BUNDLED_AIR_UUID,
                    BellSlot::BoxBreathCue(_) => crate::seeds::BUNDLED_WOODBLOCK_UUID,
                    BellSlot::Starting | BellSlot::End(_) => BUNDLED_BOWL_UUID,
                }
                .into(),
                vibration_pattern_uuid: BUNDLED_PATTERN_PULSE_UUID.into(),
                signal_mode: SignalMode::Sound,
                volume: Default::default(),
            },
        }
    }
}

/// Starting-bell cue config from the persisted settings rows.
/// `None` when the user disabled the master starting-bell toggle, or
/// when `mode`'s Setup view doesn't show the starting bell (it's a
/// Timer setting; Session simply rings no starting bell).
pub fn starting_bell_cue_from_db(db: &Database, mode: SessionMode) -> crate::db::Result<Option<BellCue>> {
    if !crate::preset_config::setup_visibility(mode).starting_bell {
        return Ok(None);
    }
    let bell = slot_bell(db, BellSlot::Starting)?;
    Ok(bell.on.then_some(bell.cue))
}

/// End-bell cue config from the persisted settings rows. `None`
/// when the active session is stopwatch-only (no natural end) or
/// when the master end-bell toggle is off.
pub fn end_bell_cue_from_db(
    db: &Database,
    display: DisplayMode,
    mode: crate::db::SessionMode,
) -> crate::db::Result<Option<BellCue>> {
    if display.is_stopwatch() {
        return Ok(None);
    }
    let bell = slot_bell(db, BellSlot::End(mode))?;
    Ok(bell.on.then_some(bell.cue))
}

/// The display mode `mode`'s persisted Stopwatch switch selects —
/// what the End Bell row and the Manage Bells count follow on the
/// Setup view. Reads inside the caller's DB borrow.
pub fn display_mode_from_db(db: &Database, mode: crate::db::SessionMode) -> crate::db::Result<DisplayMode> {
    crate::settings_keys::stopwatch_from_db(db, mode).map(DisplayMode::from_stopwatch_flag)
}

/// What decides whether a Timer bell can ring: the end (none in
/// Stopwatch) and the mode's signal setting.
#[derive(Debug, Clone, Copy)]
pub struct RingLimits {
    pub end: Option<u64>,
    pub signal: SignalMode,
}

impl RingLimits {
    /// From the Timer's Setup: interval bells ring only in Timer.
    pub fn from_db(db: &Database) -> crate::db::Result<Self> {
        let stopwatch = crate::settings_keys::stopwatch_from_db(db, SessionMode::Timer)?;
        Ok(Self {
            end: if stopwatch { None } else { Some(u64::from(crate::settings_keys::timer_session_secs_from_db(db)?)) },
            signal: signal_mode_override_from_db(db, SessionMode::Timer)?,
        })
    }

    /// Whether a bell can ring in a session: the mode's signal setting
    /// leaves it something to play, and it can come before the end.
    pub fn rings(self, kind: IntervalBellKind, time: BellTime, jitter: BellTime, signal: SignalMode) -> bool {
        effective_signal_mode(signal, self.signal).is_some()
            && match kind {
                IntervalBellKind::Interval => self
                    .end
                    .is_none_or(|end| earliest_ring_secs(u64::from(time.secs), ringing_jitter(time, jitter).secs) < end),
                IntervalBellKind::FixedFromStart => fixed_from_start_target_secs(time.secs, self.end).is_some(),
                IntervalBellKind::FixedFromEnd => self.end.is_some_and(|end| fixed_from_end_target_secs(time.secs, end).is_some()),
            }
    }
}

/// Whether `mode` rings interval bells at all: they're a Timer setting,
/// under their own switch.
pub fn interval_bells_on(db: &Database, mode: SessionMode) -> crate::db::Result<bool> {
    Ok(crate::preset_config::setup_visibility(mode).interval_bells
        && read_bool(db, crate::settings_keys::INTERVAL_BELLS_ACTIVE_KEY, false)?)
}

/// The Bells subtitle's count: the switched-on bells that can ring.
pub fn interval_bells_count(db: &Database) -> crate::db::Result<usize> {
    let limits = RingLimits::from_db(db)?;
    Ok(db
        .list_interval_bells()?
        .iter()
        .filter(|b| b.enabled && limits.rings(b.kind, b.time, b.jitter, b.signal_mode))
        .count())
}

/// Per-session bell schedule from the persisted state: empty when
/// `mode`'s Setup view doesn't show the interval bells (they're a
/// Timer setting) or the master `interval_bells_active` toggle is
/// off; otherwise reads the interval-bell library and delegates the
/// per-row schedule construction to `build_active_bells`. Returns
/// `(bells, seed)` where `seed` is the xorshift64 seed Session uses for
/// jitter draws — derived from `time::seed_now()` so multiple
/// sessions in the same process don't draw identical jitter.
pub fn session_bells_from_db(
    db: &Database,
    total_target_secs: Option<u64>,
    mode: SessionMode,
) -> crate::db::Result<(Vec<ActiveBell>, u64)> {
    let seed = crate::time::seed_now();
    if !interval_bells_on(db, mode)? {
        return Ok((Vec::new(), seed));
    }
    Ok(build_active_bells(&db.list_interval_bells()?, total_target_secs, seed))
}

/// Setup-view End Bell row's display state given the persisted
/// master toggle and the active mode's stopwatch flag. Pure
/// decision: stopwatch sessions have no natural end, so the row
/// shows insensitive + collapsed regardless of the persisted toggle;
/// the persisted value stays untouched so flipping stopwatch off
/// brings the previous expanded state back. Used by the gtk shell's
/// `refresh_end_bell_dependent_ui` and the Android equivalent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndBellRowState {
    /// `true` → row expanded + the user can collapse it; the master
    /// toggle has its persisted value. `false` → row collapsed +
    /// non-interactive (stopwatch mode).
    pub active: bool,
    /// `true` → the row reacts to taps; `false` → greyed-out chrome.
    /// Mirrors `active` today but exposed separately because the
    /// gtk shell calls `set_enable_expansion(active)` AND
    /// `set_sensitive(sensitive)` — distinct GTK methods.
    pub sensitive: bool,
}

/// Compose the Setup-view End Bell row state from the persisted
/// master toggle and the active mode's stopwatch flag. Stopwatch
/// forces inactive + insensitive regardless of the persisted value.
pub fn end_bell_row_state(
    db: &Database,
    display: DisplayMode,
    mode: crate::db::SessionMode,
) -> crate::db::Result<EndBellRowState> {
    if display.is_stopwatch() {
        return Ok(EndBellRowState { active: false, sensitive: false });
    }
    let persisted_on = read_bool(db, crate::settings_keys::end_bell_active_key_for_mode(mode), true)?;
    Ok(EndBellRowState { active: persisted_on, sensitive: true })
}

/// Per-row switch state for an entry in the interval-bell library
/// list. The persisted `enabled` flag survives a stopwatch toggle
/// (so the user's intent returns when stopwatch flips off); the row
/// just renders inert when the bell can't fire in the current mode.
/// Parallels `end_bell_row_state` shape so every per-row switch
/// surface shares the same struct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BellRowSwitchState {
    /// `true` → the switch shows ON; `false` → OFF. Composed from
    /// the persisted `enabled` AND the not-inert predicate so
    /// inert-in-stopwatch bells visually flip OFF without touching
    /// the persisted flag.
    pub active: bool,
    /// `true` → the switch reacts to taps; `false` → greyed out
    /// (inert in this session-mode context).
    pub sensitive: bool,
}

/// A Manage Bells row's switch: a bell that can't ring (past the end,
/// timed from the end in Stopwatch, or muted) shows off and greyed,
/// without touching the saved `enabled` flag.
pub fn bell_row_switch_state(bell: &IntervalBell, limits: RingLimits) -> BellRowSwitchState {
    let rings = limits.rings(bell.kind, bell.time, bell.jitter, bell.signal_mode);
    BellRowSwitchState { active: bell.enabled && rings, sensitive: rings }
}

/// Box-Breath per-phase cue config from the settings + phase rows.
/// `master_enabled` reflects the user's toggle; Session checks the master flag + the per-phase
/// `Option<BellCue>` internally before emitting a phase cue.
pub fn box_breath_cues_from_db(db: &Database) -> crate::db::Result<BoxBreathCueConfig> {
    let master_enabled = read_bool(db, crate::settings_keys::BOXBREATH_CUES_ACTIVE_KEY, false)?;
    let load = |phase: Phase| -> crate::db::Result<Option<BellCue>> {
        let bell = slot_bell(db, BellSlot::BoxBreathCue(phase))?;
        Ok(bell.on.then_some(bell.cue))
    };
    Ok(BoxBreathCueConfig {
        master_enabled,
        in_phase: load(Phase::In)?,
        hold_in: load(Phase::HoldIn)?,
        out_phase: load(Phase::Out)?,
        hold_out: load(Phase::HoldOut)?,
    })
}

// ── Bell editor invariants ──────────────────────────────────────────

/// Defaults for a freshly-created interval bell. Used by every
/// shell's "Create new bell" affordance so an Android user adding
/// a bell gets the same starting point a gtk user does.
pub const DEFAULT_NEW_BELL_KIND: IntervalBellKind = IntervalBellKind::Interval;
pub const DEFAULT_NEW_BELL_TIME: BellTime = BellTime { secs: 300, unit: TimeUnit::Min };
pub const DEFAULT_NEW_BELL_SIGNAL_MODE: SignalMode = SignalMode::Sound;

/// Build per-session bell schedules from raw `interval_bells` DB
/// rows. Skips disabled rows; also skips `FixedFromEnd` rows when
/// `display` is true (no end to count backwards from).
/// Interval rows get an initial jittered roll for `next_ring_secs`
/// using xorshift64 seeded from `seed`; the advanced state is
/// returned so the caller (typically `Session`) can continue the
/// same deterministic sequence on subsequent reroll draws.
///
/// `total_target_secs` is the planned session duration: required for
/// `FixedFromEnd` resolution, ignored otherwise.
pub(crate) fn build_active_bells(
    rows: &[IntervalBell],
    total_target_secs: Option<u64>,
    seed: u64,
) -> (Vec<ActiveBell>, u64) {
    let mut state = seed.max(1);
    let mut bells = Vec::new();
    for row in rows {
        if !row.enabled {
            continue;
        }
        let schedule = match row.kind {
            IntervalBellKind::Interval => {
                let (r, next) = xorshift64(state);
                state = next;
                let jitter_secs = ringing_jitter(row.time, row.jitter).secs;
                BellSchedule::every(row.time.secs, jitter_secs, row.step.secs, total_target_secs, r)
            }
            IntervalBellKind::FixedFromStart => {
                match fixed_from_start_target_secs(row.time.secs, total_target_secs) {
                    Some(t) => BellSchedule::Fixed { target_secs: t, fired: None },
                    None => continue,
                }
            }
            IntervalBellKind::FixedFromEnd => {
                // A stopwatch has no end to count back from.
                let Some(total) = total_target_secs else { continue; };
                match fixed_from_end_target_secs(row.time.secs, total) {
                    Some(t) => BellSchedule::Fixed { target_secs: t, fired: None },
                    None => continue,
                }
            }
        };
        bells.push(ActiveBell {
            cue: BellCue {
                sound_uuid: row.sound_uuid.clone(),
                vibration_pattern_uuid: row.vibration_pattern_uuid.clone(),
                signal_mode: row.signal_mode,
                volume: row.volume,
            },
            schedule,
        });
    }
    (bells, state)
}

// ── xorshift64 ──────────────────────────────────────────────────────
//
// Stateless deterministic RNG used by the jitter-interval scheduling
// above and by the per-tick draws in `session::Session`. Callers
// thread the `u64` state through successive calls rather than
// holding mutable global state — keeps the algorithm pure and lets
// each session pick its own seed for tests / replay. Not crypto;
// don't use this for anything that needs to resist prediction.

/// One step of xorshift64 returning a unit-uniform `f64` in
/// `[0, 1)` and the advanced state. Caller threads `state` through
/// successive calls.
///
/// A `0` seed is internally bumped to `1` — xorshift64 outputs `0`
/// forever from a `0` seed, which would be a silent footgun.
pub fn xorshift64(state: u64) -> (f64, u64) {
    let mut s = state.max(1);
    s ^= s << 13;
    s ^= s >> 7;
    s ^= s << 17;
    // Top 53 bits → f64 in [0, 1) without losing precision.
    let unit = (s >> 11) as f64 / (1u64 << 53) as f64;
    (unit, s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixed_bell(target_secs: u64) -> ActiveBell {
        active(BellSchedule::Fixed { target_secs, fired: None })
    }

    /// An interval bell every `base_min` minutes ± `jitter_pct` % of it.
    fn interval_bell(base_min: u32, jitter_pct: u32, next_ring_secs: u64) -> ActiveBell {
        let mut schedule = BellSchedule::every(base_min * 60, base_min * 60 * jitter_pct / 100, 0, None, 0.5);
        if let BellSchedule::Interval { next_ring_secs: next, .. } = &mut schedule {
            *next = next_ring_secs;
        }
        active(schedule)
    }

    fn active(schedule: BellSchedule) -> ActiveBell {
        ActiveBell { cue: BellCue { signal_mode: SignalMode::Sound, ..cue("sound-uuid") }, schedule }
    }

    /// RNG fixture that returns a fixed value and counts how many times
    /// it was called. Used to prove tick consumes randomness only when
    /// it actually rerolls.
    struct CountedRng {
        value: f64,
        calls: u32,
    }
    impl CountedRng {
        fn new(value: f64) -> Self { Self { value, calls: 0 } }
        fn closure(&mut self) -> impl FnMut() -> f64 + '_ {
            || {
                self.calls += 1;
                self.value
            }
        }
    }

    // ── Fixed ──────────────────────────────────────────────────────────

    #[test]
    fn fixed_does_not_fire_before_target() {
        let mut bell = fixed_bell(60);
        let mut rng = CountedRng::new(0.5);
        assert!(!bell.tick(59, &mut rng.closure()));
        assert!(matches!(bell.schedule, BellSchedule::Fixed { fired: None, .. }));
        assert_eq!(rng.calls, 0);
    }

    #[test]
    fn fixed_fires_at_target_and_marks_fired() {
        let mut bell = fixed_bell(60);
        let mut rng = CountedRng::new(0.5);
        assert!(bell.tick(60, &mut rng.closure()));
        assert!(matches!(bell.schedule, BellSchedule::Fixed { fired: Some(true), .. }));
        assert_eq!(rng.calls, 0, "fixed bells must not consume rng draws");
    }

    #[test]
    fn fixed_fires_at_first_tick_past_target() {
        // Tick rate is per-second on the gtk shell, so elapsed steps
        // by ≥ 1s; the bell fires the first tick where elapsed crosses
        // target, even if elapsed jumped past it (e.g. backgrounded
        // app catching up).
        let mut bell = fixed_bell(60);
        let mut rng = CountedRng::new(0.5);
        assert!(bell.tick(75, &mut rng.closure()));
    }

    #[test]
    fn fixed_does_not_re_fire_after_initial_fire() {
        let mut bell = fixed_bell(60);
        let mut rng = CountedRng::new(0.5);
        assert!(bell.tick(60, &mut rng.closure()));
        // Subsequent ticks past the target must NOT fire again.
        assert!(!bell.tick(61, &mut rng.closure()));
        assert!(!bell.tick(120, &mut rng.closure()));
        assert!(!bell.tick(3600, &mut rng.closure()));
        assert_eq!(rng.calls, 0);
    }

    // ── Interval ───────────────────────────────────────────────────────

    #[test]
    fn interval_does_not_fire_before_next_ring() {
        let mut bell = interval_bell(5, 0, 300);
        let mut rng = CountedRng::new(0.5);
        assert!(!bell.tick(299, &mut rng.closure()));
        // Schedule unchanged, no rng consumed.
        assert!(matches!(
            bell.schedule,
            BellSchedule::Interval { next_ring_secs: 300, .. }
        ));
        assert_eq!(rng.calls, 0);
    }

    #[test]
    fn interval_fires_at_next_ring_and_rerolls() {
        let mut bell = interval_bell(5, 0, 300);
        let mut rng = CountedRng::new(0.5);
        assert!(bell.tick(300, &mut rng.closure()));
        // 5 min × 60 s = 300 s base. With jitter 0% the next ring is
        // exactly 300 s after the current one — so 600 s.
        assert!(matches!(
            bell.schedule,
            BellSchedule::Interval { next_ring_secs: 600, .. }
        ));
        assert_eq!(rng.calls, 1, "interval reroll must consume exactly one rng draw");
    }

    #[test]
    fn interval_with_jitter_picks_a_value_inside_the_window() {
        // jitter_pct=20 means the next ring is in [base * 0.8, base * 1.2].
        // For base=600 s (10 min), the window is [480, 720]. Test by
        // pinning rng to 0.0 (lower bound) and 1.0 (upper bound) and
        // checking the rerolled next_ring.
        let mut bell_lo = interval_bell(10, 20, 600);
        let mut rng_lo = CountedRng::new(0.0);
        assert!(bell_lo.tick(600, &mut rng_lo.closure()));
        if let BellSchedule::Interval { next_ring_secs, .. } = bell_lo.schedule {
            assert!(
                (1080..=1200).contains(&next_ring_secs),
                "lower-rng next_ring fell outside [1080, 1200]: got {next_ring_secs}"
            );
        } else {
            panic!("schedule shape changed");
        }

        let mut bell_hi = interval_bell(10, 20, 600);
        let mut rng_hi = CountedRng::new(1.0);
        assert!(bell_hi.tick(600, &mut rng_hi.closure()));
        if let BellSchedule::Interval { next_ring_secs, .. } = bell_hi.schedule {
            assert!(
                (1200..=1320).contains(&next_ring_secs),
                "upper-rng next_ring fell outside [1200, 1320]: got {next_ring_secs}"
            );
        } else {
            panic!("schedule shape changed");
        }
    }

    // ── Cross-shape ────────────────────────────────────────────────────

    // ── bell_title_key + label lookups ────────────────────────────────

    #[test]
    fn bell_title_key_interval_no_jitter() {
        let key = bell_title_key(&row(IntervalBellKind::Interval, 5, 0, true));
        assert_eq!(
            key,
            BellTitleKey::Every { time: BellTime::new(5, TimeUnit::Min), jitter: None, step: None }
        );
    }

    #[test]
    fn bell_title_key_interval_with_jitter() {
        let key = bell_title_key(&row(IntervalBellKind::Interval, 10, 20, true));
        assert_eq!(
            key,
            BellTitleKey::Every {
                time: BellTime::new(10, TimeUnit::Min),
                jitter: Some(BellTime::new(2, TimeUnit::Min)),
                step: None,
            }
        );
    }

    #[test]
    fn bell_title_key_fixed_from_start() {
        let key = bell_title_key(&row(IntervalBellKind::FixedFromStart, 7, 0, true));
        assert_eq!(key, BellTitleKey::At { time: BellTime::new(7, TimeUnit::Min) });
    }

    #[test]
    fn bell_title_key_fixed_from_end() {
        let key = bell_title_key(&row(IntervalBellKind::FixedFromEnd, 3, 0, true));
        assert_eq!(key, BellTitleKey::BeforeEnd { time: BellTime::new(3, TimeUnit::Min) });
    }

    #[test]
    fn sound_name_finds_match_by_uuid() {
        use crate::db::BellSoundCategory;
        let lib = vec![BellSound {
            id: 0,
            uuid: "u1".into(),
            name: "Bowl".into(),
            file_path: "s1.ogg".into(),
            is_bundled: true,
            mime_type: "audio/ogg".into(),
            category: BellSoundCategory::General,
            created_iso: "1970-01-01T00:00:00".into(),
        }];
        assert_eq!(sound_name("u1", &lib), ResolvedName::Resolved("Bowl".into()));
    }

    #[test]
    fn sound_name_is_missing_on_empty_or_stale_uuid() {
        assert_eq!(sound_name("", &[]), ResolvedName::Missing);
        assert_eq!(sound_name("stale", &[]), ResolvedName::Missing);
    }

    #[test]
    fn a_device_that_cannot_vibrate_says_what_still_plays() {
        // The choice stays as set, so it travels back to the phone
        // intact; the line says what this device does with it.
        assert_eq!(no_vibration_note(SignalMode::Vibration, false), Some(NoVibrationNote::Silent));
        assert_eq!(no_vibration_note(SignalMode::Both, false), Some(NoVibrationNote::SoundOnly));
        assert_eq!(no_vibration_note(SignalMode::Sound, false), None);
        for m in [SignalMode::Sound, SignalMode::Vibration, SignalMode::Both] {
            assert_eq!(no_vibration_note(m, true), None);
        }
    }

    #[test]
    fn a_bell_fires_only_what_both_gates_allow() {
        use SignalMode::{Both, Sound, Vibration};
        assert_eq!(effective_signal_mode(Both, Both), Some(Both));
        // The bell wants sound, the mode vibration: nothing.
        assert_eq!(effective_signal_mode(Sound, Vibration), None);
        assert_eq!(effective_signal_mode(Both, Sound), Some(Sound));
        assert_eq!(effective_signal_mode(Both, Vibration), Some(Vibration));
        assert_eq!(effective_signal_mode(Sound, Both), Some(Sound));
        assert_eq!(effective_signal_mode(Vibration, Both), Some(Vibration));
    }

    #[test]
    fn effective_signal_mode_collapses_to_variant_or_none() {
        assert_eq!(
            effective_signal_mode(SignalMode::Both, SignalMode::Both),
            Some(SignalMode::Both)
        );
        assert_eq!(
            effective_signal_mode(SignalMode::Both, SignalMode::Sound),
            Some(SignalMode::Sound)
        );
        assert_eq!(
            effective_signal_mode(SignalMode::Sound, SignalMode::Vibration),
            None
        );
    }

    fn cue(uuid: &str) -> BellCue {
        BellCue {
            sound_uuid: uuid.into(),
            vibration_pattern_uuid: "pattern".into(),
            signal_mode: SignalMode::Both,
            volume: Default::default(),
        }
    }

    #[test]
    fn box_breath_cue_master_off_suppresses_every_phase() {
        let cfg = BoxBreathCueConfig {
            master_enabled: false,
            in_phase: Some(cue("a")),
            hold_in: Some(cue("b")),
            out_phase: Some(cue("c")),
            hold_out: Some(cue("d")),
        };
        for phase in crate::db::Phase::all() {
            assert!(cfg.cue_for(*phase).is_none());
        }
    }

    #[test]
    fn box_breath_cue_master_on_returns_per_phase_or_none() {
        let cfg = BoxBreathCueConfig {
            master_enabled: true,
            in_phase: Some(cue("in")),
            hold_in: None,
            out_phase: Some(cue("out")),
            hold_out: None,
        };
        assert_eq!(
            cfg.cue_for(crate::db::Phase::In).map(|c| c.sound_uuid.as_str()),
            Some("in"),
        );
        assert!(cfg.cue_for(crate::db::Phase::HoldIn).is_none());
        assert_eq!(
            cfg.cue_for(crate::db::Phase::Out).map(|c| c.sound_uuid.as_str()),
            Some("out"),
        );
        assert!(cfg.cue_for(crate::db::Phase::HoldOut).is_none());
    }

    // ── build_active_bells ─────────────────────────────────────────────

    fn row(
        kind: IntervalBellKind,
        minutes: u32,
        jitter_pct: u32,
        enabled: bool,
    ) -> IntervalBell {
        IntervalBell {
            id: 0,
            uuid: "row-uuid".into(),
            kind,
            time: BellTime::new(minutes, TimeUnit::Min),
            jitter: BellTime::from_secs(minutes * 60 * jitter_pct / 100),
            step: BellTime::ZERO,
            sound_uuid: "row-sound".into(),
            vibration_pattern_uuid: "row-pattern".into(),
            signal_mode: SignalMode::Sound,
            enabled,
            created_iso: "1970-01-01T00:00:00".into(),
            volume: Default::default(),
        }
    }

    #[test]
    fn build_skips_disabled_rows() {
        let rows = vec![
            row(IntervalBellKind::Interval, 5, 0, false),
            row(IntervalBellKind::Interval, 10, 0, true),
        ];
        let (bells, _) = build_active_bells(&rows, Some(1800), 42);
        assert_eq!(bells.len(), 1);
        assert!(matches!(
            bells[0].schedule,
            BellSchedule::Interval { base_secs: 600, .. }
        ));
    }

    #[test]
    fn build_skips_fixed_from_end_when_stopwatch_on() {
        let rows = vec![
            row(IntervalBellKind::FixedFromEnd, 2, 0, true),
            row(IntervalBellKind::FixedFromStart, 5, 0, true),
        ];
        let (bells, _) = build_active_bells(&rows, None, 42);
        // FixedFromEnd dropped; FixedFromStart survives (it doesn't
        // need a session target).
        assert_eq!(bells.len(), 1);
        assert!(matches!(
            bells[0].schedule,
            BellSchedule::Fixed { target_secs: 300, .. }
        ));
    }

    #[test]
    fn build_advances_seed_for_each_interval_row() {
        let rows = vec![
            row(IntervalBellKind::Interval, 5, 50, true),
            row(IntervalBellKind::Interval, 10, 50, true),
            row(IntervalBellKind::Interval, 15, 50, true),
        ];
        let (_, seed_after) = build_active_bells(&rows, Some(3600), 42);
        // Three interval rows → three xorshift draws → state must
        // have moved off the seed.
        assert_ne!(seed_after, 42);
    }

    #[test]
    fn build_same_seed_yields_same_initial_schedules() {
        let rows = vec![
            row(IntervalBellKind::Interval, 5, 50, true),
            row(IntervalBellKind::Interval, 10, 50, true),
        ];
        let (a, sa) = build_active_bells(&rows, Some(3600), 12345);
        let (b, sb) = build_active_bells(&rows, Some(3600), 12345);
        assert_eq!(sa, sb);
        for (x, y) in a.iter().zip(b.iter()) {
            assert_eq!(x.schedule, y.schedule);
        }
    }

    #[test]
    fn build_fixed_rows_consume_no_rng_state() {
        let interval_only = vec![row(IntervalBellKind::Interval, 5, 0, true)];
        let mixed = vec![
            row(IntervalBellKind::FixedFromStart, 2, 0, true),
            row(IntervalBellKind::Interval, 5, 0, true),
            row(IntervalBellKind::FixedFromEnd, 1, 0, true),
        ];
        let (_, sa) = build_active_bells(&interval_only, Some(600), 7);
        let (_, sb) = build_active_bells(&mixed, Some(600), 7);
        // The Interval row is the only consumer of rng — both runs
        // must end at the same state.
        assert_eq!(sa, sb);
    }

    #[test]
    fn no_fire_consumes_no_rng_draw() {
        // Across both schedule shapes: a tick that doesn't fire never
        // calls rng(). Important for shells with a single shared RNG —
        // sequential bells in the dispatch loop must not perturb each
        // other's draws based on whether earlier bells fired.
        let mut interval = interval_bell(5, 20, 300);
        let mut fixed = fixed_bell(120);
        let mut rng = CountedRng::new(0.5);
        let mut closure = rng.closure();
        assert!(!interval.tick(60, &mut closure));
        assert!(!fixed.tick(60, &mut closure));
        drop(closure);
        assert_eq!(rng.calls, 0);
    }

    #[test]
    fn a_name_read_that_fails_is_an_error() {
        let db = Database::open_in_memory().unwrap();
        db.insert_bell_sound_with_uuid("s1", "Rain", "rain.ogg", false, "audio/ogg", crate::db::BellSoundCategory::General).unwrap();
        assert_eq!(resolve_sound_name(&db, "s1").unwrap(), ResolvedName::Resolved("Rain".into()));
        assert_eq!(resolve_sound_name(&db, "gone").unwrap(), ResolvedName::Missing);
        assert_eq!(resolve_sound_name(&db, "").unwrap(), ResolvedName::Missing);
        crate::db::test_helpers::sql(&db, "ALTER TABLE bell_sounds RENAME TO gone_sounds");
        assert!(resolve_sound_name(&db, "s1").is_err());
        crate::db::test_helpers::sql(&db, "ALTER TABLE vibration_patterns RENAME TO gone_patterns");
        assert!(resolve_pattern_name(&db, BUNDLED_PATTERN_PULSE_UUID).is_err());
    }

    #[test]
    fn every_slot_reads_what_it_writes() {
        use crate::breath::Phase;
        let db = Database::open_in_memory().unwrap();
        let slots = [
            BellSlot::Starting,
            BellSlot::End(SessionMode::Timer),
            BellSlot::End(SessionMode::Guided),
            BellSlot::BoxBreathCue(Phase::HoldOut),
        ];
        // A phase plays only a sound that fits it: here the user's own file.
        db.import_bell_sound("s1", "Mine", "/x/s1.ogg", "audio/ogg", crate::db::BellSoundCategory::BoxBreath).unwrap();
        for slot in slots {
            let bell = SlotBell {
                on: true,
                cue: BellCue {
                    vibration_pattern_uuid: "p1".into(),
                    volume: crate::bell_volume::BellVolume::from_percent(80.0),
                    ..cue("s1")
                },
            };
            let edit = SlotEdit {
                on: Some(bell.on),
                sound_uuid: Some(bell.cue.sound_uuid.clone()),
                pattern_uuid: Some(bell.cue.vibration_pattern_uuid.clone()),
                signal_mode: Some(bell.cue.signal_mode),
                volume: Some(bell.cue.volume),
            };
            edit_slot_bell(&db, slot, &edit).unwrap();
            assert_eq!(slot_bell(&db, slot).unwrap(), bell, "{slot:?}");
        }
        // Stored under the keys older versions and other devices read.
        assert_eq!(db.get_setting("starting_bell_active", "").unwrap(), "true");
        assert_eq!(db.get_setting("starting_bell_sound", "").unwrap(), "s1");
        assert_eq!(db.get_setting("starting_bell_pattern", "").unwrap(), "p1");
        assert_eq!(db.get_setting("starting_bell_signal_mode", "").unwrap(), "both");
        assert_eq!(db.get_setting("starting_bell_volume", "").unwrap(), "80");
        assert_eq!(db.get_setting("guided_end_bell_sound", "").unwrap(), "s1");
        // The other modes' end bells are untouched.
        assert_eq!(db.get_setting("boxbreath_end_bell_sound", "none").unwrap(), "none");
    }

    #[test]
    fn a_picked_default_is_stored() {
        // Picking the bowl where nothing is stored yet is a choice: it
        // is written and synced, so another device's older pick can't
        // replace it.
        let db = Database::open_in_memory().unwrap();
        let key = crate::settings_keys::end_bell_sound_key_for_mode(SessionMode::Timer);
        let bowl = SlotEdit { sound_uuid: Some(BUNDLED_BOWL_UUID.into()), ..Default::default() };
        edit_slot_bell(&db, BellSlot::End(SessionMode::Timer), &bowl).unwrap();
        assert_eq!(db.get_setting(key, "unset").unwrap(), BUNDLED_BOWL_UUID);
        // A field the edit leaves alone stays unset.
        assert_eq!(db.get_setting(crate::settings_keys::end_bell_pattern_key_for_mode(SessionMode::Timer), "unset").unwrap(), "unset");
    }

    #[test]
    fn an_unset_slot_reads_the_defaults() {
        use crate::breath::Phase;
        let db = Database::open_in_memory().unwrap();
        let default = |on| SlotBell {
            on,
            cue: BellCue {
                sound_uuid: BUNDLED_BOWL_UUID.into(),
                vibration_pattern_uuid: BUNDLED_PATTERN_PULSE_UUID.into(),
                signal_mode: SignalMode::Sound,
                volume: Default::default(),
            },
        };
        assert_eq!(slot_bell(&db, BellSlot::Starting).unwrap(), default(false));
        assert_eq!(slot_bell(&db, BellSlot::End(SessionMode::BoxBreath)).unwrap(), default(true));
        // A garbage type reads as Sound, as the session plays it.
        db.set_setting("starting_bell_signal_mode", "loud").unwrap();
        assert_eq!(slot_bell(&db, BellSlot::Starting).unwrap(), default(false));
        // A Box Breath phase whose row is missing reads as off, with its default sound.
        crate::db::test_helpers::sql(&db, "DELETE FROM box_breath_phases");
        let mut air = default(false);
        air.cue.sound_uuid = crate::seeds::BUNDLED_AIR_UUID.into();
        assert_eq!(slot_bell(&db, BellSlot::BoxBreathCue(Phase::In)).unwrap(), air);
    }

    // ── *_cue_from_db loaders ───────────────────────────────────────

    #[test]
    fn starting_bell_cue_from_db_is_none_when_master_off() {
        let db = Database::open_in_memory().unwrap();
        assert!(starting_bell_cue_from_db(&db, SessionMode::Timer).unwrap().is_none());
    }

    #[test]
    fn starting_bell_cue_from_db_returns_persisted_when_master_on() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("starting_bell_active", "true").unwrap();
        db.set_setting("starting_bell_sound", "custom-sound-uuid").unwrap();
        db.set_setting("starting_bell_pattern", "custom-pattern-uuid").unwrap();
        db.set_setting("starting_bell_signal_mode", "vibration").unwrap();
        let cue = starting_bell_cue_from_db(&db, SessionMode::Timer).unwrap().expect("master is on");
        assert_eq!(cue.sound_uuid, "custom-sound-uuid");
        assert_eq!(cue.vibration_pattern_uuid, "custom-pattern-uuid");
        assert_eq!(cue.signal_mode, SignalMode::Vibration);
    }

    #[test]
    fn starting_bell_cue_from_db_falls_back_to_bundled_defaults() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("starting_bell_active", "true").unwrap();
        let cue = starting_bell_cue_from_db(&db, SessionMode::Timer).unwrap().expect("master is on");
        assert_eq!(cue.sound_uuid, BUNDLED_BOWL_UUID);
        assert_eq!(cue.vibration_pattern_uuid, BUNDLED_PATTERN_PULSE_UUID);
        assert_eq!(cue.signal_mode, SignalMode::Sound);
    }

    #[test]
    fn end_bell_cue_from_db_is_none_for_stopwatch_session() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("timer_end_bell_active", "true").unwrap();
        assert!(end_bell_cue_from_db(&db, DisplayMode::Stopwatch, SessionMode::Timer).unwrap().is_none());
    }

    #[test]
    fn end_bell_cue_from_db_defaults_master_to_on() {
        // First-launch state — no per-mode active row at all. The
        // default matches the prior flat-key default (on).
        let db = Database::open_in_memory().unwrap();
        let cue = end_bell_cue_from_db(&db, DisplayMode::Countdown, SessionMode::Timer).unwrap()
            .expect("default-on");
        assert_eq!(cue.signal_mode, SignalMode::Sound);
    }

    #[test]
    fn end_bell_config_is_independent_per_mode() {
        // THE bug this change fixes: each mode's End Bell config
        // must read/write its own keys — a Guided change may not
        // leak into Timer.
        let db = Database::open_in_memory().unwrap();
        db.set_setting("guided_end_bell_active", "false").unwrap();
        db.set_setting("timer_end_bell_sound", "timer-bowl").unwrap();
        db.set_setting("guided_end_bell_sound", "guided-gong").unwrap();

        assert!(
            end_bell_cue_from_db(&db, DisplayMode::Countdown, SessionMode::Guided).unwrap().is_none(),
            "guided off must not silence timer",
        );
        let timer = end_bell_cue_from_db(&db, DisplayMode::Countdown, SessionMode::Timer).unwrap()
            .expect("timer stays default-on");
        assert_eq!(timer.sound_uuid, "timer-bowl");

        db.set_setting("guided_end_bell_active", "true").unwrap();
        let guided = end_bell_cue_from_db(&db, DisplayMode::Countdown, SessionMode::Guided).unwrap()
            .expect("guided re-enabled");
        assert_eq!(guided.sound_uuid, "guided-gong");
    }

    #[test]
    fn end_bell_ignores_dead_flat_keys() {
        // No-compat policy: a stale flat `end_bell_*` row (from a
        // pre-2026-07 DB) must be invisible to the per-mode reader.
        let db = Database::open_in_memory().unwrap();
        db.set_setting("end_bell_active", "false").unwrap();
        db.set_setting("end_bell_sound", "stale-uuid").unwrap();
        let cue = end_bell_cue_from_db(&db, DisplayMode::Countdown, SessionMode::Timer).unwrap()
            .expect("per-mode default-on wins over the dead flat off");
        assert_eq!(cue.sound_uuid, BUNDLED_BOWL_UUID, "stale flat sound ignored");
    }

    #[test]
    fn end_bell_row_state_reads_the_given_mode() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("boxbreath_end_bell_active", "false").unwrap();
        assert!(!end_bell_row_state(&db, DisplayMode::Countdown, SessionMode::BoxBreath).unwrap().active);
        assert!(end_bell_row_state(&db, DisplayMode::Countdown, SessionMode::Timer).unwrap().active);
    }

    // ── The Stopwatch switch drives the End Bell row and the count ──

    #[test]
    fn display_mode_follows_each_modes_stopwatch_switch() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(display_mode_from_db(&db, SessionMode::Timer).unwrap(), DisplayMode::Countdown);
        db.set_setting(crate::settings_keys::stopwatch_key_for_mode(SessionMode::Timer), "true").unwrap();
        assert_eq!(display_mode_from_db(&db, SessionMode::Timer).unwrap(), DisplayMode::Stopwatch);
        assert_eq!(
            display_mode_from_db(&db, SessionMode::BoxBreath).unwrap(),
            DisplayMode::Countdown,
            "each mode has its own switch",
        );
    }

    #[test]
    fn the_end_bell_row_is_off_and_greyed_in_stopwatch() {
        let db = Database::open_in_memory().unwrap();
        let row = end_bell_row_state(&db, DisplayMode::Stopwatch, SessionMode::Timer).unwrap();
        assert!(!row.active && !row.sensitive);
        let row = end_bell_row_state(&db, DisplayMode::Countdown, SessionMode::Timer).unwrap();
        assert!(row.active && row.sensitive, "the stored choice is back after Stopwatch");
    }

    #[test]
    fn stopwatch_leaves_the_stored_end_bell_choice_alone() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("timer_end_bell_active", "false").unwrap();
        let _ = end_bell_row_state(&db, DisplayMode::Stopwatch, SessionMode::Timer).unwrap();
        assert!(!end_bell_row_state(&db, DisplayMode::Countdown, SessionMode::Timer).unwrap().active);
    }

    #[test]
    fn the_bell_count_drops_before_end_bells_in_stopwatch() {
        let db = Database::open_in_memory().unwrap();
        for kind in [IntervalBellKind::Interval, IntervalBellKind::FixedFromEnd] {
            db.insert_interval_bell(&crate::db::IntervalBell { kind, time: BellTime::new(2, TimeUnit::Min), jitter: BellTime::ZERO, step: BellTime::ZERO, sound_uuid: crate::db::BellSoundUuid::new(BUNDLED_BOWL_UUID), vibration_pattern_uuid: crate::db::VibrationPatternUuid::new(BUNDLED_PATTERN_PULSE_UUID), signal_mode: SignalMode::Sound, ..crate::db::IntervalBell::new_default() })
            .unwrap();
        }
        assert_eq!(interval_bells_count(&db).unwrap(), 2);
        db.set_setting(crate::settings_keys::stopwatch_key_for_mode(SessionMode::Timer), "true").unwrap();
        assert_eq!(interval_bells_count(&db).unwrap(), 1, "a before-end bell can't ring");
    }

    /// #293: the count is what can ring before the Timer's set end.
    #[test]
    fn the_bell_count_leaves_out_bells_that_cannot_ring() {
        let db = Database::open_in_memory().unwrap();
        for (kind, min) in [
            (IntervalBellKind::FixedFromStart, 5),
            (IntervalBellKind::FixedFromStart, 30),
            (IntervalBellKind::Interval, 15),
            (IntervalBellKind::FixedFromEnd, 20),
        ] {
            db.insert_interval_bell(&crate::db::IntervalBell { kind, time: BellTime::new(min, TimeUnit::Min), jitter: BellTime::ZERO, step: BellTime::ZERO, sound_uuid: crate::db::BellSoundUuid::new(BUNDLED_BOWL_UUID), vibration_pattern_uuid: crate::db::VibrationPatternUuid::new(BUNDLED_PATTERN_PULSE_UUID), signal_mode: SignalMode::Sound, ..crate::db::IntervalBell::new_default() })
            .unwrap();
        }
        crate::settings_keys::set_timer_session_secs(&db, 600).unwrap();
        assert_eq!(interval_bells_count(&db).unwrap(), 1);
        crate::settings_keys::set_timer_session_secs(&db, 2400).unwrap();
        assert_eq!(interval_bells_count(&db).unwrap(), 4);
    }

    /// Manage Bells greys a switched-on bell that can't ring at the set
    /// length, as Stopwatch does; a switched-off one stays switchable.
    #[test]
    fn a_bell_that_cannot_ring_is_greyed_off() {
        let db = Database::open_in_memory().unwrap();
        crate::settings_keys::set_timer_session_secs(&db, 600).unwrap();
        let limits = RingLimits::from_db(&db).unwrap();
        let bell = |min: u32, enabled: bool| IntervalBell {
            enabled,
            ..timed_row(IntervalBellKind::FixedFromStart, BellTime::new(min, TimeUnit::Min), BellTime::ZERO, BellTime::ZERO)
        };
        assert_eq!(bell_row_switch_state(&bell(30, true), limits), BellRowSwitchState { active: false, sensitive: false });
        assert_eq!(bell_row_switch_state(&bell(5, true), limits), BellRowSwitchState { active: true, sensitive: true });
        assert_eq!(bell_row_switch_state(&bell(5, false), limits), BellRowSwitchState { active: false, sensitive: true });
        // Muted by the Timer's signal setting.
        let muted = RingLimits { signal: SignalMode::Vibration, ..limits };
        assert_eq!(bell_row_switch_state(&bell(5, true), muted), BellRowSwitchState { active: false, sensitive: false });
    }

    #[test]
    fn the_bell_count_skips_disabled_bells() {
        let db = Database::open_in_memory().unwrap();
        db.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::Interval, time: BellTime::new(5, TimeUnit::Min), ..crate::db::IntervalBell::new_default() })
        .unwrap();
        let row = db.list_interval_bells().unwrap().remove(0);
        db.update_interval_bell(&IntervalBell { enabled: false, ..row }).unwrap();
        assert_eq!(interval_bells_count(&db).unwrap(), 0);
    }

    #[test]
    fn a_box_breath_phase_without_a_row_gives_no_cue() {
        let db = Database::open_in_memory().unwrap();
        db.seed_box_breath_phases().unwrap();
        db.edit_box_breath_phase(Phase::Out, |p| p.enabled = true).unwrap();
        crate::db::test_helpers::sql(&db, "DELETE FROM box_breath_phases WHERE phase = 'in'");
        let cfg = box_breath_cues_from_db(&db).unwrap();
        assert!(cfg.in_phase.is_none() && cfg.hold_in.is_none() && cfg.hold_out.is_none());
        assert!(cfg.out_phase.is_some(), "the others are read as stored");
    }

    #[test]
    fn a_phase_without_a_fitting_sound_plays_its_default() {
        use crate::seeds::{BUNDLED_AIR_UUID, BUNDLED_WOODBLOCK_UUID};
        let db = Database::open_in_memory().unwrap();
        db.seed_bundled_bell_sounds(|f| f.to_string()).unwrap();
        db.seed_all_non_audio().unwrap();
        db.import_bell_sound("b-1", "Mine", "/x/mine.ogg", "audio/ogg", crate::db::BellSoundCategory::BoxBreath).unwrap();
        db.set_setting("boxbreath_cues_active", "true").unwrap();
        for &phase in Phase::all() {
            db.edit_box_breath_phase(phase, |p| p.enabled = true).unwrap();
            assert_eq!(db.get_box_breath_phase(phase).unwrap().unwrap().sound_uuid.as_str(), BUNDLED_BOWL_UUID, "stored as before");
        }
        db.edit_box_breath_phase(Phase::HoldOut, |p| p.sound_uuid = "b-1".into()).unwrap();
        let cfg = box_breath_cues_from_db(&db).unwrap();
        let sound = |c: &Option<BellCue>| c.as_ref().unwrap().sound_uuid.to_string();
        assert_eq!(sound(&cfg.in_phase), BUNDLED_AIR_UUID);
        assert_eq!(sound(&cfg.out_phase), BUNDLED_AIR_UUID);
        assert_eq!(sound(&cfg.hold_in), BUNDLED_WOODBLOCK_UUID);
        assert_eq!(sound(&cfg.hold_out), "b-1", "the user's pick stays");
        // The chooser's tick and the Bells page's row read the same.
        assert_eq!(slot_bell(&db, BellSlot::BoxBreathCue(Phase::In)).unwrap().cue.sound_uuid.as_str(), BUNDLED_AIR_UUID);
        assert_eq!(slot_sound_name(&db, BellSlot::BoxBreathCue(Phase::In)).unwrap(), ResolvedName::Resolved("Air".into()));
        assert_eq!(slot_sound_name(&db, BellSlot::BoxBreathCue(Phase::HoldIn)).unwrap(), ResolvedName::Resolved("Woodblock".into()));
    }

    #[test]
    fn box_breath_cues_from_db_reflects_master_toggle() {
        let db = Database::open_in_memory().unwrap();
        let off = box_breath_cues_from_db(&db).unwrap();
        assert!(!off.master_enabled);
        db.set_setting("boxbreath_cues_active", "true").unwrap();
        let on = box_breath_cues_from_db(&db).unwrap();
        assert!(on.master_enabled);
    }

    #[test]
    fn signal_mode_override_from_db_defaults_to_both() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(
            signal_mode_override_from_db(&db, SessionMode::Timer).unwrap(),
            SignalMode::Both,
        );
    }

    #[test]
    fn signal_mode_override_from_db_reads_persisted_value() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("timer_signal_mode", "sound").unwrap();
        assert_eq!(
            signal_mode_override_from_db(&db, SessionMode::Timer).unwrap(),
            SignalMode::Sound,
        );
    }

    #[test]
    fn session_bells_from_db_is_empty_when_master_off() {
        let db = Database::open_in_memory().unwrap();
        let (bells, _seed) = session_bells_from_db(&db, Some(600), SessionMode::Timer).unwrap();
        assert!(bells.is_empty(), "master off must yield empty schedule");
    }

    // ── Each bell's own volume ─────────────────────────────────────

    use crate::bell_volume::BellVolume;
    use crate::settings_keys::{end_bell_volume_key_for_mode, STARTING_BELL_VOLUME_KEY};

    #[test]
    fn the_starting_bell_cue_carries_its_volume() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("starting_bell_active", "true").unwrap();
        let cue = starting_bell_cue_from_db(&db, SessionMode::Timer).unwrap().unwrap();
        assert_eq!(cue.volume, BellVolume::default(), "unset is the middle");
        db.set_setting(STARTING_BELL_VOLUME_KEY, "30").unwrap();
        let cue = starting_bell_cue_from_db(&db, SessionMode::Timer).unwrap().unwrap();
        assert_eq!(cue.volume, BellVolume::from_percent(30.0));
    }

    #[test]
    fn each_modes_end_bell_cue_carries_its_own_volume() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting(end_bell_volume_key_for_mode(SessionMode::Timer), "20").unwrap();
        db.set_setting(end_bell_volume_key_for_mode(SessionMode::Guided), "80").unwrap();
        let volume = |mode| end_bell_cue_from_db(&db, DisplayMode::Countdown, mode).unwrap().unwrap().volume;
        assert_eq!(volume(SessionMode::Timer), BellVolume::from_percent(20.0));
        assert_eq!(volume(SessionMode::Guided), BellVolume::from_percent(80.0));
        assert_eq!(volume(SessionMode::BoxBreath), BellVolume::default());
    }

    #[test]
    fn a_bad_stored_volume_is_repaired() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("starting_bell_active", "true").unwrap();
        db.set_setting(STARTING_BELL_VOLUME_KEY, "loud").unwrap();
        assert_eq!(
            starting_bell_cue_from_db(&db, SessionMode::Timer).unwrap().unwrap().volume,
            BellVolume::default(),
        );
    }

    #[test]
    fn each_box_breath_cue_carries_its_phases_volume() {
        let db = Database::open_in_memory().unwrap();
        db.seed_box_breath_phases().unwrap();
        db.set_setting("boxbreath_cues_active", "true").unwrap();
        for (phase, volume) in [(Phase::In, 40.0), (Phase::Out, 90.0)] {
            db.set_box_breath_phase(
                phase, true, SignalMode::Sound, BUNDLED_BOWL_UUID,
                BUNDLED_PATTERN_PULSE_UUID, BellVolume::from_percent(volume),
            )
            .unwrap();
        }
        let cues = box_breath_cues_from_db(&db).unwrap();
        assert_eq!(cues.in_phase.unwrap().volume, BellVolume::from_percent(40.0));
        assert_eq!(cues.out_phase.unwrap().volume, BellVolume::from_percent(90.0));
    }

    #[test]
    fn each_interval_bell_carries_its_rows_volume() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("interval_bells_active", "true").unwrap();
        for _ in 0..2 {
            db.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::Interval, time: BellTime::new(5, TimeUnit::Min), ..crate::db::IntervalBell::new_default() })
            .unwrap();
        }
        let rows = db.list_interval_bells().unwrap();
        db.update_interval_bell(&IntervalBell { volume: BellVolume::from_percent(15.0), ..rows[1].clone() }).unwrap();
        let (bells, _) =
            session_bells_from_db(&db, Some(600), SessionMode::Timer).unwrap();
        let volumes: Vec<BellVolume> = bells.iter().map(|b| b.cue.volume).collect();
        assert_eq!(volumes, vec![BellVolume::default(), BellVolume::from_percent(15.0)]);
    }

    // ── Timer-only bells ───────────────────────────────────────────
    //
    // The starting bell and the interval bells are Timer settings:
    // Guided and Box Breath hide their rows, so they must never ring
    // there either, whatever the shared settings say (issue #3).

    /// Every mode. The match fails to compile when a variant is added,
    /// so the list can't silently miss one.
    fn every_mode() -> [SessionMode; 3] {
        let all = [SessionMode::Timer, SessionMode::BoxBreath, SessionMode::Guided];
        for mode in all {
            match mode {
                SessionMode::Timer | SessionMode::BoxBreath | SessionMode::Guided => {}
            }
        }
        all
    }

    const EVERY_KIND: [IntervalBellKind; 3] = [
        IntervalBellKind::Interval,
        IntervalBellKind::FixedFromStart,
        IntervalBellKind::FixedFromEnd,
    ];

    /// Starting bell and interval bells switched on, with one enabled
    /// bell of every kind, each due one minute in.
    fn db_with_every_bell_on() -> Database {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("interval_bells_active", "true").unwrap();
        db.set_setting("starting_bell_active", "true").unwrap();
        for kind in EVERY_KIND {
            db.insert_interval_bell(&crate::db::IntervalBell { kind, time: BellTime::new(1, TimeUnit::Min), jitter: BellTime::ZERO, step: BellTime::ZERO, sound_uuid: crate::db::BellSoundUuid::new(BUNDLED_BOWL_UUID), vibration_pattern_uuid: crate::db::VibrationPatternUuid::new(BUNDLED_PATTERN_PULSE_UUID), signal_mode: SignalMode::Sound, ..crate::db::IntervalBell::new_default() })
            .unwrap();
        }
        db
    }

    fn bells_for(db: &Database, display: DisplayMode, mode: SessionMode) -> Vec<ActiveBell> {
        let target = (display == DisplayMode::Countdown).then_some(600);
        session_bells_from_db(db, target, mode).unwrap().0
    }

    #[test]
    fn timer_gets_interval_bells_of_every_kind() {
        let db = db_with_every_bell_on();
        assert_eq!(bells_for(&db, DisplayMode::Countdown, SessionMode::Timer).len(), 3);
        // Stopwatch has no end to count back from.
        assert_eq!(bells_for(&db, DisplayMode::Stopwatch, SessionMode::Timer).len(), 2);
    }

    #[test]
    fn guided_and_box_breath_get_no_interval_bells() {
        let db = db_with_every_bell_on();
        for mode in [SessionMode::Guided, SessionMode::BoxBreath] {
            for display in [DisplayMode::Countdown, DisplayMode::Stopwatch] {
                let bells = bells_for(&db, display, mode);
                assert!(bells.is_empty(), "{mode:?} {display:?}: {}", bells.len());
            }
        }
    }

    #[test]
    fn only_timer_gets_the_starting_bell() {
        let db = db_with_every_bell_on();
        assert!(starting_bell_cue_from_db(&db, SessionMode::Timer).unwrap().is_some());
        assert!(starting_bell_cue_from_db(&db, SessionMode::Guided).unwrap().is_none());
        assert!(starting_bell_cue_from_db(&db, SessionMode::BoxBreath).unwrap().is_none());
    }

    /// What the Setup view shows and what rings are one decision: a
    /// bell rings in a mode exactly when that mode shows its row.
    #[test]
    fn a_bell_rings_in_a_mode_exactly_when_its_row_is_shown() {
        let db = db_with_every_bell_on();
        for mode in every_mode() {
            let shown = crate::preset_config::setup_visibility(mode);
            for display in [DisplayMode::Countdown, DisplayMode::Stopwatch] {
                assert_eq!(
                    !bells_for(&db, display, mode).is_empty(),
                    shown.interval_bells,
                    "interval bells, {mode:?} {display:?}",
                );
            }
            assert_eq!(
                starting_bell_cue_from_db(&db, mode).unwrap().is_some(),
                shown.starting_bell,
                "starting bell, {mode:?}",
            );
        }
    }

    #[test]
    fn other_modes_leave_the_timer_bells_untouched() {
        let db = db_with_every_bell_on();
        let library_before = db.list_interval_bells().unwrap();
        for mode in [SessionMode::Guided, SessionMode::BoxBreath] {
            let _ = bells_for(&db, DisplayMode::Countdown, mode);
            let _ = starting_bell_cue_from_db(&db, mode).unwrap();
        }
        assert_eq!(db.get_setting("interval_bells_active", "").unwrap(), "true");
        assert_eq!(db.get_setting("starting_bell_active", "").unwrap(), "true");
        let library_after = db.list_interval_bells().unwrap();
        assert_eq!(
            library_after.iter().map(|b| (&b.uuid, b.enabled)).collect::<Vec<_>>(),
            library_before.iter().map(|b| (&b.uuid, b.enabled)).collect::<Vec<_>>(),
        );
        assert_eq!(bells_for(&db, DisplayMode::Countdown, SessionMode::Timer).len(), 3);
        assert!(starting_bell_cue_from_db(&db, SessionMode::Timer).unwrap().is_some());
    }

    /// A whole session, built the way both shells build it, from a
    /// database with every bell switched on. Returns how often each
    /// Timer-only bell fired over the session plus a minute of
    /// overtime.
    fn timer_only_bells_fired(db: &Database, shape: crate::session::SessionShape) -> (usize, usize) {
        use crate::session::{Effect, Session, SessionSettings};
        use std::time::Duration;
        let mode = shape.mode();
        let target = shape.target_secs().map(u64::from);
        let (bells, bell_rng_seed) = session_bells_from_db(db, target, mode).unwrap();
        let settings = SessionSettings {
            shape,
            prep_secs: None,
            bells,
            bell_rng_seed,
            signal_mode_override: SignalMode::Both,
            starting_bell: starting_bell_cue_from_db(db, mode).unwrap(),
            end_bell: None,
            box_breath_cues: None,
            auto_finish: false,
        };
        let start = Duration::from_secs(100);
        let (mut session, mut effects) = Session::start(settings, start);
        for secs in 1..=660 {
            effects.extend(session.tick(start + Duration::from_secs(secs)));
        }
        let count = |pred: fn(&Effect) -> bool| effects.iter().filter(|e| pred(e)).count();
        (
            count(|e| matches!(e, Effect::Fire { channel: crate::session::FireChannel::Starting, .. })),
            count(|e| matches!(e, Effect::Fire { channel: crate::session::FireChannel::Interval, breath: None, .. })),
        )
    }

    #[test]
    fn a_timer_session_rings_its_bells() {
        // Control for the test below: the same setup does ring in Timer.
        use crate::session::SessionShape;
        let db = db_with_every_bell_on();
        let (starting, interval) =
            timer_only_bells_fired(&db, SessionShape::TimerCountdown { target_secs: 600 });
        assert_eq!(starting, 1);
        assert!(interval >= 3, "{interval}");
    }

    #[test]
    fn guided_and_box_breath_sessions_never_ring_timer_bells() {
        use crate::breath::BreathPattern;
        use crate::session::SessionShape;
        let db = db_with_every_bell_on();
        for shape in [
            SessionShape::Guided { duration_secs: 600, track_secs: 600, stopwatch: false },
            SessionShape::Guided { duration_secs: 600, track_secs: 600, stopwatch: true },
            SessionShape::BoxBreathCountdown { pattern: BreathPattern::box_breath(), target_secs: 600 },
            SessionShape::BoxBreathStopwatch { pattern: BreathPattern::box_breath() },
        ] {
            let label = format!("{shape:?}");
            assert_eq!(timer_only_bells_fired(&db, shape), (0, 0), "{label}");
        }
    }

    // ── Times in seconds, jitter as a time, step ──────────────────

    fn timed_row(kind: IntervalBellKind, time: BellTime, jitter: BellTime, step: BellTime) -> IntervalBell {
        IntervalBell { time, jitter, step, ..row(kind, 1, 0, true) }
    }

    fn next_ring(bell: &ActiveBell) -> u64 {
        match bell.schedule {
            BellSchedule::Interval { next_ring_secs, .. } => next_ring_secs,
            BellSchedule::Fixed { .. } => panic!("not an interval bell"),
        }
    }

    #[test]
    fn a_bell_set_in_seconds_rings_at_that_second() {
        let s = |n| BellTime::new(n, TimeUnit::Sec);
        let rows = vec![
            timed_row(IntervalBellKind::FixedFromStart, s(90), BellTime::ZERO, BellTime::ZERO),
            timed_row(IntervalBellKind::FixedFromEnd, s(30), BellTime::ZERO, BellTime::ZERO),
        ];
        let (bells, _) = build_active_bells(&rows, Some(600), 42);
        let targets: Vec<_> = bells
            .iter()
            .map(|b| match b.schedule {
                BellSchedule::Fixed { target_secs, .. } => target_secs,
                BellSchedule::Interval { .. } => panic!("fixed bells only"),
            })
            .collect();
        assert_eq!(targets, [90, 570]);
    }

    #[test]
    fn a_jitter_in_seconds_bounds_each_gap() {
        let row = timed_row(
            IntervalBellKind::Interval,
            BellTime::new(7, TimeUnit::Min),
            BellTime::new(1, TimeUnit::Min),
            BellTime::ZERO,
        );
        for (draw, second) in [(0.0, 780), (0.999_999, 900)] {
            let (mut bells, _) = build_active_bells(std::slice::from_ref(&row), None, 7);
            let first = next_ring(&bells[0]);
            assert!((360..=480).contains(&first), "first ring at {first}");
            let mut rng = CountedRng::new(draw);
            assert!(bells[0].tick(first, &mut rng.closure()));
            assert_eq!(next_ring(&bells[0]), second, "draw {draw}");
        }
    }

    #[test]
    fn each_ring_keeps_to_its_own_planned_time() {
        // Every 5 min ±1 min, first ring drawn late at 5:59.
        let mut bell = interval_bell(5, 20, 359);
        for (draw, second) in [(0.0, 540), (0.999_999, 660)] {
            let mut late = bell.clone();
            let mut rng = CountedRng::new(draw);
            assert!(late.tick(359, &mut rng.closure()));
            assert_eq!(next_ring(&late), second, "draw {draw}");
        }
        let mut rng = CountedRng::new(0.5);
        assert!(bell.tick(359, &mut rng.closure()));
        assert!(bell.tick(600, &mut rng.closure()));
        assert_eq!(next_ring(&bell), 900, "the third is planned at 15:00");
    }

    /// A bell with no time (an old row or event with no minutes)
    /// rings once a second instead of hanging the tick.
    #[test]
    fn a_bell_with_no_time_still_moves_on() {
        let mut bell = interval_bell(0, 0, 1);
        let mut rng = CountedRng::new(0.5);
        assert!(bell.tick(1, &mut rng.closure()));
        assert_eq!(next_ring(&bell), 2);
    }

    #[test]
    fn a_ring_that_can_come_before_the_end_does() {
        let rings = |jitter, draw| {
            let mut bell = interval_bell(5, 0, 0);
            bell.schedule = BellSchedule::every(300, jitter, 0, Some(1800), draw);
            let mut rng = CountedRng::new(draw);
            let mut at = vec![next_ring(&bell)];
            while at.len() < 7 {
                let due = next_ring(&bell);
                assert!(bell.tick(due, &mut rng.closure()));
                at.push(next_ring(&bell));
            }
            at
        };
        // Every 5 min ±1 min in 30 min: the sixth, planned at 30:00,
        // lands between 29:00 and 29:59; the seventh is past the end.
        assert_eq!(rings(60, 0.0), [240, 540, 840, 1140, 1440, 1740, 2040]);
        assert_eq!(rings(60, 0.999_999), [360, 660, 960, 1260, 1560, 1799, 2160]);
        // Without jitter: 30:00 is the end, not a ring before it.
        assert_eq!(rings(0, 0.5), [300, 600, 900, 1200, 1500, 1800, 2100]);
    }

    #[test]
    fn a_jitter_is_capped_at_half_the_time() {
        let row = timed_row(
            IntervalBellKind::Interval,
            BellTime::new(60, TimeUnit::Sec),
            BellTime::new(45, TimeUnit::Sec),
            BellTime::ZERO,
        );
        for (draw, second) in [(0.0, 90), (0.999_999, 150)] {
            let (mut bells, _) = build_active_bells(std::slice::from_ref(&row), None, 7);
            let first = next_ring(&bells[0]);
            assert!((30..=90).contains(&first), "first ring at {first}");
            let mut rng = CountedRng::new(draw);
            assert!(bells[0].tick(first, &mut rng.closure()));
            assert_eq!(next_ring(&bells[0]), second, "draw {draw}");
        }
        let db = Database::open_in_memory().unwrap();
        db.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::Interval, time: row.time, jitter: row.jitter, step: row.step, ..crate::db::IntervalBell::new_default() })
        .unwrap();
        assert_eq!(db.list_interval_bells().unwrap()[0].jitter, BellTime::new(45, TimeUnit::Sec));
    }

    fn every_60_s_growing_by_5() -> Vec<ActiveBell> {
        let row = timed_row(
            IntervalBellKind::Interval,
            BellTime::new(60, TimeUnit::Sec),
            BellTime::ZERO,
            BellTime::new(5, TimeUnit::Sec),
        );
        build_active_bells(&[row], None, 7).0
    }

    #[test]
    fn a_step_grows_each_gap() {
        let mut bells = every_60_s_growing_by_5();
        let mut rings = vec![next_ring(&bells[0])];
        let mut rng = CountedRng::new(0.5);
        for _ in 0..3 {
            let due = next_ring(&bells[0]);
            assert!(bells[0].tick(due, &mut rng.closure()));
            rings.push(next_ring(&bells[0]));
        }
        assert_eq!(rings, [60, 125, 195, 270]);
    }

    #[test]
    fn a_step_survives_a_time_jump() {
        let mut bells = every_60_s_growing_by_5();
        let mut rng = CountedRng::new(0.5);
        assert!(!bells[0].tick(59, &mut rng.closure()));
        assert!(bells[0].tick(200, &mut rng.closure()));
        assert_eq!(next_ring(&bells[0]), 270);
        assert!(!bells[0].tick(269, &mut rng.closure()));
        assert!(bells[0].tick(270, &mut rng.closure()));
    }

    #[test]
    fn a_fixed_bell_keeps_no_jitter_or_step() {
        let (j, st) = (BellTime::new(30, TimeUnit::Sec), BellTime::new(5, TimeUnit::Sec));
        assert_eq!(bell_kind_offsets(IntervalBellKind::Interval, j, st), (j, st));
        for kind in [IntervalBellKind::FixedFromStart, IntervalBellKind::FixedFromEnd] {
            assert_eq!(bell_kind_offsets(kind, j, st), (BellTime::ZERO, BellTime::ZERO));
        }
    }

    #[test]
    fn the_title_key_carries_each_time_with_its_unit() {
        let row = timed_row(
            IntervalBellKind::Interval,
            BellTime::new(120, TimeUnit::Sec),
            BellTime::new(1, TimeUnit::Min),
            BellTime::new(5, TimeUnit::Sec),
        );
        // A jitter over half the time shows as it rings.
        let over = IntervalBell { jitter: BellTime::new(3, TimeUnit::Min), ..row.clone() };
        assert_eq!(
            bell_title_key(&row),
            BellTitleKey::Every {
                time: BellTime::new(120, TimeUnit::Sec),
                jitter: Some(BellTime::new(1, TimeUnit::Min)),
                step: Some(BellTime::new(5, TimeUnit::Sec)),
            }
        );
        assert_eq!(
            bell_title_key(&over),
            BellTitleKey::Every {
                time: BellTime::new(120, TimeUnit::Sec),
                jitter: Some(BellTime::new(1, TimeUnit::Min)),
                step: Some(BellTime::new(5, TimeUnit::Sec)),
            }
        );
    }

    // ── grid_ring_secs ────────────────────────────────────────────

    #[test]
    fn grid_ring_with_zero_jitter_is_exactly_base_minutes() {
        // No jitter → the ring is the planned time regardless
        // of random_unit. random_unit gets ignored entirely.
        assert_eq!(grid_ring_secs(300, 0, None, 0.0), 300);
        assert_eq!(grid_ring_secs(300, 0, None, 0.5), 300);
        assert_eq!(grid_ring_secs(300, 0, None, 0.999), 300);
        assert_eq!(grid_ring_secs(600, 0, None, 0.5), 600);
    }

    #[test]
    fn grid_ring_with_random_unit_at_centre_is_exactly_base() {
        assert_eq!(grid_ring_secs(540, 162, None, 0.5), 540);
        assert_eq!(grid_ring_secs(1080, 162, None, 0.5), 1080);
    }

    #[test]
    fn grid_ring_random_unit_at_zero_lands_at_lower_bound() {
        // random_unit=0.0 → -span offset from base. For base=9 ±30%,
        // span = 540 * 0.30 = 162, so 540 - 162 = 378.
        assert_eq!(grid_ring_secs(540, 162, None, 0.0), 378);
    }

    #[test]
    fn grid_ring_random_unit_just_below_one_lands_near_upper_bound() {
        // random_unit just below 1.0 → just below +span. For base=9 ±30%,
        // upper bound is 540 + 162 = 702.
        let v = grid_ring_secs(540, 162, None, 0.9999);
        assert!((700..=702).contains(&v), "got {v}");
    }

    #[test]
    fn grid_ring_stays_within_jitter_window_for_every_unit() {
        let base = 9 * 60u64;
        let jitter_pct = 30u32;
        let span = base as f64 * f64::from(jitter_pct) / 100.0;
        let lo = (base as f64 - span).round() as u64;
        let hi = (base as f64 + span).round() as u64;
        for i in 0..=10 {
            let u = f64::from(i) / 10.0;
            let v = grid_ring_secs(base, 162, None, u);
            assert!(v >= lo && v <= hi,
                "u={u} produced {v} outside [{lo}, {hi}]");
        }
    }

    #[test]
    fn grid_ring_zero_minutes_clamps_to_one_second() {
        // base=0 doesn't make sense (UI prevents it via SpinRow min),
        // but the helper still has to return a usable u64 — clamping
        // to 1 second is the harmless choice.
        assert_eq!(grid_ring_secs(0, 0, None, 0.5), 1);
    }

    // ── fixed_from_start_target_secs ──────────────────────────────

    #[test]
    fn fixed_from_start_returns_offset_when_inside_target() {
        assert_eq!(fixed_from_start_target_secs(600, Some(1800)), Some(600));
    }

    #[test]
    fn fixed_from_start_returns_offset_in_stopwatch_mode() {
        assert_eq!(fixed_from_start_target_secs(600, None), Some(600));
    }

    #[test]
    fn fixed_from_start_is_none_at_zero_offset() {
        assert_eq!(fixed_from_start_target_secs(0, Some(1800)), None);
        assert_eq!(fixed_from_start_target_secs(0, None), None);
    }

    #[test]
    fn fixed_from_start_is_none_at_or_beyond_target() {
        assert_eq!(fixed_from_start_target_secs(1800, Some(1800)), None);
        assert_eq!(fixed_from_start_target_secs(2700, Some(1800)), None);
    }

    // ── fixed_from_end_target_secs ────────────────────────────────

    #[test]
    fn fixed_from_end_returns_target_minus_offset() {
        assert_eq!(fixed_from_end_target_secs(300, 1800), Some(1500));
    }

    #[test]
    fn fixed_from_end_is_none_at_zero_offset() {
        assert_eq!(fixed_from_end_target_secs(0, 1800), None);
    }

    #[test]
    fn fixed_from_end_is_none_at_or_beyond_total() {
        assert_eq!(fixed_from_end_target_secs(1800, 1800), None);
        assert_eq!(fixed_from_end_target_secs(2700, 1800), None);
    }

    // ── xorshift64 ───────────────────────────────────────────────

    #[test]
    fn xorshift64_unit_is_in_half_open_zero_one() {
        let mut state = 12345u64;
        for _ in 0..10_000 {
            let (u, next) = xorshift64(state);
            assert!((0.0..1.0).contains(&u), "unit out of [0,1): {u}");
            state = next;
        }
    }

    #[test]
    fn xorshift64_same_seed_yields_same_sequence() {
        use crate::test_macros::assert_f64_eq;
        let mut a = 42u64;
        let mut b = 42u64;
        for _ in 0..100 {
            let (ua, na) = xorshift64(a);
            let (ub, nb) = xorshift64(b);
            assert_f64_eq!(ua, ub);
            assert_eq!(na, nb);
            a = na;
            b = nb;
        }
    }

    #[test]
    fn xorshift64_zero_seed_is_bumped_to_one() {
        // Without the bump, xorshift64 would stay 0 forever and
        // every draw would be 0.0. Verify the first call already
        // recovers.
        let (u, next) = xorshift64(0);
        assert!(u > 0.0, "zero seed should not produce a 0 unit");
        assert!(next != 0, "zero seed should not stay at 0");
    }

    #[test]
    fn xorshift64_state_does_not_collapse_over_long_runs() {
        // Rough quality check: 10k draws on a single seed shouldn't
        // produce the same unit twice in adjacent positions or
        // collapse to a constant. Not crypto — but if the algorithm
        // were broken (e.g. all-zero state), this would catch it.
        let mut state = 0xDEAD_BEEFu64;
        let mut prev: Option<f64> = None;
        let mut all_same = true;
        for _ in 0..10_000 {
            let (u, next) = xorshift64(state);
            if let Some(p) = prev {
                if (u - p).abs() > 0.0 {
                    all_same = false;
                }
            }
            prev = Some(u);
            state = next;
        }
        assert!(!all_same, "xorshift64 collapsed to a constant");
    }

    /// After a suspend the bell rang once per tick until it caught
    /// up: a 5-minute bell woken at 25:00 rang five times in 5 s.
    #[test]
    fn an_interval_bell_rings_once_after_a_time_jump() {
        let mut bell = interval_bell(5, 0, 300);
        let mut rng = || 0.5;
        assert!(bell.tick(1500, &mut rng), "rings once on waking");
        assert!(!bell.tick(1501, &mut rng), "and not again a second later");
        assert!(matches!(bell.schedule, BellSchedule::Interval { next_ring_secs: 1800, .. }));
    }
}
