//! Preset config schema — the self-contained snapshot of a Setup-view
//! state that a preset captures.
//!
//! `PresetConfig` is what gets serialised into the `config_json`
//! column of the `presets` table. Core treats that column as opaque;
//! this module owns the schema. Round-trips via serde_json.
//!
//! Schema evolution: every field uses `#[serde(default)]` so a config
//! serialised by an older binary still deserialises after a new field
//! is added. Removed fields are tolerated by serde's default behaviour
//! of ignoring unknown keys.

use serde::{Deserialize, Serialize};
use crate::bells::{legacy_jitter_pct, legacy_minutes, resolve_bell_times, BellTime, TimeUnit};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PresetConfig {
    #[serde(default)]
    pub label: PresetLabel,
    #[serde(default)]
    pub starting_bell: PresetStartingBell,
    #[serde(default)]
    pub interval_bells: PresetIntervalBells,
    #[serde(default)]
    pub end_bell: PresetEndBell,
    pub timing: PresetTiming,
    /// Per-mode "Cues" override.
    pub cues_signal_mode: crate::bells::SignalMode,
    /// Per-mode "Keep screen awake" toggle.
    pub keep_screen_awake: bool,
    /// Box-Breath phase cues snapshot. Captured for every preset
    /// (Timer presets just hold their default-empty form); only
    /// the Box-Breath apply path actually writes them back.
    pub box_breath_cues: PresetBoxBreathCues,
    /// Per-mode Auto-Finish. Missing in presets saved before it
    /// existed: those apply it as off.
    #[serde(default)]
    pub auto_finish: bool,
    /// Per-mode Do Not Disturb (the phone's own rule; Linux carries it).
    /// Missing in presets saved before it existed: those apply it as off.
    /// Written only when on, so other presets keep their stored words.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub do_not_disturb: bool,
}

/// Mode-specific timing. Variant must match the column-level `mode`
/// on the same `presets` row.
///
/// Both variants store the session duration in seconds (`duration_secs`)
/// even though the UIs currently only set minute-aligned values —
/// keeps the schema future-proof for sub-minute granularity later
/// without another migration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PresetTiming {
    Timer { stopwatch: bool, duration_secs: u32 },
    BoxBreath {
        stopwatch: bool,
        inhale_secs: u32,
        hold_full_secs: u32,
        exhale_secs: u32,
        hold_empty_secs: u32,
        duration_secs: u32,
    },
}

impl PresetTiming {
    pub fn stopwatch(&self) -> bool {
        match *self {
            Self::Timer { stopwatch, .. } | Self::BoxBreath { stopwatch, .. } => stopwatch,
        }
    }

    /// Box Breath's timing as stored, for a preset; a failed read is
    /// passed on, never the 4-4-4-4 default.
    pub fn box_breath_from_db(db: &Database, stopwatch: bool) -> crate::db::Result<Self> {
        let (p, duration_secs) = crate::settings_keys::breathing_from_db(db)?;
        Ok(Self::BoxBreath {
            stopwatch,
            inhale_secs: p.in_secs,
            hold_full_secs: p.hold_in,
            exhale_secs: p.out_secs,
            hold_empty_secs: p.hold_out,
            duration_secs,
        })
    }
}

