//! Vibration through `MeditateHaptics`: a bell's or a preview's
//! `build_master_envelope` `(amplitude, duration_ms)` sequence, and
//! `cancel` for a preview's Stop or a supersede.

#![cfg(target_os = "android")]

use android_activity::AndroidApp;
use std::sync::OnceLock;

use crate::jni_call::{call, Arg};
use crate::kotlin;

/// Device-constant amplitude-control flag, cached on first
/// successful query. `false` ⇒ the vibrator can't grade
/// amplitude: the platform snaps every non-zero amplitude to 100%,
/// so the editor hides the Bar/Line toggle and rounds edited points
/// to on/off (a stored pattern loads unchanged).
static AMP_CONTROL: OnceLock<bool> = OnceLock::new();

/// Play a vibration waveform. `segments` is the
/// `(amplitude 0.0..=1.0, duration_ms)` envelope
/// `meditate_core::vibration::build_master_envelope` produces.
/// Mapped to Android's `createWaveform(long[] timings, int[]
/// amplitudes, -1)`: durations clamped ≥1 ms (0-length
/// segments are rejected by the platform), amplitude →
/// 0 (off) or 1..=255. False when the phone didn't buzz: nothing to
/// play, no vibrator, or the call failed (logged). `as_media`: as a
/// media vibration, else as an alarm.
pub fn vibrate_waveform(app: &AndroidApp, segments: &[(f64, u32)], as_media: bool) -> bool {
    if segments.is_empty() {
        return false;
    }
    let timings: Vec<i64> = segments.iter().map(|(_, ms)| i64::from((*ms).max(1))).collect();
    let amplitudes: Vec<i32> = segments
        .iter()
        .map(|(a, _)| if *a <= 0.0 { 0 } else { ((a * 255.0).round() as i32).clamp(1, 255) })
        .collect();
    call(app, &kotlin::VIBRATE_WAVEFORM, &[Arg::Ctx, Arg::Longs(&timings), Arg::Ints(&amplitudes), Arg::Bool(as_media)]).unwrap_or(false)
}

/// Whether the vibrator can render graded amplitude, asked once and
/// kept (device-constant). On a failure: `true` without keeping it,
/// so the next open asks again rather than pinning a bogus `false`.
pub fn has_amplitude_control(app: &AndroidApp) -> bool {
    if let Some(v) = AMP_CONTROL.get() {
        return *v;
    }
    let Some(v) = call(app, &kotlin::HAS_AMPLITUDE_CONTROL, &[Arg::Ctx]) else { return true };
    let _ = AMP_CONTROL.set(v);
    v
}

/// Stop any in-flight vibration (preview Stop / supersede).
pub fn cancel(app: &AndroidApp) {
    call::<()>(app, &kotlin::HAPTICS_CANCEL, &[Arg::Ctx]);
}
