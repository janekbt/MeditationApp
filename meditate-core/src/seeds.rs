//! Stable bundled UUIDs + the portable seed lists that depend on
//! them. Lives in core so every shell that opens the same DB seeds
//! exactly the same set of canonical rows — divergent UUIDs would
//! mean a synced peer and a fresh peer end up with parallel
//! "Singing Bowl" rows after the first round-trip.
//!
//! The bundled bells are listed here by file name; each app keeps the
//! audio itself (a GResource on Linux, an extracted file on the
//! phone) and gives the seed its path. Vibration patterns and labels
//! are pure data and travel here in their entirety.

use crate::breath_sound::BreathStyle;
use crate::db::{ChartKind, SessionMode};
use crate::preset_config::{
    PresetBoxBreathCues, PresetConfig, PresetEndBell, PresetIntervalBells,
    PresetLabel, PresetStartingBell, PresetTiming,
};

// ── Bell-sound UUIDs ───────────────────────────────────────────────
// Public so any bundled-row default that needs to spell out a stable
// UUID at compile time (preset configs, SQL schema column DEFAULTs,
// test fixtures across the workspace) can reference the canonical
// constant rather than copy the literal.

pub const BUNDLED_BOWL_UUID: &str = "f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0001";
/// The woodblock, the shortest bell (0.3 s): the lead-in's Test plays it.
pub const BUNDLED_WOODBLOCK_UUID: &str = "f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c000b";
pub const BUNDLED_BELL_UUID: &str = "f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0002";
pub const BUNDLED_GONG_UUID: &str = "f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0003";
/// Named "Kansho" in both apps: the phone's font lacks the macron.
pub const BUNDLED_KANSHO_UUID: &str = "f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0007";

/// The bundled bells, in seed order: (uuid, name, file). UUIDs are
/// stable: append new bells, never edit or reorder a row.
pub const BUNDLED_BELL_SOUNDS: &[(&str, &str, &str)] = &[
    (BUNDLED_BOWL_UUID, "Singing Bowl", "bowl.ogg"),
    (BUNDLED_BELL_UUID, "Bell", "bell.ogg"),
    (BUNDLED_GONG_UUID, "Gong", "gong.ogg"),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0004", "Tibetan Singing Bowl", "tibetan-bowl-medium.ogg"),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0005", "Inkin", "inkin.ogg"),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0006", "Tingsha", "tingsha.ogg"),
    (BUNDLED_KANSHO_UUID, "Kansho", "kansho.ogg"),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0008", "Burmese Brass Bell", "burmese-brass.ogg"),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0009", "Chau Gong", "chau-gong.ogg"),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c000a", "Crystal Bowl", "crystal-bowl.ogg"),
    (BUNDLED_WOODBLOCK_UUID, "Woodblock", "woodblock.ogg"),
];

/// The bundled Box Breath sounds, in seed order: (uuid, name, style).
/// The app makes their audio at each cue, so they have no file. UUIDs
/// are stable: append, never edit or reorder a row.
pub const BUNDLED_BREATH_SOUNDS: &[(&str, &str, BreathStyle)] = &[
    (BUNDLED_AIR_UUID, "Air", BreathStyle::Air),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0102", "Ocean", BreathStyle::Ocean),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0103", "Whisper", BreathStyle::Whisper),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0104", "Wind", BreathStyle::Wind),
    ("f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0105", "Natural", BreathStyle::Natural),
];

/// The default sound of In and Out.
pub const BUNDLED_AIR_UUID: &str = "f0c2e8a1-3a72-4d4f-9c8b-1b0e5d8c0101";

/// A bundled breath sound's style, by uuid; `None` for any other uuid.
#[must_use]
pub fn breath_style(uuid: &str) -> Option<BreathStyle> {
    BUNDLED_BREATH_SOUNDS.iter().find(|(u, ..)| *u == uuid).map(|(.., style)| *style)
}

/// A bundled bell's file name, by uuid; `None` for any other uuid.
pub fn bundled_bell_file(uuid: &str) -> Option<&'static str> {
    BUNDLED_BELL_SOUNDS.iter().find(|(u, ..)| *u == uuid).map(|(.., file)| *file)
}

// ── Default-label UUIDs ───────────────────────────────────────────
// Stable UUIDs for the seeded default labels. The seed runs once on
// first open (gated by `LABELS_SEEDED_KEY`) and never again — a
// renamed default still resolves through the UUID, and a *deleted*
// default stays deleted instead of resurrecting from the next open.

pub const DEFAULT_TIMER_LABEL_UUID: &str = "e2d5a4b8-7c91-4e3f-a826-d40f1c5b9001";
pub const DEFAULT_BREATHING_LABEL_UUID: &str = "e2d5a4b8-7c91-4e3f-a826-d40f1c5b9002";
pub const DEFAULT_GUIDED_LABEL_UUID: &str = "e2d5a4b8-7c91-4e3f-a826-d40f1c5b9003";