impl Default for PresetTiming {
    /// Timer + countdown, 10 minutes. Mirrors the bundled "Sitting"
    /// preset's default mode/duration.
    fn default() -> Self {
        Self::Timer { stopwatch: false, duration_secs: 600 }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PresetLabel {
    pub enabled: bool,
    /// The label; `None` only in presets of older versions, read
    /// through `PresetConfig::label_uuid` (switched on: the mode's
    /// default; off: the label behind the switch stays).
    pub uuid: Option<crate::db::LabelUuid>,
}

/// The label a stored preset of `mode` means (see `label_meant`), from
/// its raw JSON so a newer version's preset counts too; `None` when it
/// has none or a label part of an unknown shape.
pub(crate) fn stored_label(config: &serde_json::Value, mode: SessionMode) -> Option<&str> {
    let label = &config["label"];
    let stored = match &label["uuid"] {
        serde_json::Value::String(uuid) => Some(uuid.as_str()),
        serde_json::Value::Null => None,
        _ => return None,
    };
    label_meant(label["enabled"] == true, stored, mode)
}

/// The label a stored preset shows: `stored_label` while its switch
/// is on (#211: the one behind a switched-off switch shows nowhere).
pub(crate) fn shown_label(config: &serde_json::Value, mode: SessionMode) -> Option<&str> {
    stored_label(config, mode).filter(|_| config["label"]["enabled"] == true)
}

/// `config_json` pinned to label `from` instead pinned to `into`,
/// every other field kept as stored (a newer version's too); `None`
/// when it isn't on `from` or doesn't parse.
pub fn retarget_label(config_json: &str, mode: SessionMode, from: &str, into: &str) -> Option<String> {
    let mut config: serde_json::Value = serde_json::from_str(config_json).ok()?;
    if stored_label(&config, mode) != Some(from) {
        return None;
    }
    config["label"]["uuid"] = into.into();
    Some(config.to_string())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PresetStartingBell {
    pub enabled: bool,
    pub sound_uuid: crate::db::BellSoundUuid,
    pub prep_time_enabled: bool,
    pub prep_time_secs: u32,
    /// Per-bell sound/vibration/both mode.
    pub signal_mode: crate::bells::SignalMode,
    /// Per-bell vibration pattern uuid.
    pub vibration_pattern_uuid: crate::db::VibrationPatternUuid,
    /// Bell volume (`crate::bell_volume`). Presets saved before
    /// per-bell volumes carry none and load at the middle.
    #[serde(default)]
    pub volume: crate::bell_volume::BellVolume,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PresetIntervalBells {
    pub enabled: bool,
    pub bells: Vec<PresetIntervalBell>,
}

/// Snapshot of one row from the `interval_bells` library.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(from = "PresetIntervalBellJson", into = "PresetIntervalBellJson")]
pub struct PresetIntervalBell {
    pub kind: IntervalBellKind,
    pub time: BellTime,
    pub jitter: BellTime,
    pub step: BellTime,
    pub sound_uuid: crate::db::BellSoundUuid,
    pub enabled: bool,
    /// Per-bell sound/vibration/both mode.
    pub signal_mode: crate::bells::SignalMode,
    /// Per-bell vibration pattern uuid.
    pub vibration_pattern_uuid: crate::db::VibrationPatternUuid,
    /// Bell volume (`crate::bell_volume`). Presets saved before
    /// per-bell volumes carry none and load at the middle.
    pub volume: crate::bell_volume::BellVolume,
    /// The library row this is. Presets saved before it carry none;
    /// `apply` then finds the row by its settings.
    pub uuid: crate::db::IntervalBellUuid,
}

/// `PresetIntervalBell` as stored: the seconds fields next to the
/// `minutes` and `jitter_pct` that versions before seconds read.
#[derive(Serialize, Deserialize)]
struct PresetIntervalBellJson {
    kind: IntervalBellKind,
    minutes: u32,
    jitter_pct: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    secs_unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    jitter_secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    jitter_unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    step_secs: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    step_unit: Option<String>,
    sound_uuid: crate::db::BellSoundUuid,
    enabled: bool,
    signal_mode: crate::bells::SignalMode,
    vibration_pattern_uuid: crate::db::VibrationPatternUuid,
    #[serde(default)]
    volume: crate::bell_volume::BellVolume,
    #[serde(default)]
    uuid: crate::db::IntervalBellUuid,
}

impl From<PresetIntervalBellJson> for PresetIntervalBell {
    fn from(j: PresetIntervalBellJson) -> Self {
        let time = |secs: Option<u32>, unit: Option<String>| {
            Some(BellTime { secs: secs?, unit: TimeUnit::from_db_str(&unit?)? })
        };
        let stored = match (
            time(j.secs, j.secs_unit),
            time(j.jitter_secs, j.jitter_unit),
            time(j.step_secs, j.step_unit),
        ) {
            (Some(t), Some(ji), Some(st)) => Some((t, ji, st)),
            _ => None,
        };
        let (time, jitter, step) = resolve_bell_times(j.minutes, j.jitter_pct, stored);
        Self {
            kind: j.kind,
            time,
            jitter,
            step,
            sound_uuid: j.sound_uuid,
            enabled: j.enabled,
            signal_mode: j.signal_mode,
            vibration_pattern_uuid: j.vibration_pattern_uuid,
            volume: j.volume,
            uuid: j.uuid,
        }
    }
}

impl From<PresetIntervalBell> for PresetIntervalBellJson {
    fn from(b: PresetIntervalBell) -> Self {
        Self {
            kind: b.kind,
            minutes: legacy_minutes(b.time),
            jitter_pct: legacy_jitter_pct(b.time, b.jitter),
            secs: Some(b.time.secs),
            secs_unit: Some(b.time.unit.as_db_str().to_string()),
            jitter_secs: Some(b.jitter.secs),
            jitter_unit: Some(b.jitter.unit.as_db_str().to_string()),
            step_secs: Some(b.step.secs),
            step_unit: Some(b.step.unit.as_db_str().to_string()),
            sound_uuid: b.sound_uuid,
            enabled: b.enabled,
            signal_mode: b.signal_mode,
            vibration_pattern_uuid: b.vibration_pattern_uuid,
            volume: b.volume,
            uuid: b.uuid,
        }
    }
}

impl From<IntervalBell> for PresetIntervalBell {
    fn from(b: IntervalBell) -> Self {
        Self {
            kind: b.kind,
            time: b.time,
            jitter: b.jitter,
            step: b.step,
            sound_uuid: b.sound_uuid,
            enabled: b.enabled,
            signal_mode: b.signal_mode,
            vibration_pattern_uuid: b.vibration_pattern_uuid,
            volume: b.volume,
            uuid: b.uuid,
        }
    }
}

impl PresetIntervalBell {
    /// Same kind, timing, sound, pattern and volume as library bell
    /// `o`, on or off.
    fn same_settings(&self, o: &IntervalBell) -> bool {
        // Destructured, so a new field can't be left out of the check.
        let Self { kind, time, jitter, step, sound_uuid, enabled: _, signal_mode, vibration_pattern_uuid, volume, uuid: _ } = self;
        (*kind, *time, *jitter, *step, *signal_mode, *volume) == (o.kind, o.time, o.jitter, o.step, o.signal_mode, o.volume)
            && *sound_uuid == o.sound_uuid
            && *vibration_pattern_uuid == o.vibration_pattern_uuid
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PresetEndBell {
    pub enabled: bool,
    pub sound_uuid: crate::db::BellSoundUuid,
    /// Per-bell sound/vibration/both mode.
    pub signal_mode: crate::bells::SignalMode,
    /// Per-bell vibration pattern uuid.
    pub vibration_pattern_uuid: crate::db::VibrationPatternUuid,
    /// Bell volume (`crate::bell_volume`). Presets saved before
    /// per-bell volumes carry none and load at the middle.
    #[serde(default)]
    pub volume: crate::bell_volume::BellVolume,
}

/// Box-Breath per-phase cue config — master enable + four phase
/// snapshots, stored as "in", "holdin", "out", "holdout". Empty
/// `phases` is the natural default for Timer presets that don't carry
/// phase state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct PresetBoxBreathCues {
    pub master_enabled: bool,
    pub phases: Vec<PresetBoxBreathPhase>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresetBoxBreathPhase {
    pub phase: Phase,
    pub enabled: bool,
    pub signal_mode: crate::bells::SignalMode,
    pub sound_uuid: crate::db::BellSoundUuid,
    pub pattern_uuid: crate::db::VibrationPatternUuid,
    /// Bell volume (`crate::bell_volume`). Presets saved before
    /// per-bell volumes carry none and load at the middle.
    #[serde(default)]
    pub volume: crate::bell_volume::BellVolume,
}

/// The label a preset's label part means: the one stored or, with the
/// switch on and none stored (saved by an older version), `mode`'s
/// default.
fn label_meant(enabled: bool, stored: Option<&str>, mode: SessionMode) -> Option<&str> {
    stored.or_else(|| enabled.then(|| crate::settings_keys::default_label_uuid_for_mode(mode)))
}

impl PresetConfig {
    /// The label this preset shows: `label_uuid` while its switch is
    /// on (#211).
    pub fn label_shown(&self) -> Option<&str> {
        self.label_uuid().filter(|_| self.label.enabled)
    }

    /// The label this preset is on, `None` when it has none.
    pub fn label_uuid(&self) -> Option<&str> {
        let mode = match self.timing {
            PresetTiming::Timer { .. } => SessionMode::Timer,
            PresetTiming::BoxBreath { .. } => SessionMode::BoxBreath,
        };
        label_meant(self.label.enabled, self.label.uuid.as_ref().map(|u| u.as_str()), mode)
    }

    /// Serialize the preset payload to the JSON blob stored verbatim
    /// in `presets.config_json`. The infallible `expect` is honest:
    /// every field shape is round-trippable, so a failure here would
    /// indicate a serde derive bug, not a runtime condition.
    ///
    /// # Example
    ///
    /// ```
    /// use meditate_core::preset_config::{PresetConfig, PresetTiming};
    /// let cfg = PresetConfig {
    ///     timing: PresetTiming::Timer { stopwatch: false, duration_secs: 600 },
    ///     ..Default::default()
    /// };
    /// let blob = cfg.to_json();
    /// let round_tripped = PresetConfig::from_json(&blob).unwrap();
    /// assert_eq!(cfg, round_tripped);
    /// ```
    pub fn to_json(&self) -> String {
        serde_json::to_string(self)
            .expect("PresetConfig serializes to JSON")
    }

    /// Parse a preset payload from its stored JSON blob. Returns the
    /// underlying serde error verbatim so the caller can distinguish
    /// "this row is corrupt" from "this column was empty".
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }
}

// ── snapshot / apply walkers ────────────────────────────────────────
//
// `snapshot` reads the current setup state out of `Database` (settings
// rows, interval-bell library, box-breath phase rows) and combines it
// with the live UI state (`mode`, `timing`) the shell already knows to
// produce a `PresetConfig`. `apply` is the inverse: writes settings,
// the length, library bells and phase rows as one write, all of it or
// none; the shell then reloads its Setup from the DB.

use crate::db::{
    Phase, Database, IntervalBell, IntervalBellKind, SessionMode,
};
use crate::bell_volume::BellSlot;
use crate::settings_keys::{
    keep_screen_awake_key_for_mode, label_active_key_for_mode, label_uuid_key_for_mode,
    signal_mode_key_for_mode, stopwatch_key_for_mode,
};

/// Whether `mode` exposes the Setup-view presets affordance. Guided
/// drives off the picked-file metadata directly, so a preset (which
/// stores duration / labels / bells, not a file uuid) doesn't apply
/// — the gtk shell early-returns from every preset-related code
/// path in Guided. Pinned here so the Android shell takes the same
/// branch.
pub fn mode_supports_presets(mode: SessionMode) -> bool {
    !matches!(mode, SessionMode::Guided)
}

/// Per-mode visibility table for the Setup view's content rows,
/// which both apps follow.
///
/// `true` means "show the row in this mode"; `false` means "hide".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeSetupVisibility {
    pub boxbreath: bool,
    pub guided: bool,
    pub boxbreath_phase: bool,
    pub starting_bell: bool,
    pub interval_bells: bool,
    pub presets: bool,
}

pub fn setup_visibility(mode: SessionMode) -> ModeSetupVisibility {
    // Starting Bell + Interval Bells apply to Timer mode only —
    // Box Breath has its own start-cue model, Guided uses the
    // audio file's natural opening. Presets hide in Guided, which
    // has its own starred-files library.
    let is_timer = matches!(mode, SessionMode::Timer);
    let is_breath = matches!(mode, SessionMode::BoxBreath);
    let is_guided = matches!(mode, SessionMode::Guided);
    ModeSetupVisibility {
        boxbreath: is_breath,
        guided: is_guided,
        boxbreath_phase: is_breath,
        starting_bell: is_timer,
        interval_bells: is_timer,
        presets: mode_supports_presets(mode),
    }
}

/// What the Setup page shows for a mode, from one read, so both apps
/// load the same values. Display only: every write reads the store.
#[derive(Debug, Clone)]
pub struct SetupValues {
    pub timer_secs: u32,
    pub breath_pattern: crate::breath::BreathPattern,
    pub breath_secs: u32,
    pub stopwatch: bool,
    pub keep_awake: bool,
    pub do_not_disturb: bool,
    pub auto_finish: bool,
    pub signal_override: crate::db::SignalMode,
    pub label_active: bool,
    pub label: Option<crate::db::Label>,
    pub starting_bell_on: bool,
    pub prep_on: bool,
    pub prep_secs: u32,
    pub interval_bells_on: bool,
    pub cues_on: bool,
    pub phases: Vec<crate::db::BoxBreathPhase>,
}

impl SetupValues {
    pub fn from_db(db: &Database, mode: SessionMode) -> crate::db::Result<Self> {
        use crate::settings_keys::{self as keys, read_bool};
        let (breath_pattern, breath_secs) = keys::breathing_from_db(db)?;
        Ok(Self {
            timer_secs: keys::timer_session_secs_from_db(db)?,
            breath_pattern,
            breath_secs,
            stopwatch: keys::stopwatch_from_db(db, mode)?,
            keep_awake: keys::keep_screen_awake_from_db(db, mode)?,
            do_not_disturb: keys::do_not_disturb_from_db(db, mode)?,
            auto_finish: keys::auto_finish_from_db(db, mode)?,
            signal_override: crate::bells::signal_mode_override_from_db(db, mode)?,
            label_active: crate::labels::label_active_from_db(db, mode)?,
            label: crate::labels::resolve_label_for_mode(db, mode)?,
            starting_bell_on: read_bool(db, keys::STARTING_BELL_ACTIVE_KEY, false)?,
            prep_on: read_bool(db, keys::PREPARATION_TIME_ACTIVE_KEY, false)?,
            prep_secs: crate::format::prep_secs_from_db(db)?,
            interval_bells_on: read_bool(db, keys::INTERVAL_BELLS_ACTIVE_KEY, false)?,
            cues_on: read_bool(db, keys::BOXBREATH_CUES_ACTIVE_KEY, false)?,
            phases: db.list_box_breath_phases()?,
        })
    }
}

/// One piece of the main screen's Session row subtitle (GitHub #20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionSummaryPart {
    Stopwatch,
    Label(String),
    AutoFinish,
}

/// The Session and Bells rows' subtitles on the main screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetupSummaries {
    pub session: Vec<SessionSummaryPart>,
    pub bells: Vec<BellsSummaryPart>,
    /// The interval bells that can ring, with their switch off too
    /// (the Interval Bells row names them).
    pub intervals: usize,
}

pub fn setup_summaries(db: &Database, mode: SessionMode) -> crate::db::Result<SetupSummaries> {
    let stopwatch = crate::settings_keys::stopwatch_from_db(db, mode)?;
    let intervals = crate::bells::interval_bells_count(db)?;
    Ok(SetupSummaries {
        session: session_summary(db, mode, stopwatch)?,
        bells: bells_summary(db, mode, stopwatch, intervals)?,
        intervals,
    })
}

fn session_summary(db: &Database, mode: SessionMode, stopwatch: bool) -> crate::db::Result<Vec<SessionSummaryPart>> {
    let mut parts = Vec::new();
    if stopwatch {
        parts.push(SessionSummaryPart::Stopwatch);
    }
    if let Some(label) = crate::labels::session_label(db, mode)? {
        parts.push(SessionSummaryPart::Label(label.name));
    }
    // A stopwatch has no end to finish at; both apps grey the switch then.
    if !stopwatch && crate::settings_keys::auto_finish_from_db(db, mode)? {
        parts.push(SessionSummaryPart::AutoFinish);
    }
    Ok(parts)
}

/// One piece of the main screen's Bells row subtitle; none at all
/// reads "No bells" (GitHub #20).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BellsSummaryPart {
    StartingBell,
    IntervalBells(usize),
    EndBell,
    PhaseCues,
}

/// What will ring, not what is switched on: Stopwatch drops the end
/// bell and bells timed from the end, the mode's signal setting drops
/// what it mutes, and the Timer's length drops bells past its end.
fn bells_summary(db: &Database, mode: SessionMode, stopwatch: bool, intervals: usize) -> crate::db::Result<Vec<BellsSummaryPart>> {
    use crate::bells::{box_breath_cues_from_db, effective_signal_mode, end_bell_cue_from_db, interval_bells_on, signal_mode_override_from_db, starting_bell_cue_from_db, BellCue};
    let display = crate::bells::DisplayMode::from_stopwatch_flag(stopwatch);
    // The mode's signal setting can mute a cue.
    let override_ = signal_mode_override_from_db(db, mode)?;
    let rings = |cue: Option<&BellCue>| cue.is_some_and(|c| effective_signal_mode(c.signal_mode, override_).is_some());
    let mut parts = Vec::new();
    if rings(starting_bell_cue_from_db(db, mode)?.as_ref()) {
        parts.push(BellsSummaryPart::StartingBell);
    }
    if intervals > 0 && interval_bells_on(db, mode)? {
        parts.push(BellsSummaryPart::IntervalBells(intervals));
    }
    if rings(end_bell_cue_from_db(db, display, mode)?.as_ref()) {
        parts.push(BellsSummaryPart::EndBell);
    }
    if setup_visibility(mode).boxbreath_phase {
        let cues = box_breath_cues_from_db(db)?;
        if Phase::all().iter().any(|&p| rings(cues.cue_for(p))) {
            parts.push(BellsSummaryPart::PhaseCues);
        }
    }
    Ok(parts)
}

/// The starred presets of `mode` whose settings are exactly Setup's
/// as stored: the ones Setup shows as active. Only what Setup shows
/// for the mode counts (a Timer preset's saved Box Breath cues don't).
/// Derived, never stored, so it follows every change, local or synced.
/// `starred` is the caller's list of the mode's starred presets;
/// `dnd_shown` whether this device shows the Do Not Disturb switch.
pub fn active_presets(db: &Database, mode: SessionMode, starred: &[crate::db::Preset], dnd_shown: bool) -> crate::db::Result<std::collections::HashSet<String>> {
    let current = current_setup(db, mode)?;
    let stopwatch = current.timing.stopwatch();
    let shown = |mut c: PresetConfig| {
        let vis = setup_visibility(mode);
        if stopwatch {
            // Setup hides Auto-Finish while counting up.
            c.auto_finish = false;
        }
        c.do_not_disturb &= dnd_shown;
        c.label.uuid = c.label_shown().map(crate::db::LabelUuid::new);
        if !vis.starting_bell {
            c.starting_bell = PresetStartingBell::default();
        }
        if !vis.interval_bells {
            c.interval_bells = PresetIntervalBells::default();
        } else {
            // What rings decides, not the switched-off bells the
            // library keeps, their order or their rows.
            let ib = &mut c.interval_bells;
            let master = ib.enabled;
            ib.bells.retain(|b| master && b.enabled);
            ib.bells.iter_mut().for_each(|b| b.uuid = Default::default());
            ib.bells.sort();
        }
        if !vis.boxbreath_phase {
            c.box_breath_cues = PresetBoxBreathCues::default();
        } else if c.box_breath_cues.phases.is_empty() {
            // A preset without phase cues leaves them as they are.
            c.box_breath_cues.phases.clone_from(&current.box_breath_cues.phases);
        }
        c
    };
    let current_shown = shown(current.clone());
    Ok(starred
        .iter()
        .filter(|p| PresetConfig::from_json(&p.config_json).is_ok_and(|c| shown(c) == current_shown))
        .map(|p| p.uuid.to_string())
        .collect())
}

/// Setup as stored for `mode`, timing included: what "Save current
/// setup", a preset tap's Undo and the active check compare.
pub fn current_setup(db: &Database, mode: SessionMode) -> crate::db::Result<PresetConfig> {
    let stopwatch = crate::settings_keys::stopwatch_from_db(db, mode)?;
    let timing = if mode == SessionMode::BoxBreath {
        PresetTiming::box_breath_from_db(db, stopwatch)?
    } else {
        PresetTiming::Timer { stopwatch, duration_secs: crate::settings_keys::timer_session_secs_from_db(db)? }
    };
    snapshot(db, mode, timing)
}

/// Snapshot the current setup state into a `PresetConfig`. The shell
/// supplies `timing` (the length shown) and `mode` from its current
/// view. A read that fails is an error, never a default.
pub fn snapshot(db: &Database, mode: SessionMode, timing: PresetTiming) -> crate::db::Result<PresetConfig> {
    // Every read passes its error on: a preset saved from a setup
    // that couldn't be read would carry defaults in its place. A value
    // that reads but doesn't parse keeps the default, as everywhere.
    use crate::settings_keys::read_bool;

    let label = PresetLabel {
        enabled: read_bool(db, label_active_key_for_mode(mode), false)?,
        uuid: Some(crate::db::LabelUuid::new(crate::labels::label_uuid_from_db(db, mode)?)),
    };

    let starting = crate::bells::slot_bell(db, BellSlot::Starting)?;
    let starting_bell = PresetStartingBell {
        enabled: starting.on,
        sound_uuid: starting.cue.sound_uuid,
        prep_time_enabled: read_bool(db, crate::settings_keys::PREPARATION_TIME_ACTIVE_KEY, false)?,
        prep_time_secs: crate::format::prep_secs_from_db(db)?,
        signal_mode: starting.cue.signal_mode,
        vibration_pattern_uuid: starting.cue.vibration_pattern_uuid,
        volume: starting.cue.volume,
    };

    let end = crate::bells::slot_bell(db, BellSlot::End(mode))?;
    let end_bell = PresetEndBell {
        enabled: end.on,
        sound_uuid: end.cue.sound_uuid,
        signal_mode: end.cue.signal_mode,
        vibration_pattern_uuid: end.cue.vibration_pattern_uuid,
        volume: end.cue.volume,
    };

    let intervals_enabled = read_bool(db, crate::settings_keys::INTERVAL_BELLS_ACTIVE_KEY, false)?;
    let bells: Vec<PresetIntervalBell> = db
        .list_interval_bells()?
        .into_iter()
        .map(PresetIntervalBell::from)
        .collect();
    let interval_bells = PresetIntervalBells {
        enabled: intervals_enabled,
        bells,
    };

    let phases: Vec<PresetBoxBreathPhase> = db
    .list_box_breath_phases()?
    .into_iter()
    .map(|p| PresetBoxBreathPhase {
        phase: p.phase,
        enabled: p.enabled,
        signal_mode: p.signal_mode,
        sound_uuid: p.sound_uuid,
        pattern_uuid: p.pattern_uuid,
        volume: p.volume,
    })
    .collect();
    let box_breath_cues = PresetBoxBreathCues {
        master_enabled: read_bool(db, crate::settings_keys::BOXBREATH_CUES_ACTIVE_KEY, false)?,
        phases,
    };

    let cues_signal_mode = crate::settings_keys::read_signal_mode(db, signal_mode_key_for_mode(mode), crate::bells::SignalMode::Both)?;
    let keep_screen_awake = read_bool(db, keep_screen_awake_key_for_mode(mode), false)?;
    let auto_finish = read_bool(db, crate::settings_keys::auto_finish_key_for_mode(mode), false)?;

    Ok(PresetConfig {
        label,
        starting_bell,
        interval_bells,
        end_bell,
        timing,
        cues_signal_mode,
        keep_screen_awake,
        auto_finish,
        do_not_disturb: crate::settings_keys::do_not_disturb_from_db(db, mode)?,
        box_breath_cues,
    })
}

/// Apply a `PresetConfig` to the DB: writes the per-mode and bell
/// settings, switches the interval-bell library to the preset's bells,
/// and writes box-breath phase rows. The Timer-only parts (starting
/// bell, preparation, interval bells) are written for a Timer preset
/// only, the phase rows for a Box Breath preset only.
///
/// Sound and pattern references are written as they are. Sync brings
/// rows in order, so one that is missing was deleted, and waiting for
/// it would never end; Setup shows that bell as Missing.
///
/// `mode` is the preset's mode, which picks the per-mode setting keys:
/// the mode shown for a row tap or an Undo, the row's mode for a
/// widget tap. `cfg.timing` is of that mode.
///
/// All of it is stored, the length included, or nothing; the shell
/// then reloads its Setup from the DB. `dnd_shown` as for
/// [`active_presets`].
pub fn apply(db: &Database, cfg: &PresetConfig, mode: SessionMode, dnd_shown: bool) -> crate::db::Result<()> {
    // Already stored (a tap on the applied preset): no write, so no
    // wait for a sync's lock.
    db.write_if(|| ApplyPlan::read(db, cfg, mode, dnd_shown).map(|plan| (!plan.is_empty()).then_some(plan)), |_, plan| plan.write(db))
        .map(drop)
}

/// What applying a preset changes, as stored now: one set of rules
/// for the look without the lock and the write.
struct ApplyPlan<'a> {
    settings: Vec<(&'static str, String)>,
    phases: Vec<(Phase, crate::bells::SlotEdit)>,
    library: Vec<IntervalBell>,
    switch: Vec<usize>,
    add: Vec<&'a PresetIntervalBell>,
}

impl<'a> ApplyPlan<'a> {
    /// The per-mode and bell settings; for a Timer preset the starting
    /// bell, preparation and interval bells; for a Box Breath preset
    /// its phase rows. Timer presets carry the seed phases: stamping
    /// them would wipe the user's Box Breath authoring. Do Not Disturb
    /// only where the switch is shown: elsewhere it stays the phone's.
    fn read(db: &Database, cfg: &'a PresetConfig, mode: SessionMode, dnd_shown: bool) -> crate::db::Result<Self> {
        use crate::settings_keys as keys;
        let on = |b: bool| keys::format_bool(b).to_owned();
        let mut settings = vec![(label_active_key_for_mode(mode), on(cfg.label.enabled))];
        // None (switched off, from an older version): the label picked
        // behind the switch stays.
        settings.extend(cfg.label_uuid().map(|uuid| (label_uuid_key_for_mode(mode), uuid.to_owned())));
        let stopwatch = cfg.timing.stopwatch();
        let is_timer = matches!(cfg.timing, PresetTiming::Timer { .. });
        match cfg.timing {
            PresetTiming::Timer { duration_secs, .. } => settings.push((keys::TIMER_SESSION_SECS_KEY, duration_secs.to_string())),
            PresetTiming::BoxBreath { inhale_secs, hold_full_secs, exhale_secs, hold_empty_secs, duration_secs, .. } => settings.extend(keys::breathing_settings(
                crate::breath::BreathPattern::clamp_from_raw(inhale_secs, hold_full_secs, exhale_secs, hold_empty_secs),
                crate::breath::clamp_session_secs(duration_secs),
            )),
        }
        if is_timer {
            let b = &cfg.starting_bell;
            settings.extend(crate::bells::slot_settings(BellSlot::Starting, &slot_edit(b.enabled, &b.sound_uuid, &b.vibration_pattern_uuid, b.signal_mode, b.volume)));
            settings.push((keys::PREPARATION_TIME_ACTIVE_KEY, on(b.prep_time_enabled)));
            settings.push((keys::PREPARATION_TIME_SECS_KEY, b.prep_time_secs.to_string()));
            settings.push((keys::INTERVAL_BELLS_ACTIVE_KEY, on(cfg.interval_bells.enabled)));
        } else {
            settings.push((keys::BOXBREATH_CUES_ACTIVE_KEY, on(cfg.box_breath_cues.master_enabled)));
        }
        let e = &cfg.end_bell;
        settings.extend(crate::bells::slot_settings(BellSlot::End(mode), &slot_edit(e.enabled, &e.sound_uuid, &e.vibration_pattern_uuid, e.signal_mode, e.volume)));
        settings.push((stopwatch_key_for_mode(mode), on(stopwatch)));
        settings.push((signal_mode_key_for_mode(mode), cfg.cues_signal_mode.as_db_str().to_owned()));
        settings.push((keep_screen_awake_key_for_mode(mode), on(cfg.keep_screen_awake)));
        settings.push((keys::auto_finish_key_for_mode(mode), on(cfg.auto_finish)));
        if dnd_shown {
            settings.push((keys::do_not_disturb_key_for_mode(mode), on(cfg.do_not_disturb)));
        }
        let changed: Vec<String> = db.changed_settings(&settings)?.into_iter().map(|(key, _)| key.to_owned()).collect();
        settings.retain(|(key, _)| changed.iter().any(|c| c == key));

        let mut phases = Vec::new();
        if !is_timer {
            // Written in order, the last entry of a phase is what stays.
            let rows = db.list_box_breath_phases()?;
            for &phase in Phase::all() {
                let Some(p) = cfg.box_breath_cues.phases.iter().rev().find(|p| p.phase == phase) else { continue };
                // A phase's empty sound is written as it is, as before slots.
                let edit = crate::bells::SlotEdit { sound_uuid: Some(p.sound_uuid.clone()), ..slot_edit(p.enabled, &p.sound_uuid, &p.pattern_uuid, p.signal_mode, p.volume) };
                let unchanged = rows.iter().find(|row| row.phase == phase).is_some_and(|row| {
                    let mut edited = row.clone();
                    crate::bells::edit_phase(&mut edited, &edit);
                    &edited == row
                });
                if !unchanged {
                    phases.push((phase, edit));
                }
            }
        }

        let library = if is_timer { db.list_interval_bells()? } else { Vec::new() };
        let (switch, add) = interval_plan(&library, if is_timer { &cfg.interval_bells.bells } else { &[] });
        Ok(Self { settings, phases, library, switch, add })
    }

    fn is_empty(&self) -> bool {
        self.settings.is_empty() && self.phases.is_empty() && self.switch.is_empty() && self.add.is_empty()
    }

    fn write(self, db: &Database) -> crate::db::Result<()> {
        db.set_settings(&self.settings)?;
        for (phase, edit) in &self.phases {
            crate::bells::edit_slot_bell(db, BellSlot::BoxBreathCue(*phase), edit)?;
        }
        for s in self.add {
            db.insert_interval_bell(&IntervalBell {
                kind: s.kind,
                time: s.time,
                jitter: s.jitter,
                step: s.step,
                sound_uuid: s.sound_uuid.clone(),
                vibration_pattern_uuid: s.vibration_pattern_uuid.clone(),
                signal_mode: s.signal_mode,
                volume: s.volume,
                ..IntervalBell::new_default()
            })?;
        }
        for i in self.switch {
            db.set_interval_bell_enabled(self.library[i].uuid.as_str(), !self.library[i].enabled)?;
        }
        Ok(())
    }
}

/// What `apply` does to the interval-bell library for a preset's
/// `bells`: the library rows to switch, the bells to add. A preset
/// bell is its library row, or else (presets saved before bells
/// carried their row, or rows another app version re-made) a row with
/// the same settings. A bell the preset rings that the library lacks
/// is added back; bells set up for other presets are switched off,
/// never deleted.
fn interval_plan<'a>(library: &[IntervalBell], bells: &'a [PresetIntervalBell]) -> (Vec<usize>, Vec<&'a PresetIntervalBell>) {
    let mut on: Vec<Option<bool>> = vec![None; library.len()];
    let mut add = Vec::new();
    for s in bells {
        let row = library
            .iter()
            .position(|b| !s.uuid.is_empty() && b.uuid == s.uuid)
            .or_else(|| (0..library.len()).find(|&i| on[i].is_none() && s.same_settings(&library[i])));
        match row {
            Some(i) => on[i] = Some(s.enabled),
            None if s.enabled => add.push(s),
            None => {}
        }
    }
    let switch = (0..library.len()).filter(|&i| library[i].enabled != on[i].unwrap_or(false)).collect();
    (switch, add)
}

/// A preset's Starting or End bell as a slot edit. An empty sound is
/// not written: the slot keeps its own.
fn slot_edit(
    on: bool,
    sound: &crate::db::BellSoundUuid,
    pattern: &crate::db::VibrationPatternUuid,
    signal_mode: crate::bells::SignalMode,
    volume: crate::bell_volume::BellVolume,
) -> crate::bells::SlotEdit {
    crate::bells::SlotEdit {
        on: Some(on),
        sound_uuid: (!sound.is_empty()).then(|| sound.clone()),
        pattern_uuid: Some(pattern.clone()),
        signal_mode: Some(signal_mode),
        volume: Some(volume),
    }
}

/// What `edit_interval_bell` did with an edit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BellEdit {
    InPlace,
    /// A saved preset rings the bell, so the edit went into this new
    /// bell next to it and the old one was switched off.
    Copied(crate::db::IntervalBellUuid),
}

/// Save an edit of an interval bell from Setup. A bell a saved preset
/// rings is never changed: the edit becomes a new bell, so the preset
/// keeps ringing the bell it was saved with.
pub fn edit_interval_bell(db: &Database, bell: &IntervalBell) -> crate::db::Result<BellEdit> {
    let library = db.list_interval_bells()?;
    if let Some(old) = library.iter().find(|b| b.uuid == bell.uuid) {
        if !PresetIntervalBell::from(bell.clone()).same_settings(old) && rung_by_a_preset(db, old, &library)? {
            // Two devices copying the same bell offline make the same
            // copy, so the later edit wins, as for any edit. Never the
            // uuid of a deleted copy, which a preset may still ring.
            let mut n = 0;
            let uuid = loop {
                let uuid = copy_uuid(old.uuid.as_str(), n);
                if library.iter().all(|b| b.uuid.as_str() != uuid) && !db.has_events_for(&uuid)? {
                    break uuid;
                }
                n += 1;
            };
            return Ok(BellEdit::Copied(db.copy_interval_bell(old, bell, &uuid)?));
        }
    }
    db.update_interval_bell(bell)?;
    Ok(BellEdit::InPlace)
}

/// The `n`th copy's uuid of bell `old`: the same on every device.
fn copy_uuid(old: &str, n: u32) -> String {
    // FNV-1a 128: the same on every build, unlike std's hasher.
    let hash = format!("{old}/{n}").bytes().fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128, |h, b| {
        (h ^ u128::from(b)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
    });
    uuid::Builder::from_custom_bytes(hash.to_be_bytes()).into_uuid().to_string()
}

/// Whether a saved Timer preset rings `bell`: by its row, or, as `apply`
/// finds it when the preset's row is gone (or it was saved before bells
/// carried their row), by its settings. A Timer preset that can't be
/// read may ring any bell, so it counts as ringing this one.
fn rung_by_a_preset(db: &Database, bell: &IntervalBell, library: &[IntervalBell]) -> crate::db::Result<bool> {
    let rings = |c: PresetConfig| {
        c.interval_bells.enabled
            && c.interval_bells.bells.iter().any(|s| {
                s.enabled
                    && (s.uuid == bell.uuid
                        || (library.iter().all(|b| b.uuid != s.uuid) && s.same_settings(bell)))
            })
    };
    Ok(crate::db::list_presets_from_db(db)?
        .iter()
        .filter(|p| p.mode == SessionMode::Timer)
        .any(|p| PresetConfig::from_json(&p.config_json).map_or(true, rings)))
}

#[cfg(test)]
mod tests {
    use crate::db::test_helpers::events_of;
    use super::*;
    use crate::bells::SignalMode;
    use crate::seeds::{BUNDLED_BOWL_UUID, BUNDLED_PATTERN_PULSE_UUID};
    use crate::settings_keys::{end_bell_active_key_for_mode, end_bell_sound_key_for_mode};

    fn timer_config() -> PresetConfig {
        PresetConfig {
            label: PresetLabel {
                enabled: true,
                uuid: Some("label-uuid".into()),
            },
            starting_bell: PresetStartingBell {
                enabled: true,
                sound_uuid: "bell-uuid".into(),
                prep_time_enabled: false,
                prep_time_secs: 5,
                signal_mode: crate::bells::SignalMode::Both,
                vibration_pattern_uuid: "pulse-uuid".into(),
                volume: Default::default(),
            },
            interval_bells: PresetIntervalBells {
                enabled: false,
                bells: vec![],
            },
            end_bell: PresetEndBell {
                enabled: true,
                sound_uuid: "end-uuid".into(),
                signal_mode: crate::bells::SignalMode::Vibration,
                vibration_pattern_uuid: "heartbeat-uuid".into(),
                volume: Default::default(),
            },
            timing: PresetTiming::Timer {
                stopwatch: false,
                duration_secs: 900,
            },
            cues_signal_mode: crate::bells::SignalMode::Both,
            keep_screen_awake: true,
            auto_finish: false,
            do_not_disturb: false,
            box_breath_cues: PresetBoxBreathCues::default(),
        }
    }