/// The default labels: (uuid, name).
/// Append-only on UUID; the user can rename or delete the row from
/// the chooser like any other label.
pub const DEFAULT_LABELS: &[(&str, &str)] = &[
    (DEFAULT_TIMER_LABEL_UUID, "Meditation"),
    (DEFAULT_BREATHING_LABEL_UUID, "Box-Breathing"),
    (DEFAULT_GUIDED_LABEL_UUID, "Guided Meditation"),
];

// ── One-shot seed-flag setting keys ───────────────────────────────
// Stored in the `settings` table. Set to "1" after the first
// successful seed; subsequent `open()` calls early-return from the
// seed function. Without these, a deleted seed row would resurrect
// on the next open (and re-emit an `*_insert` event that overrides
// the user's delete on every synced peer).

pub const LABELS_SEEDED_KEY: &str = "default_labels_seeded";
pub const BELLS_SEEDED_KEY: &str = "bundled_bell_sounds_seeded";
pub const BREATH_SOUNDS_SEEDED_KEY: &str = "bundled_breath_sounds_seeded";
pub const PRESETS_SEEDED_KEY: &str = "default_presets_seeded";
pub const VIBRATION_PATTERNS_SEEDED_KEY: &str = "bundled_vibration_patterns_seeded";

// ── Bundled vibration patterns ────────────────────────────────────
// Stable hardcoded UUIDs in their own family (separate from the
// bell-sounds family for visual disambiguation in DB inspection) so
// that peers seeded independently end up with the same row identity
// per pattern and don't accumulate duplicates after sync.

pub const BUNDLED_PATTERN_PULSE_UUID: &str = "7e9c4d2f-5a8b-4f1d-9e3c-2d6f7a8b0001";
pub const BUNDLED_PATTERN_HEARTBEAT_UUID: &str = "7e9c4d2f-5a8b-4f1d-9e3c-2d6f7a8b0002";
pub const BUNDLED_PATTERN_WAVE_UUID: &str = "7e9c4d2f-5a8b-4f1d-9e3c-2d6f7a8b0003";
pub const BUNDLED_PATTERN_RIPPLE_UUID: &str = "7e9c4d2f-5a8b-4f1d-9e3c-2d6f7a8b0004";
pub const BUNDLED_PATTERN_PYRAMID_UUID: &str = "7e9c4d2f-5a8b-4f1d-9e3c-2d6f7a8b0005";

/// Seed list: (uuid, name, duration_ms, intensities, chart_kind).
/// Pulse/Heartbeat/Wave/Ripple are line patterns; Pyramid ships in
/// bar mode to demo the abrupt-step variant out of the box.
pub const BUNDLED_VIBRATION_PATTERNS: &[(&str, &str, u32, &[f32], ChartKind)] = &[
    (
        BUNDLED_PATTERN_PULSE_UUID,
        "Pulse",
        400,
        &[0.0, 1.0, 0.0],
        ChartKind::Line,
    ),
    (
        BUNDLED_PATTERN_HEARTBEAT_UUID,
        "Heartbeat",
        1500,
        &[0.0, 0.6, 0.0, 0.0, 1.0, 0.0],
        ChartKind::Line,
    ),
    (
        BUNDLED_PATTERN_WAVE_UUID,
        "Wave",
        2000,
        &[0.0, 0.4, 0.7, 1.0, 0.7, 0.4, 0.0],
        ChartKind::Line,
    ),
    (
        BUNDLED_PATTERN_RIPPLE_UUID,
        "Ripple",
        2500,
        &[1.0, 0.7, 0.5, 0.3, 0.15, 0.0],
        ChartKind::Line,
    ),
    (
        BUNDLED_PATTERN_PYRAMID_UUID,
        "Pyramid",
        3000,
        &[0.2, 0.5, 1.0, 0.5, 0.2],
        ChartKind::Bar,
    ),
];

// ── Default-preset UUIDs ──────────────────────────────────────────
// Stable UUIDs for the three seeded default presets. Bundled rows
// have no special property at the schema level — they're regular
// presets that the user can rename, restar, or delete just like
// their own. The UUIDs let the one-shot seed know "we already did
// this" without scanning by name.

pub const DEFAULT_SITTING_PRESET_UUID: &str = "b9e1c5a4-2d3f-4d8b-9c70-7a0e1d2c3001";
pub const DEFAULT_BOX_BREATH_4444_UUID: &str = "b9e1c5a4-2d3f-4d8b-9c70-7a0e1d2c3002";
pub const DEFAULT_BOX_BREATH_4780_UUID: &str = "b9e1c5a4-2d3f-4d8b-9c70-7a0e1d2c3003";

/// Seed list: (uuid, name, mode, config). The `PresetConfig` values
/// hold owned `String`s so this is a fn, not a `const`. Called once
/// per fresh DB by `seed_default_presets`; the gated one-shot keeps
/// re-opens from doing the work again.
///
/// Sitting is a 15-minute Timer with starting + end bells on the
/// default sound, prep-time off. The two Box-Breath presets share
/// everything except their phase timing (4-4-4-4 vs 4-7-8-0). All
/// three ship starred so the home-screen chip list isn't empty on
/// first launch.
pub fn default_presets() -> [(&'static str, &'static str, SessionMode, PresetConfig); 3] {
    let default_starting_bell_off = || PresetStartingBell {
        enabled: false,
        sound_uuid: BUNDLED_BOWL_UUID.into(),
        prep_time_enabled: false,
        prep_time_secs: 5,
        signal_mode: crate::bells::SignalMode::Sound,
        vibration_pattern_uuid: BUNDLED_PATTERN_PULSE_UUID.into(),
        volume: Default::default(),
    };
    let end_bell = || PresetEndBell {
        enabled: true,
        sound_uuid: BUNDLED_BELL_UUID.into(),
        signal_mode: crate::bells::SignalMode::Sound,
        vibration_pattern_uuid: BUNDLED_PATTERN_PULSE_UUID.into(),
        volume: Default::default(),
    };
    let sitting = PresetConfig {
        label: PresetLabel {
            enabled: true,
            uuid: Some(crate::db::LabelUuid::new(DEFAULT_TIMER_LABEL_UUID)),
        },
        starting_bell: PresetStartingBell { enabled: true, ..default_starting_bell_off() },
        interval_bells: PresetIntervalBells::default(),
        end_bell: end_bell(),
        timing: PresetTiming::Timer { stopwatch: false, duration_secs: 15 * 60 },
        cues_signal_mode: crate::bells::SignalMode::Both,
        keep_screen_awake: false,
        auto_finish: false,
        do_not_disturb: false,
        box_breath_cues: PresetBoxBreathCues::default(),
    };
    let box_4444 = PresetConfig {
        label: PresetLabel {
            enabled: true,
            uuid: Some(crate::db::LabelUuid::new(DEFAULT_BREATHING_LABEL_UUID)),
        },
        starting_bell: default_starting_bell_off(),
        interval_bells: PresetIntervalBells::default(),
        end_bell: end_bell(),
        timing: PresetTiming::BoxBreath {
            stopwatch: false,
            inhale_secs: 4,
            hold_full_secs: 4,
            exhale_secs: 4,
            hold_empty_secs: 4,
            duration_secs: 10 * 60,
        },
        cues_signal_mode: crate::bells::SignalMode::Both,
        keep_screen_awake: false,
        auto_finish: false,
        do_not_disturb: false,
        box_breath_cues: PresetBoxBreathCues::default(),
    };
    let box_4780 = PresetConfig {
        timing: PresetTiming::BoxBreath {
            stopwatch: false,
            inhale_secs: 4,
            hold_full_secs: 7,
            exhale_secs: 8,
            hold_empty_secs: 0,
            duration_secs: 10 * 60,
        },
        ..box_4444.clone()
    };
    [
        (DEFAULT_SITTING_PRESET_UUID, "Sitting", SessionMode::Timer, sitting),
        (DEFAULT_BOX_BREATH_4444_UUID, "Box Breath 4-4-4-4", SessionMode::BoxBreath, box_4444),
        (DEFAULT_BOX_BREATH_4780_UUID, "Box Breath 4-7-8-0", SessionMode::BoxBreath, box_4780),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every bundled row has its own uuid, across all bundled tables.
    #[test]
    fn every_bundled_uuid_is_distinct() {
        let mut uuids: Vec<&str> = BUNDLED_BELL_SOUNDS.iter().map(|r| r.0)
            .chain(BUNDLED_VIBRATION_PATTERNS.iter().map(|r| r.0))
            .chain(DEFAULT_LABELS.iter().map(|r| r.0))
            .chain(default_presets().iter().map(|r| r.0))
            .collect();
        let rows = uuids.len();
        uuids.sort_unstable();
        uuids.dedup();
        assert_eq!(uuids.len(), rows, "a bundled uuid is used twice");
    }

    /// Each vibration-pattern intensities array is non-empty and
    /// duration is positive — the encoder in `meditate_core::vibration`
    /// returns an empty envelope on either condition, which would mean
    /// a "play this pattern" call silently does nothing.
    #[test]
    fn bundled_vibration_patterns_have_non_empty_envelopes() {
        for &(uuid, name, duration_ms, intensities, _) in BUNDLED_VIBRATION_PATTERNS {
            assert!(
                !intensities.is_empty(),
                "{name} ({uuid}) has empty intensities"
            );
            assert!(duration_ms > 0, "{name} ({uuid}) has zero duration");
        }
    }
}