    /// A preset as the last release stores it, every signal mode, bell
    /// kind and phase word in it.
    const LAST_RELEASE_PRESET: &str = r#"{
        "label": {"enabled": true, "uuid": null},
        "starting_bell": {"enabled": true, "sound_uuid": "s0", "prep_time_enabled": true, "prep_time_secs": 10,
            "signal_mode": "vibration", "vibration_pattern_uuid": "p0", "volume": 40},
        "interval_bells": {"enabled": true, "bells": [
            {"kind": "interval", "minutes": 5, "jitter_pct": 0, "secs": 300, "secs_unit": "min",
             "jitter_secs": 0, "jitter_unit": "s", "step_secs": 0, "step_unit": "min",
             "sound_uuid": "s1", "enabled": true, "signal_mode": "sound", "vibration_pattern_uuid": "p1",
             "volume": 50, "uuid": "b1"},
            {"kind": "fixed_from_start", "minutes": 2, "jitter_pct": 0, "secs": 120, "secs_unit": "min",
             "jitter_secs": 0, "jitter_unit": "s", "step_secs": 0, "step_unit": "min",
             "sound_uuid": "s2", "enabled": false, "signal_mode": "vibration", "vibration_pattern_uuid": "p2",
             "volume": 60, "uuid": "b2"},
            {"kind": "fixed_from_end", "minutes": 1, "jitter_pct": 0, "secs": 60, "secs_unit": "min",
             "jitter_secs": 0, "jitter_unit": "s", "step_secs": 0, "step_unit": "min",
             "sound_uuid": "s3", "enabled": true, "signal_mode": "both", "vibration_pattern_uuid": "p3",
             "volume": 70, "uuid": "b3"}]},
        "end_bell": {"enabled": true, "sound_uuid": "s4", "signal_mode": "both", "vibration_pattern_uuid": "p4", "volume": 80},
        "timing": {"mode": "timer", "stopwatch": false, "duration_secs": 1200},
        "cues_signal_mode": "both",
        "keep_screen_awake": true,
        "box_breath_cues": {"master_enabled": true, "phases": [
            {"phase": "in", "enabled": true, "signal_mode": "sound", "sound_uuid": "s5", "pattern_uuid": "p5", "volume": 50},
            {"phase": "holdin", "enabled": false, "signal_mode": "vibration", "sound_uuid": "s6", "pattern_uuid": "p6", "volume": 50},
            {"phase": "out", "enabled": true, "signal_mode": "both", "sound_uuid": "s7", "pattern_uuid": "p7", "volume": 50},
            {"phase": "holdout", "enabled": true, "signal_mode": "sound", "sound_uuid": "s8", "pattern_uuid": "p8", "volume": 50}]},
        "auto_finish": true
    }"#;

    #[test]
    fn stored_presets_read_and_write_the_same_words() {
        let cfg = PresetConfig::from_json(LAST_RELEASE_PRESET).expect("the last release's preset reads");
        let written: serde_json::Value = serde_json::from_str(&cfg.to_json()).unwrap();
        let stored: serde_json::Value = serde_json::from_str(LAST_RELEASE_PRESET).unwrap();
        assert_eq!(written, stored);
    }

    #[test]
    fn a_preset_with_an_unknown_entry_is_not_applied() {
        for (word, unknown) in [
            ("\"kind\": \"fixed_from_end\"", "\"kind\": \"random_from_end\""),
            ("\"phase\": \"holdout\"", "\"phase\": \"hold_out\""),
            ("\"cues_signal_mode\": \"both\"", "\"cues_signal_mode\": \"light\""),
            ("\"signal_mode\": \"vibration\", \"vibration_pattern_uuid\": \"p0\"", "\"signal_mode\": \"light\", \"vibration_pattern_uuid\": \"p0\""),
        ] {
            assert!(LAST_RELEASE_PRESET.contains(word), "{word}");
            let json = LAST_RELEASE_PRESET.replace(word, unknown);
            assert!(
                PresetConfig::from_json(&json).is_err(),
                "{unknown} must not read"
            );
        }
        // A field this version doesn't know is still read past.
        let newer = LAST_RELEASE_PRESET.replacen('{', "{\"aura\": 3,", 1);
        assert!(PresetConfig::from_json(&newer).is_ok());
    }

    #[test]
    fn timer_config_round_trips_through_json() {
        let cfg = timer_config();
        let json = cfg.to_json();
        let back = PresetConfig::from_json(&json).unwrap();
        assert_eq!(cfg, back);
    }

    #[test]
    fn box_breath_config_round_trips_through_json() {
        let cfg = PresetConfig {
            label: PresetLabel { enabled: true, uuid: None },
            starting_bell: PresetStartingBell::default(),
            interval_bells: PresetIntervalBells::default(),
            end_bell: PresetEndBell {
                enabled: true,
                sound_uuid: "end-uuid".into(),
                signal_mode: crate::bells::SignalMode::Sound,
                vibration_pattern_uuid: crate::db::VibrationPatternUuid::default(),
                volume: Default::default(),
            },
            timing: PresetTiming::BoxBreath {
                stopwatch: false,
                inhale_secs: 4,
                hold_full_secs: 7,
                exhale_secs: 8,
                hold_empty_secs: 0,
                duration_secs: 600,
            },
            cues_signal_mode: crate::bells::SignalMode::Vibration,
            keep_screen_awake: false,
            auto_finish: false,
            do_not_disturb: false,
            box_breath_cues: PresetBoxBreathCues {
                master_enabled: true,
                phases: vec![
                    PresetBoxBreathPhase {
                        phase: Phase::In,
                        enabled: true,
                        signal_mode: crate::bells::SignalMode::Vibration,
                        sound_uuid: crate::db::BellSoundUuid::default(),
                        pattern_uuid: "pulse-uuid".into(),
                        volume: Default::default(),
                    },
                    PresetBoxBreathPhase {
                        phase: Phase::HoldIn,
                        enabled: false,
                        signal_mode: crate::bells::SignalMode::Sound,
                        sound_uuid: "voice-uuid".into(),
                        pattern_uuid: "pulse-uuid".into(),
                        volume: Default::default(),
                    },
                    PresetBoxBreathPhase {
                        phase: Phase::Out,
                        enabled: true,
                        signal_mode: crate::bells::SignalMode::Both,
                        sound_uuid: "voice-uuid".into(),
                        pattern_uuid: "wave-uuid".into(),
                        volume: Default::default(),
                    },
                    PresetBoxBreathPhase {
                        phase: Phase::HoldOut,
                        enabled: false,
                        signal_mode: crate::bells::SignalMode::Sound,
                        sound_uuid: crate::db::BellSoundUuid::default(),
                        pattern_uuid: crate::db::VibrationPatternUuid::default(),
                        volume: Default::default(),
                    },
                ],
            },
        };
        let json = cfg.to_json();
        let back = PresetConfig::from_json(&json).unwrap();
        assert_eq!(cfg, back);
    }


    #[test]
    fn interval_bell_snapshot_round_trips() {
        let cfg = PresetConfig {
            label: PresetLabel::default(),
            starting_bell: PresetStartingBell::default(),
            interval_bells: PresetIntervalBells {
                enabled: true,
                bells: vec![
                    PresetIntervalBell {
                        kind: crate::db::IntervalBellKind::Interval,
                        time: BellTime::new(5, TimeUnit::Min),
                        jitter: BellTime::new(30, TimeUnit::Sec),
                        step: BellTime::ZERO,
                        sound_uuid: "ping-uuid".into(),
                        enabled: true,
                        signal_mode: crate::bells::SignalMode::Vibration,
                        vibration_pattern_uuid: "wave-uuid".into(),
                        volume: Default::default(),
                        uuid: "row-1".into(),
                    },
                    PresetIntervalBell {
                        kind: crate::db::IntervalBellKind::FixedFromStart,
                        time: BellTime::new(1, TimeUnit::Min),
                        jitter: BellTime::ZERO,
                        step: BellTime::ZERO,
                        sound_uuid: "tick-uuid".into(),
                        enabled: false,
                        signal_mode: crate::bells::SignalMode::Sound,
                        vibration_pattern_uuid: crate::db::VibrationPatternUuid::default(),
                        volume: Default::default(),
                        uuid: Default::default(),
                    },
                ],
            },
            end_bell: PresetEndBell::default(),
            timing: PresetTiming::Timer { stopwatch: false, duration_secs: 600 },
            cues_signal_mode: SignalMode::default(),
            keep_screen_awake: false,
            auto_finish: false,
            do_not_disturb: false,
            box_breath_cues: PresetBoxBreathCues::default(),
        };
        let back = PresetConfig::from_json(&cfg.to_json()).unwrap();
        assert_eq!(cfg, back);
    }

    // ── snapshot / apply ─────────────────────────────────────────────

    use crate::db::{BellSoundCategory, ChartKind};

    /// Test fixture: an in-memory DB seeded with box-breath phase rows
    /// and one known sound + one known vibration pattern (so apply
    /// doesn't reject as sync-pending). Returns (db, sound_uuid,
    /// pattern_uuid) so tests can build configs that reference them.
    fn fresh_db() -> (Database, String, String) {
        let db = Database::open_in_memory().unwrap();
        db.seed_box_breath_phases().unwrap();
        let sound_uuid = "test-sound-uuid".to_string();
        db.insert_bell_sound_with_uuid(
            &sound_uuid,
            "Test Bell",
            "/test/bell.ogg",
            false,
            "audio/ogg",
            BellSoundCategory::General,
        )
        .unwrap();
        let pattern_uuid = "test-pattern-uuid".to_string();
        db.insert_vibration_pattern_with_uuid(
            &pattern_uuid,
            "Test Pattern",
            400,
            &[0.0, 1.0, 0.0],
            ChartKind::Line,
            false,
        )
        .unwrap();
        (db, sound_uuid, pattern_uuid)
    }

    fn cfg_with_known_uuids(
        timing: PresetTiming,
        sound_uuid: &str,
        pattern_uuid: &str,
    ) -> PresetConfig {
        PresetConfig {
            label: PresetLabel { enabled: true, uuid: Some("label-uuid".into()) },
            starting_bell: PresetStartingBell {
                enabled: true,
                sound_uuid: sound_uuid.into(),
                prep_time_enabled: true,
                prep_time_secs: 30,
                signal_mode: crate::bells::SignalMode::Both,
                vibration_pattern_uuid: pattern_uuid.into(),
                volume: Default::default(),
            },
            interval_bells: PresetIntervalBells {
                enabled: true,
                bells: vec![PresetIntervalBell {
                    kind: crate::db::IntervalBellKind::Interval,
                    time: BellTime::new(5, TimeUnit::Min),
                    jitter: BellTime::new(30, TimeUnit::Sec),
                    step: BellTime::ZERO,
                    sound_uuid: sound_uuid.into(),
                    enabled: true,
                    signal_mode: crate::bells::SignalMode::Sound,
                    vibration_pattern_uuid: crate::db::VibrationPatternUuid::default(),
                    volume: Default::default(),
                    uuid: Default::default(),
                }],
            },
            end_bell: PresetEndBell {
                enabled: true,
                sound_uuid: sound_uuid.into(),
                signal_mode: crate::bells::SignalMode::Vibration,
                vibration_pattern_uuid: pattern_uuid.into(),
                volume: Default::default(),
            },
            timing,
            cues_signal_mode: crate::bells::SignalMode::Both,
            keep_screen_awake: true,
            auto_finish: false,
            do_not_disturb: false,
            box_breath_cues: PresetBoxBreathCues::default(),
        }
    }

    #[test]
    fn apply_writes_per_mode_settings_keyed_by_session_mode() {
        let (db, sound, pattern) = fresh_db();
        let cfg = cfg_with_known_uuids(
            PresetTiming::Timer { stopwatch: true, duration_secs: 600 },
            &sound,
            &pattern,
        );

        apply(&db, &cfg, SessionMode::Timer, true).expect("apply succeeds");

        // Per-mode keys land at the Timer-keyed setting names.
        assert_eq!(
            db.get_setting(stopwatch_key_for_mode(SessionMode::Timer), "false").unwrap(),
            "true"
        );
        assert_eq!(
            db.get_setting(label_active_key_for_mode(SessionMode::Timer), "false").unwrap(),
            "true"
        );
        assert_eq!(
            db.get_setting(signal_mode_key_for_mode(SessionMode::Timer), "").unwrap(),
            "both"
        );
        assert_eq!(
            db.get_setting(keep_screen_awake_key_for_mode(SessionMode::Timer), "false").unwrap(),
            "true"
        );

        // ...and don't bleed into the Box-Breath or Guided keys
        // (defaults still active there).
        assert_eq!(
            db.get_setting(stopwatch_key_for_mode(SessionMode::BoxBreath), "false").unwrap(),
            "false"
        );
        assert_eq!(
            db.get_setting(stopwatch_key_for_mode(SessionMode::Guided), "false").unwrap(),
            "false"
        );
    }

    #[test]
    fn a_preset_whose_sound_or_pattern_is_gone_still_applies() {
        // Sync brings rows in order, so a missing one was deleted and
        // waiting for it never ends; Setup shows that bell as Missing.
        let (db, _sound, _pattern) = fresh_db();
        let cfg = cfg_with_known_uuids(
            PresetTiming::Timer { stopwatch: false, duration_secs: 600 },
            "deleted-sound",
            "deleted-pattern",
        );
        apply(&db, &cfg, SessionMode::Timer, true).expect("apply succeeds");
        assert_eq!(db.get_setting(end_bell_sound_key_for_mode(SessionMode::Timer), "").unwrap(), "deleted-sound");
        assert_eq!(db.get_setting("starting_bell_pattern", "").unwrap(), "deleted-pattern");
    }

    #[test]
    fn a_box_breath_preset_leaves_the_timer_bells_alone() {
        // Starting bell, preparation and interval bells are Timer-only
        // settings; the bundled Box Breath preset switched them off.
        let (db, sound, pattern) = fresh_db();
        let timer = cfg_with_known_uuids(
            PresetTiming::Timer { stopwatch: false, duration_secs: 600 },
            &sound,
            &pattern,
        );
        apply(&db, &timer, SessionMode::Timer, true).unwrap();
        let before = snapshot(&db, SessionMode::Timer, timer.timing.clone()).unwrap();
        let [.., (_, _, mode, box_breath)] = crate::seeds::default_presets();
        assert_eq!(mode, SessionMode::BoxBreath);
        apply(&db, &box_breath, SessionMode::BoxBreath, true).unwrap();
        let after = snapshot(&db, SessionMode::Timer, timer.timing.clone()).unwrap();
        assert_eq!(after.starting_bell, before.starting_bell);
        assert_eq!(after.interval_bells, before.interval_bells);
    }

    #[test]
    fn apply_with_timer_preset_does_not_touch_box_breath_phases() {
        let (db, sound, pattern) = fresh_db();
        // Pre-set a known phase state so we can verify it survives the apply.
        db.set_box_breath_phase(
            Phase::In,
            true,
            SignalMode::Sound,
            &sound,
            &pattern,
            crate::bell_volume::BellVolume::default(),
        ).unwrap();

        let cfg = cfg_with_known_uuids(
            PresetTiming::Timer { stopwatch: false, duration_secs: 600 },
            &sound,
            &pattern,
        );
        apply(&db, &cfg, SessionMode::Timer, true).expect("apply succeeds");

        // The phase row must still hold our pre-applied state. Apply
        // wrote no box-breath phases because cfg.timing is Timer.
        let phase = db.get_box_breath_phase(Phase::In).unwrap().unwrap();
        assert!(phase.enabled);
        assert_eq!(phase.signal_mode, SignalMode::Sound);
        assert_eq!(phase.sound_uuid, sound);
    }

    #[test]
    fn a_phase_named_twice_takes_its_last_entry() {
        // Written in order, the last entry is what stays.
        let db = Database::open_in_memory().unwrap();
        db.seed_box_breath_phases().unwrap();
        let mut cfg = current_setup(&db, SessionMode::BoxBreath).unwrap();
        let inhale = cfg.box_breath_cues.phases.iter().find(|p| p.phase == Phase::In).unwrap().clone();
        cfg.box_breath_cues.phases.push(PresetBoxBreathPhase { sound_uuid: "other-sound".into(), ..inhale });
        apply(&db, &cfg, SessionMode::BoxBreath, true).unwrap();
        assert_eq!(db.get_box_breath_phase(Phase::In).unwrap().unwrap().sound_uuid.as_str(), "other-sound");
    }

    #[test]
    fn apply_with_box_breath_preset_writes_phase_rows() {
        let (db, sound, pattern) = fresh_db();

        let cfg = PresetConfig {
            label: PresetLabel::default(),
            starting_bell: PresetStartingBell::default(),
            interval_bells: PresetIntervalBells::default(),
            end_bell: PresetEndBell::default(),
            timing: PresetTiming::BoxBreath {
                stopwatch: true,
                inhale_secs: 4,
                hold_full_secs: 4,
                exhale_secs: 4,
                hold_empty_secs: 4,
                duration_secs: 0,
            },
            cues_signal_mode: crate::bells::SignalMode::Sound,
            keep_screen_awake: false,
            auto_finish: false,
            do_not_disturb: false,
            box_breath_cues: PresetBoxBreathCues {
                master_enabled: true,
                phases: vec![PresetBoxBreathPhase {
                    phase: Phase::In,
                    enabled: true,
                    signal_mode: crate::bells::SignalMode::Sound,
                    sound_uuid: sound.clone().into(),
                    pattern_uuid: pattern.clone().into(),
                    volume: Default::default(),
                }],
            },
        };

        apply(&db, &cfg, SessionMode::BoxBreath, true).expect("apply succeeds");

        let phase = db.get_box_breath_phase(Phase::In).unwrap().unwrap();
        assert!(phase.enabled);
        assert_eq!(phase.sound_uuid, sound);
        assert_eq!(phase.pattern_uuid, pattern);
        assert_eq!(
            db.get_setting("boxbreath_cues_active", "false").unwrap(),
            "true"
        );
    }

    fn bell(minutes: u32, enabled: bool) -> PresetIntervalBell {
        PresetIntervalBell {
            kind: crate::db::IntervalBellKind::Interval,
            time: BellTime::new(minutes, TimeUnit::Min),
            jitter: BellTime::ZERO,
            step: BellTime::ZERO,
            sound_uuid: "s".into(),
            enabled,
            signal_mode: crate::bells::SignalMode::Sound,
            vibration_pattern_uuid: "p".into(),
            volume: Default::default(),
            uuid: Default::default(),
        }
    }

    fn with_bells(bells: Vec<PresetIntervalBell>) -> PresetConfig {
        PresetConfig {
            interval_bells: PresetIntervalBells { enabled: true, bells },
            ..Default::default()
        }
    }

    fn bell_rows(db: &Database) -> Vec<(u32, bool)> {
        db.list_interval_bells().unwrap().iter().map(|b| (b.time.number(), b.enabled)).collect()
    }

    #[test]
    fn a_preset_switches_the_library_bells_and_never_deletes_one() {
        // Deleting the other bells lost the ones set up for other
        // presets, and two devices applying offline doubled them.
        let db = Database::open_in_memory().unwrap();
        apply(&db, &with_bells(vec![bell(5, true)]), SessionMode::Timer, true).unwrap();
        apply(&db, &with_bells(vec![bell(10, true)]), SessionMode::Timer, true).unwrap();
        assert_eq!(bell_rows(&db), [(5, false), (10, true)], "the other preset's bell stays, switched off");
        apply(&db, &with_bells(vec![bell(5, true)]), SessionMode::Timer, true).unwrap();
        assert_eq!(bell_rows(&db), [(5, true), (10, false)], "and is found again, not added twice");
    }

    #[test]
    fn a_preset_finds_its_own_bell_after_the_bell_was_edited() {
        let db = Database::open_in_memory().unwrap();
        apply(&db, &with_bells(vec![bell(5, true)]), SessionMode::Timer, true).unwrap();
        let saved = snapshot(&db, SessionMode::Timer, PresetTiming::default()).unwrap();
        let row = db.list_interval_bells().unwrap().remove(0);
        db.update_interval_bell(&IntervalBell { time: BellTime::new(7, TimeUnit::Min), enabled: false, ..row }).unwrap();
        apply(&db, &saved, SessionMode::Timer, true).unwrap();
        assert_eq!(bell_rows(&db), [(7, true)]);
    }

    /// Apply `bells`, save them as a starred Timer preset, return it.
    fn saved_preset(db: &Database, bells: Vec<PresetIntervalBell>) -> PresetConfig {
        apply(db, &with_bells(bells), SessionMode::Timer, true).unwrap();
        let saved = snapshot(db, SessionMode::Timer, PresetTiming::default()).unwrap();
        db.insert_preset("P", SessionMode::Timer, &saved.to_json()).unwrap();
        saved
    }

    fn row_at(db: &Database, minutes: u32) -> IntervalBell {
        db.list_interval_bells().unwrap().into_iter().find(|b| b.time.number() == minutes).unwrap()
    }

    fn sorted_rows(db: &Database) -> Vec<(u32, bool)> {
        let mut rows = bell_rows(db);
        rows.sort();
        rows
    }

    fn at(minutes: u32, b: IntervalBell) -> IntervalBell {
        IntervalBell { time: BellTime::new(minutes, TimeUnit::Min), ..b }
    }

    #[test]
    fn editing_a_preset_bell_makes_a_new_bell() {
        let db = Database::open_in_memory().unwrap();
        let quiet = PresetIntervalBell { volume: crate::bell_volume::BellVolume::from_percent(30.0), ..bell(5, true) };
        let preset = saved_preset(&db, vec![quiet]);
        let old = row_at(&db, 5);
        let edited = IntervalBell { sound_uuid: "t".into(), volume: crate::bell_volume::BellVolume::from_percent(80.0), ..at(7, old.clone()) };
        let BellEdit::Copied(new) = edit_interval_bell(&db, &edited).unwrap() else { panic!("not copied") };
        assert_ne!(new, old.uuid);
        assert_eq!(sorted_rows(&db), [(5, false), (7, true)]);
        assert_eq!((row_at(&db, 7).uuid, row_at(&db, 7).sound_uuid.as_str(), row_at(&db, 7).volume.percent()), (new, "t", 80));
        apply(&db, &preset, SessionMode::Timer, true).unwrap();
        assert_eq!(sorted_rows(&db), [(5, true), (7, false)]);
        assert_eq!((row_at(&db, 5).sound_uuid.as_str(), row_at(&db, 5).volume.percent()), ("s", 30));
    }

    #[test]
    fn an_unreadable_preset_keeps_every_bell() {
        let db = Database::open_in_memory().unwrap();
        apply(&db, &with_bells(vec![bell(5, true)]), SessionMode::Timer, true).unwrap();
        let unknown = LAST_RELEASE_PRESET.replace("\"kind\": \"fixed_from_end\"", "\"kind\": \"random_from_end\"");
        db.insert_preset("From a newer version", SessionMode::Timer, &unknown).unwrap();
        let old = row_at(&db, 5);
        assert!(matches!(edit_interval_bell(&db, &at(7, old)).unwrap(), BellEdit::Copied(_)));
        assert_eq!(sorted_rows(&db), [(5, false), (7, true)]);
    }

    #[test]
    fn a_readded_preset_bell_is_one_change() {
        let db = Database::open_in_memory().unwrap();
        let loud = PresetIntervalBell { volume: crate::bell_volume::BellVolume::from_percent(80.0), ..bell(5, true) };
        let preset = with_bells(vec![loud]);
        apply(&db, &preset, SessionMode::Timer, true).unwrap();
        let bells = db.list_interval_bells().unwrap();
        assert_eq!(bells.len(), 1);
        assert_eq!(bells[0].volume.percent(), 80);
        let bell_events = events_of(&db).into_iter().filter(|e| e.target_id == bells[0].uuid.as_str()).count();
        assert_eq!(bell_events, 1, "the bell is one change");
    }

    #[test]
    fn a_save_without_changes_copies_nothing() {
        let db = Database::open_in_memory().unwrap();
        saved_preset(&db, vec![bell(5, true)]);
        assert_eq!(edit_interval_bell(&db, &row_at(&db, 5)).unwrap(), BellEdit::InPlace);
        assert_eq!(bell_rows(&db), [(5, true)]);
    }

    #[test]
    fn only_bells_a_preset_rings_are_copied() {
        let db = Database::open_in_memory().unwrap();
        apply(&db, &with_bells(vec![bell(10, true)]), SessionMode::Timer, true).unwrap();
        saved_preset(&db, vec![bell(5, true)]);
        let mut bells_off = snapshot(&db, SessionMode::Timer, PresetTiming::default()).unwrap();
        bells_off.interval_bells.enabled = false;
        bells_off.interval_bells.bells.retain(|b| b.time.number() == 5);
        bells_off.interval_bells.bells[0].uuid = row_at(&db, 10).uuid;
        db.insert_preset("Bells off", SessionMode::Timer, &bells_off.to_json()).unwrap();
        let breath = PresetConfig {
            timing: PresetTiming::BoxBreath { stopwatch: false, inhale_secs: 4, hold_full_secs: 4, exhale_secs: 4, hold_empty_secs: 4, duration_secs: 300 },
            interval_bells: PresetIntervalBells { enabled: true, bells: vec![PresetIntervalBell { enabled: true, ..PresetIntervalBell::from(row_at(&db, 10)) }] },
            ..Default::default()
        };
        db.insert_preset("Breath", SessionMode::BoxBreath, &breath.to_json()).unwrap();
        assert_eq!(edit_interval_bell(&db, &at(12, row_at(&db, 10))).unwrap(), BellEdit::InPlace);
        assert_eq!(bell_rows(&db), [(12, false), (5, true)]);
    }

    #[test]
    fn the_new_bell_takes_further_edits_in_place() {
        let db = Database::open_in_memory().unwrap();
        saved_preset(&db, vec![bell(5, true)]);
        let BellEdit::Copied(new) = edit_interval_bell(&db, &at(7, row_at(&db, 5))).unwrap() else { panic!("not copied") };
        assert_eq!(edit_interval_bell(&db, &at(9, row_at(&db, 7))).unwrap(), BellEdit::InPlace);
        assert_eq!(sorted_rows(&db), [(5, false), (9, true)]);
        assert_eq!(row_at(&db, 9).uuid, new);
    }

    #[test]
    fn a_bell_no_preset_uses_is_edited_in_place() {
        let db = Database::open_in_memory().unwrap();
        apply(&db, &with_bells(vec![bell(5, true)]), SessionMode::Timer, true).unwrap();
        assert_eq!(edit_interval_bell(&db, &at(7, row_at(&db, 5))).unwrap(), BellEdit::InPlace);
        assert_eq!(bell_rows(&db), [(7, true)]);
    }

    #[test]
    fn the_new_bell_sits_next_to_the_old_one() {
        let db = Database::open_in_memory().unwrap();
        saved_preset(&db, vec![bell(3, true), bell(5, true), bell(10, true)]);
        edit_interval_bell(&db, &at(7, row_at(&db, 5))).unwrap();
        let order: Vec<u32> = bell_rows(&db).iter().map(|r| r.0).collect();
        assert_eq!((order.len(), order[0], order[3]), (4, 3, 10), "{order:?}");
    }

    #[test]
    fn another_device_gets_the_copy_as_it_is() {
        let db = Database::open_in_memory().unwrap();
        saved_preset(&db, vec![bell(3, true), bell(5, true), bell(10, true)]);
        let loud = IntervalBell { volume: crate::bell_volume::BellVolume::from_percent(80.0), ..at(7, row_at(&db, 5)) };
        edit_interval_bell(&db, &loud).unwrap();
        let peer = Database::open_in_memory().unwrap();
        crate::db::test_helpers::push(&db, &peer);
        let rows = |db: &Database| -> Vec<(String, u32, bool, u8, String)> {
            db.list_interval_bells().unwrap().into_iter()
                .map(|b| (b.uuid.as_str().to_owned(), b.time.number(), b.enabled, b.volume.percent(), b.created_iso))
                .collect()
        };
        assert_eq!(rows(&peer), rows(&db));
    }

    #[test]
    fn two_devices_editing_the_same_bell_keep_one_copy() {
        let phone = Database::open_in_memory().unwrap();
        saved_preset(&phone, vec![bell(5, true)]);
        let laptop = Database::open_in_memory().unwrap();
        crate::db::test_helpers::push(&phone, &laptop);
        edit_interval_bell(&phone, &at(7, row_at(&phone, 5))).unwrap();
        edit_interval_bell(&laptop, &at(9, row_at(&laptop, 5))).unwrap();
        crate::db::test_helpers::exchange(&phone, &laptop);
        assert_eq!(sorted_rows(&phone).len(), 2, "{:?}", sorted_rows(&phone));
        assert_eq!(sorted_rows(&phone), sorted_rows(&laptop));
        assert_eq!(sorted_rows(&phone)[0], (5, false));
        assert!([(7, true), (9, true)].contains(&sorted_rows(&phone)[1]), "one of the two edits");
    }

    #[test]
    fn a_second_copy_of_the_same_bell_is_a_bell_of_its_own() {
        let db = Database::open_in_memory().unwrap();
        saved_preset(&db, vec![bell(5, true)]);
        edit_interval_bell(&db, &at(7, row_at(&db, 5))).unwrap();
        let old = row_at(&db, 5);
        db.set_interval_bell_enabled(old.uuid.as_str(), true).unwrap();
        edit_interval_bell(&db, &at(9, row_at(&db, 5))).unwrap();
        assert_eq!(sorted_rows(&db), [(5, false), (7, true), (9, true)]);
    }

    #[test]
    fn a_deleted_copy_is_not_brought_back_by_the_next_edit() {
        let db = Database::open_in_memory().unwrap();
        let a = saved_preset(&db, vec![bell(5, true)]);
        edit_interval_bell(&db, &at(7, row_at(&db, 5))).unwrap();
        let b = snapshot(&db, SessionMode::Timer, PresetTiming::default()).unwrap();
        db.insert_preset("B", SessionMode::Timer, &b.to_json()).unwrap();
        db.delete_interval_bell(row_at(&db, 7).uuid.as_str()).unwrap();
        apply(&db, &a, SessionMode::Timer, true).unwrap();
        edit_interval_bell(&db, &at(12, row_at(&db, 5))).unwrap();
        apply(&db, &b, SessionMode::Timer, true).unwrap();
        assert_eq!(sorted_rows(&db), [(5, false), (7, true), (12, false)]);
    }

    #[test]
    fn a_preset_whose_bell_was_re_made_keeps_it_too() {
        let db = Database::open_in_memory().unwrap();
        let preset = saved_preset(&db, vec![bell(5, true)]);
        db.delete_interval_bell(row_at(&db, 5).uuid.as_str()).unwrap();
        apply(&db, &preset, SessionMode::Timer, true).unwrap();
        assert!(matches!(edit_interval_bell(&db, &at(7, row_at(&db, 5))).unwrap(), BellEdit::Copied(_)));
        assert_eq!(sorted_rows(&db), [(5, false), (7, true)]);
    }

    #[test]
    fn an_old_preset_keeps_its_bell_too() {
        let db = Database::open_in_memory().unwrap();
        apply(&db, &with_bells(vec![bell(5, true)]), SessionMode::Timer, true).unwrap();
        let mut old = snapshot(&db, SessionMode::Timer, PresetTiming::default()).unwrap();
        old.interval_bells.bells[0].uuid = Default::default();
        db.insert_preset("Old", SessionMode::Timer, &old.to_json()).unwrap();
        assert!(matches!(edit_interval_bell(&db, &at(7, row_at(&db, 5))).unwrap(), BellEdit::Copied(_)));
        assert_eq!(sorted_rows(&db), [(5, false), (7, true)]);
    }

    #[test]
    fn a_deleted_bell_comes_back_when_a_preset_rings_it() {
        let db = Database::open_in_memory().unwrap();
        let preset = with_bells(vec![bell(5, true), bell(10, false)]);
        apply(&db, &preset, SessionMode::Timer, true).unwrap();
        assert_eq!(bell_rows(&db), [(5, true)], "a bell the preset keeps off is not added");
        let row = db.list_interval_bells().unwrap().remove(0);
        db.delete_interval_bell(row.uuid.as_str()).unwrap();
        apply(&db, &preset, SessionMode::Timer, true).unwrap();
        assert_eq!(bell_rows(&db), [(5, true)]);
    }

    #[test]
    fn applying_the_same_preset_again_writes_no_bell_events() {
        let db = Database::open_in_memory().unwrap();
        let bell_events = |db: &Database| {
            db.all_events().unwrap().iter().filter(|e| e.kind.starts_with("interval_bell")).count()
        };
        let preset = with_bells(vec![bell(5, true), bell(10, true)]);
        apply(&db, &preset, SessionMode::Timer, true).unwrap();
        let after_first = bell_events(&db);
        apply(&db, &preset, SessionMode::Timer, true).unwrap();
        assert_eq!(bell_events(&db), after_first);
    }

    #[test]
    fn switched_off_bells_and_their_order_do_not_change_the_active_preset() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("timer_session_secs", "600").unwrap();
        apply(&db, &with_bells(vec![bell(5, true), bell(10, true)]), SessionMode::Timer, true).unwrap();
        let mut saved = snapshot(&db, SessionMode::Timer, PresetTiming::default()).unwrap();
        saved.interval_bells.bells.reverse();
        db.insert_preset("Two bells", SessionMode::Timer, &saved.to_json()).unwrap();
        assert_eq!(active(&db, SessionMode::Timer).len(), 1, "saved in another order");
        db.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::Interval, time: BellTime::new(3, TimeUnit::Min), sound_uuid: crate::db::BellSoundUuid::new("s"), vibration_pattern_uuid: crate::db::VibrationPatternUuid::new("p"), ..crate::db::IntervalBell::new_default() }).unwrap();
        let extra = db.list_interval_bells().unwrap().into_iter().find(|b| b.time == BellTime::new(3, TimeUnit::Min)).unwrap();
        assert_eq!(active(&db, SessionMode::Timer).len(), 0, "a third bell rings");
        db.set_interval_bell_enabled(extra.uuid.as_str(), false).unwrap();
        assert_eq!(active(&db, SessionMode::Timer).len(), 1, "switched off, it doesn't count");
    }

    fn active(db: &Database, mode: SessionMode) -> std::collections::HashSet<String> {
        active_presets(db, mode, &crate::db::list_starred_presets_for_mode_from_db(db, mode).unwrap(), true).unwrap()
    }

    /// The names of the presets that show their check, sorted.
    fn active_names(db: &Database, mode: SessionMode) -> Vec<String> {
        let uuids = active(db, mode);
        let mut names: Vec<String> = crate::db::list_presets_for_mode_from_db(db, mode)
            .unwrap()
            .into_iter()
            .filter(|p| uuids.contains(p.uuid.as_str()))
            .map(|p| p.name)
            .collect();
        names.sort();
        names
    }

    #[test]
    fn the_active_preset_is_the_one_matching_setup() {
        let (db, sound, pattern) = fresh_db();
        let timing = PresetTiming::Timer { stopwatch: false, duration_secs: 1200 };
        let config = cfg_with_known_uuids(timing.clone(), &sound, &pattern);
        apply(&db, &config, SessionMode::Timer, true).unwrap();
        db.set_setting("timer_session_secs", "1200").unwrap();
        let quiet = snapshot(&db, SessionMode::Timer, timing.clone()).unwrap();
        db.insert_preset("Quiet", SessionMode::Timer, &quiet.to_json()).unwrap();
        db.set_setting("starting_bell_active", if quiet.starting_bell.enabled { "false" } else { "true" }).unwrap();
        let other = snapshot(&db, SessionMode::Timer, timing.clone()).unwrap();
        db.insert_preset("Other", SessionMode::Timer, &other.to_json()).unwrap();
        db.insert_preset_with_uuid(&crate::db::mint_uuid(), "Unstarred", SessionMode::Timer, false, &other.to_json()).unwrap();
        let names = || active_names(&db, SessionMode::Timer);
        assert_eq!(names(), ["Other"], "only starred ones show");
        db.set_setting("starting_bell_active", if quiet.starting_bell.enabled { "true" } else { "false" }).unwrap();
        assert_eq!(names(), ["Quiet"], "set back, it matches again");
        db.set_setting("timer_session_secs", "1500").unwrap();
        assert!(names().is_empty(), "another duration matches none");
        db.set_setting("timer_session_secs", "1200").unwrap();
        db.set_setting("timer_stopwatch_active", "true").unwrap();
        assert!(names().is_empty(), "the stopwatch toggle counts too");
    }

    #[test]
    fn a_preset_saved_with_the_label_off_keeps_its_check() {
        let (db, sound, pattern) = fresh_db();
        let timing = PresetTiming::Timer { stopwatch: false, duration_secs: 1200 };
        let mut plain = cfg_with_known_uuids(timing.clone(), &sound, &pattern);
        plain.label = PresetLabel { enabled: false, uuid: None };
        let mut labelled = plain.clone();
        labelled.label = PresetLabel { enabled: true, uuid: Some("label-uuid".into()) };
        db.insert_preset("A", SessionMode::Timer, &plain.to_json()).unwrap();
        db.insert_preset("B", SessionMode::Timer, &labelled.to_json()).unwrap();
        db.set_setting("timer_session_secs", "1200").unwrap();
        apply(&db, &labelled, SessionMode::Timer, true).unwrap();
        apply(&db, &plain, SessionMode::Timer, true).unwrap();
        assert_eq!(active_names(&db, SessionMode::Timer), ["A"], "A, applied last, shows its check");
    }

    #[test]
    fn only_what_setup_shows_decides_the_active_preset() {
        // On the phone no preset ever matched: Timer presets carry the
        // Box Breath cues as they were when saved, and the bundled
        // Box Breath presets carry no phase cues at all.
        let (db, sound, pattern) = fresh_db();
        let timing = PresetTiming::Timer { stopwatch: false, duration_secs: 1200 };
        apply(&db, &cfg_with_known_uuids(timing.clone(), &sound, &pattern), SessionMode::Timer, true).unwrap();
        db.set_setting("timer_session_secs", "1200").unwrap();
        let timer = snapshot(&db, SessionMode::Timer, timing).unwrap();
        db.insert_preset("Sit", SessionMode::Timer, &timer.to_json()).unwrap();
        let mut breath = snapshot(&db, SessionMode::BoxBreath, PresetTiming::BoxBreath {
            stopwatch: false, inhale_secs: 4, hold_full_secs: 4, exhale_secs: 4, hold_empty_secs: 4, duration_secs: 300,
        }).unwrap();
        breath.box_breath_cues.phases.clear();
        db.insert_preset("Box", SessionMode::BoxBreath, &breath.to_json()).unwrap();
        db.set_box_breath_phase(
            crate::db::Phase::In, false, SignalMode::Vibration, &sound, &pattern, Default::default(),
        )
        .unwrap();
        db.set_setting("interval_bells_active", if timer.interval_bells.enabled { "false" } else { "true" }).unwrap();
        db.set_setting("breathing_session_secs", "300").unwrap();

        assert!(active(&db, SessionMode::Timer).is_empty(), "the interval bells show in Timer");
        db.set_setting("interval_bells_active", if timer.interval_bells.enabled { "true" } else { "false" }).unwrap();
        assert_eq!(active(&db, SessionMode::Timer).len(), 1, "changed Box Breath cues don't count in Timer");
        db.set_setting("interval_bells_active", if timer.interval_bells.enabled { "false" } else { "true" }).unwrap();
        assert_eq!(active(&db, SessionMode::BoxBreath).len(), 1, "hidden bells and unset phase cues don't count");
    }

    #[test]
    fn snapshot_apply_round_trip_preserves_settings_and_bells() {
        let (db, sound, pattern) = fresh_db();
        let original = cfg_with_known_uuids(
            PresetTiming::Timer { stopwatch: false, duration_secs: 1200 },
            &sound,
            &pattern,
        );
        // Step 1: apply original to the DB.
        apply(&db, &original, SessionMode::Timer, true).expect("apply succeeds");

        // Step 2: snapshot back. Pass the same timing — the shell
        // would build it from its widget state at this moment.
        let round_tripped = snapshot(
            &db,
            SessionMode::Timer,
            original.timing.clone(),
        )
        .unwrap();

        // Settings + label should round-trip. Added interval bells get
        // fresh row UUIDs, so we compare by structural fields rather
        // than serializing.
        assert_eq!(round_tripped.label, original.label);
        assert_eq!(round_tripped.starting_bell, original.starting_bell);
        assert_eq!(round_tripped.end_bell, original.end_bell);
        assert_eq!(round_tripped.cues_signal_mode, original.cues_signal_mode);
        assert_eq!(round_tripped.keep_screen_awake, original.keep_screen_awake);
        assert_eq!(round_tripped.timing, original.timing);
        // interval-bell content (minus the row uuids).
        assert_eq!(
            round_tripped.interval_bells.enabled,
            original.interval_bells.enabled
        );
        assert_eq!(
            round_tripped.interval_bells.bells.len(),
            original.interval_bells.bells.len()
        );
        for (got, exp) in round_tripped
            .interval_bells
            .bells
            .iter()
            .zip(original.interval_bells.bells.iter())
        {
            assert_eq!(got.kind, exp.kind);
            assert_eq!(got.time, exp.time);
            assert_eq!(got.jitter, exp.jitter);
            assert_eq!(got.step, exp.step);
            assert_eq!(got.sound_uuid, exp.sound_uuid);
            assert_eq!(got.enabled, exp.enabled);
            assert_eq!(got.signal_mode, exp.signal_mode);
        }
    }

    // ── Bell volumes ───────────────────────────────────────────────

    use crate::bell_volume::BellVolume;

    /// A Timer preset with distinct volumes on every bell, plus a
    /// Box Breath preset with distinct volumes on each phase cue.
    fn presets_with_volumes(sound: &str, pattern: &str) -> (PresetConfig, PresetConfig) {
        let mut timer = cfg_with_known_uuids(
            PresetTiming::Timer { stopwatch: false, duration_secs: 1200 },
            sound,
            pattern,
        );
        timer.starting_bell.volume = BellVolume::from_percent(15.0);
        timer.end_bell.volume = BellVolume::from_percent(85.0);
        let bell = |minutes, volume| PresetIntervalBell {
            kind: crate::db::IntervalBellKind::Interval,
            time: BellTime::new(minutes, TimeUnit::Min),
            jitter: BellTime::ZERO,
            step: BellTime::ZERO,
            sound_uuid: sound.into(),
            enabled: true,
            signal_mode: crate::bells::SignalMode::Sound,
            vibration_pattern_uuid: pattern.into(),
            volume: BellVolume::from_percent(volume),
            uuid: Default::default(),
        };
        timer.interval_bells = PresetIntervalBells {
            enabled: true,
            bells: vec![bell(5, 25.0), bell(10, 70.0)],
        };
        let phase = |name: Phase, volume| PresetBoxBreathPhase {
            phase: name,
            enabled: true,
            signal_mode: crate::bells::SignalMode::Sound,
            sound_uuid: sound.into(),
            pattern_uuid: pattern.into(),
            volume: BellVolume::from_percent(volume),
        };
        let box_breath = PresetConfig {
            timing: PresetTiming::BoxBreath {
                stopwatch: false,
                inhale_secs: 4,
                hold_full_secs: 4,
                exhale_secs: 4,
                hold_empty_secs: 4,
                duration_secs: 600,
            },
            end_bell: PresetEndBell { volume: BellVolume::from_percent(35.0), ..timer.end_bell.clone() },
            box_breath_cues: PresetBoxBreathCues {
                master_enabled: true,
                phases: vec![
                    phase(Phase::In, 10.0),
                    phase(Phase::HoldIn, 30.0),
                    phase(Phase::Out, 60.0),
                    phase(Phase::HoldOut, 90.0),
                ],
            },
            ..timer.clone()
        };
        (timer, box_breath)
    }

    #[test]
    fn applying_a_preset_sets_every_bells_volume() {
        let (db, sound, pattern) = fresh_db();
        let (timer, box_breath) = presets_with_volumes(&sound, &pattern);
        apply(&db, &timer, SessionMode::Timer, true).unwrap();
        apply(&db, &box_breath, SessionMode::BoxBreath, true).unwrap();

        let starting = crate::bells::starting_bell_cue_from_db(&db, SessionMode::Timer).unwrap().unwrap();
        assert_eq!(starting.volume, BellVolume::from_percent(15.0));
        let end = |mode| {
            crate::bells::end_bell_cue_from_db(&db, crate::bells::DisplayMode::Countdown, mode).unwrap()
                .unwrap()
                .volume
        };
        assert_eq!(end(SessionMode::Timer), BellVolume::from_percent(85.0));
        assert_eq!(end(SessionMode::BoxBreath), BellVolume::from_percent(35.0));
        let bells: Vec<BellVolume> =
            db.list_interval_bells().unwrap().iter().map(|b| b.volume).collect();
        assert_eq!(bells, vec![BellVolume::from_percent(25.0), BellVolume::from_percent(70.0)]);
        let phases: Vec<BellVolume> =
            db.list_box_breath_phases().unwrap().iter().map(|p| p.volume).collect();
        assert_eq!(phases, [10.0, 30.0, 60.0, 90.0].map(BellVolume::from_percent));
    }

    #[test]
    fn a_switched_off_bell_keeps_its_volume_through_a_preset() {
        let (db, sound, pattern) = fresh_db();
        let (mut timer, _) = presets_with_volumes(&sound, &pattern);
        apply(&db, &timer, SessionMode::Timer, true).unwrap();
        timer.interval_bells.bells[1].enabled = false;
        apply(&db, &timer, SessionMode::Timer, true).unwrap();
        let rows = db.list_interval_bells().unwrap();
        assert!(!rows[1].enabled);
        assert_eq!(rows[1].volume, BellVolume::from_percent(70.0));
    }

    #[test]
    fn a_preset_snapshot_saves_every_bells_volume() {
        let (db, sound, pattern) = fresh_db();
        let (timer, box_breath) = presets_with_volumes(&sound, &pattern);
        apply(&db, &timer, SessionMode::Timer, true).unwrap();
        let saved = snapshot(&db, SessionMode::Timer, timer.timing.clone()).unwrap();
        assert_eq!(saved.starting_bell.volume, BellVolume::from_percent(15.0));
        assert_eq!(saved.end_bell.volume, BellVolume::from_percent(85.0));
        let bells: Vec<BellVolume> = saved.interval_bells.bells.iter().map(|b| b.volume).collect();
        assert_eq!(bells, vec![BellVolume::from_percent(25.0), BellVolume::from_percent(70.0)]);

        apply(&db, &box_breath, SessionMode::BoxBreath, true).unwrap();
        let saved = snapshot(&db, SessionMode::BoxBreath, box_breath.timing.clone()).unwrap();
        assert_eq!(saved.end_bell.volume, BellVolume::from_percent(35.0));
        let phases: Vec<BellVolume> =
            saved.box_breath_cues.phases.iter().map(|p| p.volume).collect();
        assert_eq!(phases, [10.0, 30.0, 60.0, 90.0].map(BellVolume::from_percent));
    }

    /// A Timer switch saved on comes back on, through the JSON too.
    fn a_preset_keeps(key: &str, field: fn(&PresetConfig) -> bool) {
        let (db, sound, pattern) = fresh_db();
        let timing = PresetTiming::Timer { stopwatch: false, duration_secs: 1200 };
        apply(&db, &cfg_with_known_uuids(timing.clone(), &sound, &pattern), SessionMode::Timer, true).unwrap();
        db.set_setting(key, "true").unwrap();
        let saved = snapshot(&db, SessionMode::Timer, timing).unwrap();
        db.set_setting(key, "false").unwrap();
        apply(&db, &saved, SessionMode::Timer, true).unwrap();
        assert_eq!(db.get_setting(key, "").unwrap(), "true");
        assert!(field(&PresetConfig::from_json(&saved.to_json()).unwrap()), "it survives the JSON");
    }

    #[test]
    fn a_preset_keeps_auto_finish() {
        a_preset_keeps("timer_auto_finish", |c| c.auto_finish);
    }

    #[test]
    fn a_preset_from_before_auto_finish_applies_it_off() {
        // config_json as 26.10.1 wrote it: no "auto_finish".
        let json = r#"{
            "label": {"enabled": false, "uuid": null},
            "starting_bell": {"enabled": true, "sound_uuid": "s", "prep_time_enabled": false,
                "prep_time_secs": 5, "signal_mode": "sound", "vibration_pattern_uuid": "p", "volume": 50},
            "interval_bells": {"enabled": true, "bells": [{"kind": "interval", "minutes": 5,
                "jitter_pct": 0, "sound_uuid": "s", "enabled": true, "signal_mode": "sound",
                "vibration_pattern_uuid": "p", "volume": 50}]},
            "end_bell": {"enabled": true, "sound_uuid": "s", "signal_mode": "sound",
                "vibration_pattern_uuid": "p", "volume": 50},
            "timing": {"mode": "timer", "stopwatch": false, "duration_secs": 600},
            "cues_signal_mode": "both",
            "keep_screen_awake": false,
            "box_breath_cues": {"master_enabled": false, "phases": []}
        }"#;
        let cfg = PresetConfig::from_json(json).expect("old presets still load");
        let db = Database::open_in_memory().unwrap();
        db.set_setting("timer_auto_finish", "true").unwrap();
        apply(&db, &cfg, SessionMode::Timer, true).unwrap();
        assert_eq!(db.get_setting("timer_auto_finish", "").unwrap(), "false");
    }

    #[test]
    fn a_preset_keeps_do_not_disturb() {
        a_preset_keeps("timer_do_not_disturb", |c| c.do_not_disturb);
    }

    #[test]
    fn a_hidden_do_not_disturb_is_left_alone_by_a_preset() {
        let db = Database::open_in_memory().unwrap();
        let cfg = snapshot(&db, SessionMode::Timer, PresetTiming::Timer { stopwatch: false, duration_secs: 600 }).unwrap();
        db.set_setting("timer_do_not_disturb", "true").unwrap();
        apply(&db, &cfg, SessionMode::Timer, false).unwrap();
        assert_eq!(db.get_setting("timer_do_not_disturb", "").unwrap(), "true", "not shown here: the phone's choice stays");
        apply(&db, &cfg, SessionMode::Timer, true).unwrap();
        assert_eq!(db.get_setting("timer_do_not_disturb", "").unwrap(), "false", "shown: the preset sets it");
    }

    #[test]
    fn a_preset_from_before_do_not_disturb_applies_it_off() {
        assert!(!LAST_RELEASE_PRESET.contains("do_not_disturb"));
        let cfg = PresetConfig::from_json(LAST_RELEASE_PRESET).expect("old presets still load");
        let db = Database::open_in_memory().unwrap();
        db.set_setting("timer_do_not_disturb", "true").unwrap();
        apply(&db, &cfg, SessionMode::Timer, true).unwrap();
        assert_eq!(db.get_setting("timer_do_not_disturb", "").unwrap(), "false");
    }

    #[test]
    fn a_hidden_auto_finish_does_not_change_the_active_preset() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("timer_session_secs", "600").unwrap();
        db.set_setting("timer_stopwatch_active", "true").unwrap();
        let saved = snapshot(&db, SessionMode::Timer, PresetTiming::Timer { stopwatch: true, duration_secs: 600 }).unwrap();
        db.insert_preset("Open", SessionMode::Timer, &saved.to_json()).unwrap();
        db.set_setting("timer_auto_finish", "true").unwrap();
        assert_eq!(active(&db, SessionMode::Timer).len(), 1, "hidden while counting up");
        db.set_setting("timer_stopwatch_active", "false").unwrap();
        let saved = snapshot(&db, SessionMode::Timer, PresetTiming::Timer { stopwatch: false, duration_secs: 600 }).unwrap();
        db.insert_preset("Countdown", SessionMode::Timer, &saved.to_json()).unwrap();
        db.set_setting("timer_auto_finish", "false").unwrap();
        assert!(active(&db, SessionMode::Timer).is_empty(), "shown for a countdown, it counts");
    }

    #[test]
    fn a_hidden_do_not_disturb_does_not_change_the_active_preset() {
        let db = Database::open_in_memory().unwrap();
        let saved = snapshot(&db, SessionMode::Timer, PresetTiming::Timer { stopwatch: false, duration_secs: 600 }).unwrap();
        db.insert_preset("Quiet", SessionMode::Timer, &saved.to_json()).unwrap();
        db.set_setting("timer_do_not_disturb", "true").unwrap();
        let starred = crate::db::list_starred_presets_for_mode_from_db(&db, SessionMode::Timer).unwrap();
        assert_eq!(active_presets(&db, SessionMode::Timer, &starred, false).unwrap().len(), 1, "not shown here: ignored");
        assert!(active_presets(&db, SessionMode::Timer, &starred, true).unwrap().is_empty(), "shown: it counts");
    }

    #[test]
    fn a_preset_saved_before_bell_volumes_loads_at_the_middle() {
        // config_json as v26.8.5 wrote it: no "volume" anywhere.
        let json = r#"{
            "label": {"enabled": false, "uuid": null},
            "starting_bell": {"enabled": true, "sound_uuid": "s", "prep_time_enabled": false,
                "prep_time_secs": 5, "signal_mode": "sound", "vibration_pattern_uuid": "p"},
            "interval_bells": {"enabled": true, "bells": [{"kind": "interval", "minutes": 5,
                "jitter_pct": 0, "sound_uuid": "s", "enabled": true, "signal_mode": "sound",
                "vibration_pattern_uuid": "p"}]},
            "end_bell": {"enabled": true, "sound_uuid": "s", "signal_mode": "sound",
                "vibration_pattern_uuid": "p"},
            "timing": {"mode": "timer", "stopwatch": false, "duration_secs": 600},
            "cues_signal_mode": "both",
            "keep_screen_awake": false,
            "box_breath_cues": {"master_enabled": true, "phases": [{"phase": "in", "enabled": true,
                "signal_mode": "sound", "sound_uuid": "s", "pattern_uuid": "p"}]}
        }"#;
        let cfg = PresetConfig::from_json(json).expect("old presets still load");
        let middle = BellVolume::default();
        assert_eq!(cfg.starting_bell.volume, middle);
        assert_eq!(cfg.end_bell.volume, middle);
        assert_eq!(cfg.interval_bells.bells[0].volume, middle);
        assert_eq!(cfg.box_breath_cues.phases[0].volume, middle);
        assert!(cfg.interval_bells.bells[0].uuid.is_empty(), "no library row yet: matched by settings");
    }

    #[test]
    fn a_preset_bell_without_seconds_reads_from_minutes() {
        use crate::bells::{BellTime, TimeUnit};
        let mut json: serde_json::Value =
            serde_json::from_str(&with_bells(vec![bell(5, true)]).to_json()).unwrap();
        let old = &mut json["interval_bells"]["bells"][0];
        for key in ["secs", "secs_unit", "jitter_secs", "jitter_unit", "step_secs", "step_unit"] {
            old.as_object_mut().unwrap().remove(key);
        }
        old["jitter_pct"] = 20.into();
        let cfg = PresetConfig::from_json(&json.to_string()).unwrap();
        let b = &cfg.interval_bells.bells[0];
        assert_eq!(
            (b.time, b.jitter, b.step),
            (BellTime::new(5, TimeUnit::Min), BellTime::new(1, TimeUnit::Min), BellTime::ZERO)
        );

        // It matches the library bell it was saved from: no second row.
        let db = Database::open_in_memory().unwrap();
        db.insert_interval_bell(&crate::db::IntervalBell { kind: IntervalBellKind::Interval, time: b.time, jitter: b.jitter, step: b.step, sound_uuid: crate::db::BellSoundUuid::new("s"), vibration_pattern_uuid: crate::db::VibrationPatternUuid::new("p"), ..crate::db::IntervalBell::new_default() })
        .unwrap();
        apply(&db, &cfg, SessionMode::Timer, true).unwrap();
        assert_eq!(db.list_interval_bells().unwrap().len(), 1);

        // Saved now, it still carries what 26.10.1 reads.
        let saved: serde_json::Value = serde_json::from_str(&cfg.to_json()).unwrap();
        let bell = &saved["interval_bells"]["bells"][0];
        assert_eq!((bell["minutes"].as_u64(), bell["jitter_pct"].as_u64()), (Some(5), Some(20)));
    }

    #[test]
    fn a_bell_field_this_version_does_not_know_is_ignored() {
        // How 26.10.1 and older read a bell's "uuid": same derives, no
        // deny_unknown_fields, so presets saved here still load there.
        let mut json: serde_json::Value = serde_json::from_str(&with_bells(vec![bell(5, true)]).to_json()).unwrap();
        json["interval_bells"]["bells"][0]["from_the_future"] = "x".into();
        let cfg = PresetConfig::from_json(&json.to_string()).expect("unknown keys are skipped");
        assert_eq!(cfg.interval_bells.bells[0].time, BellTime::new(5, TimeUnit::Min));
    }

    #[test]
    fn preset_volumes_round_trip_through_json() {
        let (timer, box_breath) = presets_with_volumes("s", "p");
        for cfg in [timer, box_breath] {
            assert_eq!(PresetConfig::from_json(&cfg.to_json()).unwrap(), cfg);
        }
    }

    // ── Setup row summaries (GitHub #20) ──────────────────────────

    fn insert_bell(db: &Database, kind: IntervalBellKind) {
        use crate::bells::{BellTime, TimeUnit};
        db.insert_interval_bell(&crate::db::IntervalBell { kind, time: BellTime::new(5, TimeUnit::Min), jitter: BellTime::ZERO, step: BellTime::ZERO, sound_uuid: crate::db::BellSoundUuid::new(BUNDLED_BOWL_UUID), vibration_pattern_uuid: crate::db::VibrationPatternUuid::new(BUNDLED_PATTERN_PULSE_UUID), signal_mode: SignalMode::Sound, ..crate::db::IntervalBell::new_default() })
        .unwrap();
    }

    fn set_phases(db: &Database, enabled: bool) {
        db.seed_box_breath_phases().unwrap();
        for phase in [Phase::In, Phase::HoldIn, Phase::Out, Phase::HoldOut] {
            db.set_box_breath_phase(
                phase, enabled, SignalMode::Sound, BUNDLED_BOWL_UUID, BUNDLED_PATTERN_PULSE_UUID,
                crate::bell_volume::BellVolume::default(),
            )
            .unwrap();
        }
    }

    #[test]
    fn session_summary_names_stopwatch_and_label() {
        let db = Database::open_in_memory().unwrap();
        let id = db.insert_label("Walking").unwrap().id;
        let uuid = crate::db::list_labels_from_db(&db).unwrap().into_iter().find(|l| l.id == id).unwrap().uuid;
        db.set_setting("timer_stopwatch_active", "true").unwrap();
        db.set_setting("label_active_timer", "true").unwrap();
        db.set_setting("default_label_uuid_timer", uuid.as_str()).unwrap();
        db.set_setting(crate::settings_keys::auto_finish_key_for_mode(SessionMode::Timer), "true").unwrap();
        // Stopwatch has no end to finish at, so Auto-Finish says nothing.
        assert_eq!(
            setup_summaries(&db, SessionMode::Timer).unwrap().session,
            vec![SessionSummaryPart::Stopwatch, SessionSummaryPart::Label("Walking".into())],
        );
        db.set_setting("timer_stopwatch_active", "false").unwrap();
        assert_eq!(
            setup_summaries(&db, SessionMode::Timer).unwrap().session,
            vec![SessionSummaryPart::Label("Walking".into()), SessionSummaryPart::AutoFinish],
        );
    }

    #[test]
    fn the_guided_summary_follows_its_stopwatch() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting(crate::settings_keys::auto_finish_key_for_mode(SessionMode::Guided), "true").unwrap();
        assert_eq!(setup_summaries(&db, SessionMode::Guided).unwrap().session, vec![SessionSummaryPart::AutoFinish]);
        // A guided stopwatch has no end, as in Timer.
        db.set_setting(crate::settings_keys::stopwatch_key_for_mode(SessionMode::Guided), "true").unwrap();
        assert_eq!(setup_summaries(&db, SessionMode::Guided).unwrap().session, vec![SessionSummaryPart::Stopwatch]);
    }

    #[test]
    fn session_summary_is_empty_when_plain() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(setup_summaries(&db, SessionMode::Timer).unwrap().session, vec![]);
        // A label chosen but switched off says nothing.
        db.set_setting("label_active_breathing", "false").unwrap();
        assert_eq!(setup_summaries(&db, SessionMode::BoxBreath).unwrap().session, vec![]);
    }

    #[test]
    fn bells_summary_lists_what_rings_per_mode() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("starting_bell_active", "true").unwrap();
        db.set_setting("interval_bells_active", "true").unwrap();
        for _ in 0..3 {
            insert_bell(&db, IntervalBellKind::Interval);
        }
        let off = db.list_interval_bells().unwrap().remove(0);
        db.set_interval_bell_enabled(off.uuid.as_str(), false).unwrap();
        db.set_setting("boxbreath_cues_active", "true").unwrap();
        set_phases(&db, true);
        use BellsSummaryPart::*;
        assert_eq!(setup_summaries(&db, SessionMode::Timer).unwrap().bells, vec![StartingBell, IntervalBells(2), EndBell]);
        assert_eq!(setup_summaries(&db, SessionMode::BoxBreath).unwrap().bells, vec![EndBell, PhaseCues]);
        assert_eq!(setup_summaries(&db, SessionMode::Guided).unwrap().bells, vec![EndBell]);
    }

    #[test]
    fn bells_summary_leaves_out_muted_bells() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("starting_bell_active", "true").unwrap();
        db.set_setting("starting_bell_signal_mode", "sound").unwrap();
        db.set_setting(crate::settings_keys::end_bell_signal_mode_key_for_mode(SessionMode::Timer), "sound").unwrap();
        db.set_setting(crate::settings_keys::signal_mode_key_for_mode(SessionMode::Timer), "vibration").unwrap();
        assert_eq!(setup_summaries(&db, SessionMode::Timer).unwrap().bells, vec![]);
        // Box Breath: sound-only phase cues under a vibration-only setting.
        db.set_setting("boxbreath_cues_active", "true").unwrap();
        for phase in Phase::all() {
            db.set_box_breath_phase(*phase, true, SignalMode::Sound, BUNDLED_BOWL_UUID, BUNDLED_PATTERN_PULSE_UUID, Default::default()).unwrap();
        }
        db.set_setting(crate::settings_keys::signal_mode_key_for_mode(SessionMode::BoxBreath), "vibration").unwrap();
        assert!(!setup_summaries(&db, SessionMode::BoxBreath).unwrap().bells.contains(&BellsSummaryPart::PhaseCues));
    }

    #[test]
    fn bells_summary_follows_what_rings_with_stopwatch() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("timer_stopwatch_active", "true").unwrap();
        db.set_setting("starting_bell_active", "true").unwrap();
        db.set_setting("interval_bells_active", "true").unwrap();
        insert_bell(&db, IntervalBellKind::Interval);
        insert_bell(&db, IntervalBellKind::FixedFromEnd);
        use BellsSummaryPart::*;
        assert_eq!(setup_summaries(&db, SessionMode::Timer).unwrap().bells, vec![StartingBell, IntervalBells(1)]);
    }

    #[test]
    fn bells_summary_says_no_bells() {
        let db = Database::open_in_memory().unwrap();
        for mode in [SessionMode::Timer, SessionMode::BoxBreath, SessionMode::Guided] {
            db.set_setting(end_bell_active_key_for_mode(mode), "false").unwrap();
        }
        // Switched on, but nothing in them can ring.
        db.set_setting("interval_bells_active", "true").unwrap();
        db.set_setting("boxbreath_cues_active", "true").unwrap();
        set_phases(&db, false);
        for mode in [SessionMode::Timer, SessionMode::BoxBreath, SessionMode::Guided] {
            assert_eq!(setup_summaries(&db, mode).unwrap().bells, vec![], "{mode:?}");
        }
    }
    #[test]
    fn a_preset_that_fails_halfway_stores_nothing() {
        let db = Database::open_in_memory().unwrap();
        let before = crate::db::test_helpers::unsent(&db);
        crate::db::test_helpers::sql(&db,
            "CREATE TEMP TRIGGER full BEFORE INSERT ON interval_bells
             WHEN (SELECT COUNT(*) FROM interval_bells) >= 1
             BEGIN SELECT RAISE(ABORT, 'disk full'); END;");
        let cfg = PresetConfig {
            label: PresetLabel { enabled: true, uuid: Some("label-uuid".into()) },
            timing: PresetTiming::Timer { stopwatch: false, duration_secs: 1500 },
            ..with_bells(vec![bell(5, true), bell(7, true)])
        };
        assert!(apply(&db, &cfg, SessionMode::Timer, true).is_err());
        assert_eq!(bell_rows(&db), vec![]);
        assert_eq!(db.get_setting("interval_bells_active", "unset").unwrap(), "unset");
        assert_eq!(db.get_setting(label_uuid_key_for_mode(SessionMode::Timer), "unset").unwrap(), "unset");
        assert_eq!(db.get_setting("timer_session_secs", "unset").unwrap(), "unset");
        assert_eq!(crate::db::test_helpers::unsent(&db), before, "nothing goes to other devices");
    }

    #[test]
    fn applying_a_preset_stores_its_length() {
        let db = Database::open_in_memory().unwrap();
        let timer = PresetConfig {
            timing: PresetTiming::Timer { stopwatch: false, duration_secs: 1500 },
            ..PresetConfig::default()
        };
        apply(&db, &timer, SessionMode::Timer, true).unwrap();
        assert_eq!(crate::settings_keys::timer_session_secs_from_db(&db).unwrap(), 1500);

        let breath = PresetConfig {
            timing: PresetTiming::BoxBreath {
                stopwatch: false,
                inhale_secs: 4, hold_full_secs: 7, exhale_secs: 8, hold_empty_secs: 0,
                duration_secs: 600,
            },
            ..PresetConfig::default()
        };
        apply(&db, &breath, SessionMode::BoxBreath, true).unwrap();
        assert_eq!(db.get_setting("breathing_in", "").unwrap(), "4");
        assert_eq!(db.get_setting("breathing_hold_in", "").unwrap(), "7");
        assert_eq!(db.get_setting("breathing_out", "").unwrap(), "8");
        assert_eq!(db.get_setting("breathing_hold_out", "").unwrap(), "0");
        assert_eq!(db.get_setting("breathing_session_secs", "").unwrap(), "600");

        // Out of range is stored as the apps store it: clamped.
        let long = PresetConfig {
            timing: PresetTiming::BoxBreath {
                stopwatch: false,
                inhale_secs: 4, hold_full_secs: 4, exhale_secs: 4, hold_empty_secs: 4,
                duration_secs: 30,
            },
            ..PresetConfig::default()
        };
        apply(&db, &long, SessionMode::BoxBreath, true).unwrap();
        assert_eq!(db.get_setting("breathing_session_secs", "").unwrap(), "60");
    }

    #[test]
    fn applying_the_applied_preset_takes_no_lock() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("presets.db");
        let app = Database::open(&path).unwrap();
        app.insert_interval_bell(&IntervalBell::new_default()).unwrap();
        // A ringing bell saved before bells carried their row: found by its settings.
        let ringing = PresetIntervalBell { uuid: Default::default(), ..PresetIntervalBell::from(IntervalBell::new_default()) };
        let cfg = PresetConfig { interval_bells: PresetIntervalBells { enabled: true, bells: vec![ringing] }, ..timer_config() };
        apply(&app, &cfg, SessionMode::Timer, true).unwrap();
        let saved = current_setup(&app, SessionMode::Timer).unwrap();
        assert!(saved.interval_bells.bells.iter().any(|b| b.enabled), "the bell rings");
        // Another preset's bell, switched off: no change for this one.
        app.insert_interval_bell(&IntervalBell { enabled: false, ..IntervalBell::new_default() }).unwrap();
        // A Box Breath preset with its phase cues, applied once.
        crate::bells::edit_slot_bell(&app, BellSlot::BoxBreathCue(Phase::In), &crate::bells::SlotEdit { on: Some(true), ..Default::default() }).unwrap();
        apply(&app, &current_setup(&app, SessionMode::BoxBreath).unwrap(), SessionMode::BoxBreath, true).unwrap();
        let breath = current_setup(&app, SessionMode::BoxBreath).unwrap();
        assert_eq!(breath.box_breath_cues.phases.len(), 4);
        let events = app.pending_event_count().unwrap();
        let sync = Database::open(&path).unwrap();
        crate::db::test_helpers::sql(&sync, "BEGIN IMMEDIATE; INSERT INTO sync_state (key, value) VALUES ('busy', '1');");
        app.set_busy_timeout(std::time::Duration::ZERO).unwrap();
        apply(&app, &saved, SessionMode::Timer, true).expect("nothing to change takes no lock");
        apply(&app, &cfg, SessionMode::Timer, true).expect("nor the same bell found by its settings");
        apply(&app, &breath, SessionMode::BoxBreath, true).expect("a Box Breath preset neither");
        crate::db::test_helpers::sql(&sync, "COMMIT;");
        assert_eq!(app.pending_event_count().unwrap(), events, "no event");
    }

    #[test]
    fn a_preset_that_differs_behind_a_switch_is_still_applied() {
        let db = Database::open_in_memory().unwrap();
        crate::labels::persist_uuid_for_mode(&db, SessionMode::Timer, "walking-uuid").unwrap();
        let off = PresetConfig { label: PresetLabel { enabled: false, uuid: Some("sitting-uuid".into()) }, ..timer_config() };
        apply(&db, &PresetConfig { label: PresetLabel { enabled: false, uuid: Some("walking-uuid".into()) }, ..off.clone() }, SessionMode::Timer, true).unwrap();
        db.insert_preset("Off", SessionMode::Timer, &off.to_json()).unwrap();
        assert_eq!(active(&db, SessionMode::Timer).len(), 1, "shows as active");
        apply(&db, &off, SessionMode::Timer, true).unwrap();
        assert_eq!(crate::labels::label_uuid_from_db(&db, SessionMode::Timer).unwrap(), "sitting-uuid");
    }

    #[test]
    fn a_preset_saved_on_the_default_label_holds_that_label() {
        let db = Database::open_in_memory().unwrap();
        crate::labels::set_active_for_mode(&db, SessionMode::Timer, true).unwrap();
        let cfg = current_setup(&db, SessionMode::Timer).unwrap();
        assert_eq!(cfg.label.uuid.as_ref().map(|u| u.as_str()), Some(crate::seeds::DEFAULT_TIMER_LABEL_UUID));
    }

    #[test]
    fn a_preset_saved_with_the_label_off_puts_its_label_back() {
        let db = Database::open_in_memory().unwrap();
        let saved = current_setup(&db, SessionMode::Timer).unwrap();
        crate::labels::persist_uuid_for_mode(&db, SessionMode::Timer, "walking-uuid").unwrap();
        apply(&db, &saved, SessionMode::Timer, true).unwrap();
        assert!(!crate::labels::label_active_from_db(&db, SessionMode::Timer).unwrap());
        assert_eq!(crate::labels::label_uuid_from_db(&db, SessionMode::Timer).unwrap(), crate::seeds::DEFAULT_TIMER_LABEL_UUID);
    }

    #[test]
    fn a_preset_without_a_label_picks_the_mode_default() {
        let db = Database::open_in_memory().unwrap();
        db.seed_default_labels().unwrap();
        crate::labels::persist_uuid_for_mode(&db, SessionMode::Timer, "walking-uuid").unwrap();
        let cfg = PresetConfig {
            label: PresetLabel { enabled: true, uuid: None },
            ..timer_config()
        };
        db.insert_preset("No label", SessionMode::Timer, &cfg.to_json()).unwrap();
        apply(&db, &cfg, SessionMode::Timer, true).unwrap();
        assert_eq!(crate::labels::label_uuid_from_db(&db, SessionMode::Timer).unwrap(), crate::seeds::DEFAULT_TIMER_LABEL_UUID, "the mode default");
        assert_eq!(active(&db, SessionMode::Timer).len(), 1, "the preset shows as active");
    }

    #[test]
    fn a_preset_without_a_label_keeps_the_label_its_merged_default_went_into() {
        // The mode's default label was merged into "Sitting": the mode
        // and the presets meaning "the default" now mean "Sitting".
        let db = Database::open_in_memory().unwrap();
        db.seed_default_labels().unwrap();
        let default_id = db.insert_label_with_uuid(crate::seeds::DEFAULT_TIMER_LABEL_UUID, "Meditation").unwrap();
        let sitting = db.insert_label_with_uuid("sitting-uuid", "Sitting").unwrap();
        db.insert_label_with_uuid("walking-uuid", "Walking").unwrap();
        let cfg = PresetConfig {
            label: PresetLabel { enabled: true, uuid: None },
            ..timer_config()
        };
        db.insert_preset("Default label", SessionMode::Timer, &cfg.to_json()).unwrap();
        db.merge_labels(default_id, sitting).unwrap();
        crate::labels::persist_uuid_for_mode(&db, SessionMode::Timer, "walking-uuid").unwrap();
        let stored = crate::db::list_presets_from_db(&db).unwrap().remove(0);
        apply(&db, &PresetConfig::from_json(&stored.config_json).unwrap(), SessionMode::Timer, true).unwrap();
        assert_eq!(crate::labels::resolve_label_for_mode(&db, SessionMode::Timer).unwrap().map(|l| l.name).as_deref(), Some("Sitting"));
        assert_eq!(active(&db, SessionMode::Timer).len(), 1, "the preset shows as active");
    }

    #[test]
    fn a_preset_on_a_deleted_default_label_applies_like_a_pinned_one() {
        let db = Database::open_in_memory().unwrap();
        db.seed_default_labels().unwrap();
        let default_id = db.existing_rowid_by_uuid("labels", crate::seeds::DEFAULT_TIMER_LABEL_UUID).unwrap().unwrap();
        db.insert_label_with_uuid("walking-uuid", "Walking").unwrap();
        db.delete_label(default_id).unwrap();
        crate::labels::persist_uuid_for_mode(&db, SessionMode::Timer, "walking-uuid").unwrap();
        let cfg = PresetConfig { label: PresetLabel { enabled: true, uuid: None }, ..timer_config() };
        db.insert_preset("Default label", SessionMode::Timer, &cfg.to_json()).unwrap();
        apply(&db, &cfg, SessionMode::Timer, true).unwrap();
        assert!(crate::labels::label_active_from_db(&db, SessionMode::Timer).unwrap());
        assert_eq!(crate::labels::resolve_label_for_mode(&db, SessionMode::Timer).unwrap(), None, "none picked");
        assert_eq!(active(&db, SessionMode::Timer).len(), 1, "the preset shows as active");
    }

    #[test]
    fn a_preset_from_before_a_merge_applies_like_one_on_a_deleted_label() {
        // It reached this device after the merge, so the merge didn't
        // carry it along: its label, the default, is gone.
        let db = Database::open_in_memory().unwrap();
        db.seed_default_labels().unwrap();
        let default_id = db.insert_label_with_uuid(crate::seeds::DEFAULT_TIMER_LABEL_UUID, "Meditation").unwrap();
        let sitting = db.insert_label_with_uuid("sitting-uuid", "Sitting").unwrap();
        db.merge_labels(default_id, sitting).unwrap();
        let cfg = PresetConfig {
            label: PresetLabel { enabled: true, uuid: None },
            ..timer_config()
        };
        apply(&db, &cfg, SessionMode::Timer, true).unwrap();
        assert_eq!(crate::labels::resolve_label_for_mode(&db, SessionMode::Timer).unwrap(), None, "none picked");
    }

    #[test]
    fn a_label_of_an_unknown_shape_is_left_alone() {
        // A newer version's label part this version doesn't know.
        let newer = r#"{"label": {"enabled": true, "uuid": {"several": ["a", "b"]}}}"#;
        assert_eq!(retarget_label(newer, SessionMode::Timer, crate::seeds::DEFAULT_TIMER_LABEL_UUID, "sitting-uuid"), None);
    }

    #[test]
    fn merging_a_default_away_leaves_other_presets_alone() {
        let db = Database::open_in_memory().unwrap();
        db.seed_default_labels().unwrap();
        let default_id = db.insert_label_with_uuid(crate::seeds::DEFAULT_TIMER_LABEL_UUID, "Meditation").unwrap();
        let sitting = db.insert_label_with_uuid("sitting-uuid", "Sitting").unwrap();
        // Another mode's "default", and a Timer preset with the label off.
        let breath = PresetConfig {
            label: PresetLabel { enabled: true, uuid: None },
            timing: PresetTiming::BoxBreath { stopwatch: false, inhale_secs: 4, hold_full_secs: 4, exhale_secs: 4, hold_empty_secs: 4, duration_secs: 600 },
            ..PresetConfig::default()
        }.to_json();
        let off = PresetConfig { label: PresetLabel { enabled: false, uuid: None }, ..timer_config() }.to_json();
        db.insert_preset("Breath", SessionMode::BoxBreath, &breath).unwrap();
        db.insert_preset("Off", SessionMode::Timer, &off).unwrap();
        db.merge_labels(default_id, sitting).unwrap();
        let after: Vec<String> = crate::db::list_presets_from_db(&db).unwrap().into_iter().map(|p| p.config_json).collect();
        assert!(after.contains(&breath) && after.contains(&off), "{after:?}");
    }

    #[test]
    fn a_preset_with_the_label_off_keeps_the_label_behind_it() {
        let db = Database::open_in_memory().unwrap();
        crate::labels::persist_uuid_for_mode(&db, SessionMode::Timer, "walking-uuid").unwrap();
        let cfg = PresetConfig {
            label: PresetLabel { enabled: false, uuid: None },
            ..PresetConfig::default()
        };
        apply(&db, &cfg, SessionMode::Timer, true).unwrap();
        assert_eq!(db.get_setting(label_active_key_for_mode(SessionMode::Timer), "").unwrap(), "false");
        assert_eq!(crate::labels::label_uuid_from_db(&db, SessionMode::Timer).unwrap(), "walking-uuid");
    }
    #[test]
    fn a_box_breath_preset_takes_the_stored_pattern() {
        let db = Database::open_in_memory().unwrap();
        crate::settings_keys::set_breathing(&db, crate::breath::BreathPattern::clamp_from_raw(5, 7, 8, 0), 900).unwrap();
        assert_eq!(
            PresetTiming::box_breath_from_db(&db, true).unwrap(),
            PresetTiming::BoxBreath {
                stopwatch: true, inhale_secs: 5, hold_full_secs: 7, exhale_secs: 8, hold_empty_secs: 0, duration_secs: 900,
            }
        );
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        assert!(PresetTiming::box_breath_from_db(&db, true).is_err(), "no preset with the defaults");
    }

    #[test]
    fn the_current_setup_is_read_from_the_database() {
        let db = Database::open_in_memory().unwrap();
        crate::settings_keys::set_timer_session_secs(&db, 1500).unwrap();
        db.set_setting(crate::settings_keys::stopwatch_key_for_mode(SessionMode::Timer), "true").unwrap();
        assert_eq!(
            current_setup(&db, SessionMode::Timer).unwrap().timing,
            PresetTiming::Timer { stopwatch: true, duration_secs: 1500 }
        );
        crate::settings_keys::set_breathing(&db, crate::breath::BreathPattern::clamp_from_raw(5, 7, 8, 0), 900).unwrap();
        assert_eq!(
            current_setup(&db, SessionMode::BoxBreath).unwrap().timing,
            PresetTiming::BoxBreath { stopwatch: false, inhale_secs: 5, hold_full_secs: 7, exhale_secs: 8, hold_empty_secs: 0, duration_secs: 900 }
        );
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        assert!(current_setup(&db, SessionMode::Timer).is_err(), "never 10 minutes in its place");
    }

    #[test]
    fn setup_shows_the_stored_values_or_nothing() {
        let db = Database::open_in_memory().unwrap();
        db.seed_all_non_audio().unwrap();
        crate::settings_keys::set_timer_session_secs(&db, 1500).unwrap();
        db.set_setting(crate::settings_keys::stopwatch_key_for_mode(SessionMode::BoxBreath), "true").unwrap();
        let v = SetupValues::from_db(&db, SessionMode::BoxBreath).unwrap();
        assert_eq!((v.timer_secs, v.stopwatch, v.phases.len()), (1500, true, 4));
        assert!(!SetupValues::from_db(&db, SessionMode::Timer).unwrap().stopwatch, "the mode's own switch");
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        assert!(SetupValues::from_db(&db, SessionMode::Timer).is_err(), "never defaults in its place");
    }

    #[test]
    fn an_unreadable_setup_is_an_error_for_the_active_check() {
        let db = Database::open_in_memory().unwrap();
        db.seed_all_non_audio().unwrap();
        crate::db::test_helpers::sql(&db, "ALTER TABLE settings RENAME TO gone");
        assert!(active_presets(&db, SessionMode::Timer, &[], true).is_err());
    }

    #[test]
    fn a_setup_whose_bells_cannot_be_read_is_not_saved() {
        let timing = PresetTiming::Timer { stopwatch: false, duration_secs: 600 };
        for table in ["interval_bells", "settings"] {
            let db = Database::open_in_memory().unwrap();
            crate::db::test_helpers::sql(&db, &format!("ALTER TABLE {table} RENAME TO gone"));
            assert!(snapshot(&db, SessionMode::Timer, timing.clone()).is_err(), "{table}");
        }
    }

    #[test]
    fn a_damaged_signal_setting_is_saved_as_it_plays() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("starting_bell_signal_mode", "loud").unwrap();
        db.set_setting("timer_signal_mode", "loud").unwrap();
        let cfg = snapshot(&db, SessionMode::Timer, PresetTiming::default()).unwrap();
        assert_eq!(cfg.starting_bell.signal_mode, SignalMode::Sound);
        assert_eq!(cfg.cues_signal_mode, SignalMode::Both);
    }

    #[test]
    fn a_preset_without_a_sound_keeps_the_slot_sound() {
        let db = Database::open_in_memory().unwrap();
        db.set_setting("starting_bell_sound", "mine").unwrap();
        db.set_setting(end_bell_sound_key_for_mode(SessionMode::Timer), "mine-too").unwrap();
        let mut cfg = timer_config();
        cfg.starting_bell.sound_uuid = Default::default();
        cfg.end_bell.sound_uuid = Default::default();
        apply(&db, &cfg, SessionMode::Timer, true).unwrap();
        assert_eq!(db.get_setting("starting_bell_sound", "").unwrap(), "mine");
        assert_eq!(db.get_setting(end_bell_sound_key_for_mode(SessionMode::Timer), "").unwrap(), "mine-too");
        assert_eq!(db.get_setting("starting_bell_pattern", "").unwrap(), "pulse-uuid");
    }
}
