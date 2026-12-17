//! Pure vibration-pattern math: quantisation, run-length encoding,
//! envelope sampling, chunking, and structural equality. All the
//! D-Bus / feedbackd transport stays in the shell that drives a
//! real motor (the GTK shell's `vibration::PatternPlayback`, the
//! Android shell's `haptics`).
//!
//! The math here works on a pattern's length, points and shape, so
//! every shell shares one implementation.

use crate::db::VibrationPattern;

/// A pattern's length, points and how they join: what playback and
/// Save need, from a stored pattern (`VibrationPattern::shape`) or an
/// editor as it stands.
#[derive(Debug, Clone, Copy)]
pub struct Shape<'a> {
    pub duration_ms: u32,
    pub intensities: &'a [f32],
    pub chart_kind: ChartKind,
}

impl Shape<'_> {
    /// No points or no length: nothing buzzes (the empty envelope). The
    /// previews say so instead of showing Stop (#556).
    pub fn plays_nothing(&self) -> bool {
        self.intensities.is_empty() || self.duration_ms == 0
    }
}

/// How playback interpolates between adjacent envelope samples.
/// Persisted as a string in the `vibration_patterns.chart_kind`
/// column via `as_db_str`/`from_db_str`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChartKind {
    /// Linear interpolation between adjacent samples — produces a
    /// continuous, smoothly-ramping intensity curve.
    Line,
    /// Sample-and-hold — each sample's value is held for its segment
    /// length, producing abrupt step transitions at sample boundaries.
    Bar,
}

impl ChartKind {
    pub fn as_db_str(self) -> &'static str {
        match self {
            ChartKind::Line => "line",
            ChartKind::Bar  => "bar",
        }
    }
    pub fn from_db_str(s: &str) -> Option<Self> {
        match s {
            "line" => Some(ChartKind::Line),
            "bar"  => Some(ChartKind::Bar),
            _      => None,
        }
    }
}

/// feedbackd's `Vibrate` accepts up to 10 (amplitude, duration_ms)
/// tuples per call (silent truncation past `MAX_ITEMS = 10` in
/// `fbd-haptic-manager.c`). Patterns longer than that are split
/// into chained calls; this is the per-call ceiling.
const MAX_SEGMENTS_PER_CHUNK: u32 = 10;

/// Adjacent chunks overlap by the fewest last segments that last this
/// long (at least one). They replay what the next chunk starts on, so
/// the supersede lands on matching amplitudes, and a late timer (a busy
/// main loop at a session's end bell) has this much in hand.
const CHUNK_OVERLAP_MS: u32 = 200;

/// A Line pattern plays its line's exact value in pieces of this
/// length. Measured on the Librem 5 (2026-12-17): its motor smooths
/// anything shorter itself, 20 ms is no smoother, 100 ms shows steps.
const LINE_TICK_MS: u32 = 40;

/// A Bar's amplitude on the editor's 10 % grid, so a bar plays the
/// strength the editor shows.
///
/// The `+ 1e-6` bias snaps values that are *just barely* below a
/// boundary up to the nearest decile. f32 inputs like 0.9499999
/// (the f32 closest to a 0.95 literal) would otherwise round to 9
/// rather than the intended 10. The 1e-6 bias resolves the half-
/// case in favour of rounding away from zero, matching the
/// editor's snap behaviour and giving deterministic RLE output.
fn quantise_amplitude(v: f32) -> f64 {
    // f64 division gives clean values (0.5, 1.0, …), not f32
    // residuals like 0.5000000074.
    f64::from(decile(v)) / 10.0
}

/// `v` clamped to [0, 1] as a whole number of tenths (the bias above).
fn decile(v: f32) -> i32 {
    let scaled = f64::from(v.clamp(0.0, 1.0)) * 10.0 + 1e-6;
    (scaled.round() as i32).clamp(0, 10)
}

/// Run-length-encode a sequence of (amplitude, duration_ms) ticks
/// into one segment per consecutive same-amplitude run. Durations
/// sum, amplitudes are kept (they're already equal across a run).
fn rle_consecutive(ticks: impl IntoIterator<Item = (f64, u32)>) -> Vec<(f64, u32)> {
    let mut out: Vec<(f64, u32)> = Vec::new();
    for (amp, dur) in ticks {
        match out.last_mut() {
            Some(last) if (last.0 - amp).abs() < 1e-9 => {
                last.1 += dur;
            }
            _ => out.push((amp, dur)),
        }
    }
    out
}

/// How a strength reaches a phone's motor. Picked per device; nothing
/// stored or synced.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MotorProfile {
    /// The strength as drawn.
    Plain,
    /// The Librem 5's motor does not turn below about 28 % (measured
    /// 2026-12-17), so every strength above zero is laid on 28-100 %.
    Librem5,
}

impl MotorProfile {
    /// The profile for the machine name the kernel reports
    /// (`/sys/devices/soc0/machine`, with its newline).
    pub fn for_machine(name: &str) -> Self {
        if name.trim().starts_with("Purism Librem 5") { MotorProfile::Librem5 } else { MotorProfile::Plain }
    }

    /// `v` (0..=1) as the motor gets it.
    fn lift(self, v: f64) -> f64 {
        match self {
            MotorProfile::Librem5 if v > 0.0 => 0.28 + 0.72 * v,
            _ => v,
        }
    }
}

/// Build the (amplitude, duration_ms) sequence we'll ship through
/// feedbackd. Both shape modes:
///
/// 1. Bar: each bar on the 10 % grid. Line: the line's exact value
///    in the middle of every 40 ms piece.
/// 2. Run-length encode equal neighbours into one segment, so a held
///    strength is one segment however long it lasts.
///
/// Segment durations sum to `duration_ms` exactly.
/// Returns an empty vec for empty / zero-duration inputs.
pub fn build_master_envelope(shape: Shape, profile: MotorProfile) -> Vec<(f64, u32)> {
    if shape.plays_nothing() {
        return Vec::new();
    }
    let Shape { duration_ms, intensities, chart_kind } = shape;
    let n_in = intensities.len();

    let mut master = match chart_kind {
        ChartKind::Bar => {
            let n = n_in as u32;
            let base = duration_ms / n;
            let remainder = duration_ms - base * n;
            let ticks = (0..n as usize).map(|i| {
                let amp = quantise_amplitude(intensities[i]);
                let dur = if i == n as usize - 1 { base + remainder } else { base };
                (amp, dur)
            });
            rle_consecutive(ticks)
        }
        ChartKind::Line => {
            // Pieces of 39-40 ms that add up exactly, each playing the
            // line at its own middle.
            let n = ((duration_ms + LINE_TICK_MS / 2) / LINE_TICK_MS).max(1);
            let edge = |i: u32| ((u64::from(duration_ms) * u64::from(i) + u64::from(n / 2)) / u64::from(n)) as u32;
            let last = (n_in - 1).max(1) as f64;
            let ticks = (0..n).map(|i| {
                let (a, b) = (edge(i), edge(i + 1));
                let xf = f64::from(a + b) / 2.0 / f64::from(duration_ms) * last;
                let v = lerp_at(intensities, xf as f32);
                // Off where a bar would round to 0 %.
                (if decile(v) == 0 { 0.0 } else { f64::from(v.clamp(0.0, 1.0)) }, b - a)
            });
            rle_consecutive(ticks)
        }
    };
    for segment in &mut master {
        segment.0 = profile.lift(segment.0);
    }
    master
}

/// Slice `master` into chunks of at most `MAX_SEGMENTS_PER_CHUNK`
/// segments each, adjacent chunks sharing the last `CHUNK_OVERLAP_MS`
/// of segments, each with the master time (ms) it
/// starts at. Returns one chunk for masters that already fit in a
/// single Vibrate call.
pub fn split_into_chunks(master: &[(f64, u32)]) -> Vec<(u32, Vec<(f64, u32)>)> {
    let chunk_len = MAX_SEGMENTS_PER_CHUNK as usize;
    let mut out = Vec::new();
    let (mut start, mut offset_ms) = (0usize, 0u32);
    while start < master.len() {
        let end = (start + chunk_len).min(master.len());
        out.push((offset_ms, master[start..end].to_vec()));
        if end == master.len() {
            break;
        }
        let mut next = end - 1;
        let mut held = master[next].1;
        while held < CHUNK_OVERLAP_MS && next > start + 1 {
            next -= 1;
            held += master[next].1;
        }
        offset_ms += master[start..next].iter().map(|(_, d)| d).sum::<u32>();
        start = next;
    }
    out
}

/// The value at fractional index `xf` of non-empty `values`, linearly
/// between its two neighbours (Line playback and the Points resample).
fn lerp_at(values: &[f32], xf: f32) -> f32 {
    let lo = (xf.floor() as usize).min(values.len() - 1);
    let hi = (lo + 1).min(values.len() - 1);
    let frac = xf - lo as f32;
    values[lo] * (1.0 - frac) + values[hi] * frac
}

/// Structural equality on the user-meaningful fields of
/// `VibrationPattern`: same name, duration, chart kind, and points
/// within 1e-6 (the editor resamples them). UUID and timestamps are
/// skipped. A save equivalent to the stored pattern writes nothing.
pub fn patterns_equivalent(a: &VibrationPattern, b: &VibrationPattern) -> bool {
    a.name == b.name
        && a.duration_ms == b.duration_ms
        && a.chart_kind == b.chart_kind
        && a.intensities.len() == b.intensities.len()
        && a.intensities
            .iter()
            .zip(b.intensities.iter())
            .all(|(x, y)| (x - y).abs() < 1e-6)
}

// ── Vibration-editor invariants ──────────────────────────────────────

/// Default number of control points for a fresh pattern.
pub const EDITOR_DEFAULT_POINTS: usize = 7;
/// Default pattern duration in seconds.
pub const EDITOR_DEFAULT_DURATION_S: f64 = 2.0;
/// Lower bound on control-point count (UI clamp).
pub const EDITOR_POINTS_MIN: u32 = 3;
/// Upper bound on control-point count regardless of duration.
pub(crate) const EDITOR_POINTS_MAX: u32 = 24;
/// Minimum spacing between authored control points, in
/// milliseconds. Below this the LRA can't render the steps as
/// distinct, and feedbackd's chunking math (200 ms overlap, 10
/// segments per chunk) starts to wobble. The Points spinner's
/// upper bound is recomputed on every Duration change to enforce
/// it: `max_points = min(POINTS_MAX, floor(D_secs * 10))`.
pub(crate) const EDITOR_MIN_POINT_SPACING_MS: u32 = 100;
/// Shortest and longest pattern the editors offer.
pub const EDITOR_DURATION_MIN_MS: u32 = 500;
pub const EDITOR_DURATION_MAX_MS: u32 = 10_000;
/// The editors' step for a length.
pub const EDITOR_DURATION_STEP_MS: u32 = 100;
/// A length in seconds as both editors store it: on the 0.1 s step
/// the field shows. The limits are the fields' own; a stored length
/// outside them (bundled Pulse, an import) is kept.
pub fn duration_ms(seconds: f64) -> u32 {
    let step = f64::from(EDITOR_DURATION_STEP_MS);
    ((seconds * 1000.0 / step).round() * step) as u32
}

/// What an editor opens a stored pattern with.
#[derive(Debug, Clone, PartialEq)]
pub struct EditorStart {
    pub duration_ms: u32,
    /// The Duration field's limits, reaching a stored length outside
    /// the editor's own.
    pub min_ms: u32,
    pub max_ms: u32,
    pub intensities: Vec<f32>,
    /// The Points field's limits, reaching stored points outside the
    /// editor's own (#497).
    pub points_min: u32,
    pub points_max: u32,
}

/// The Points field's limits at a length, once the user changes the
/// length or the points.
pub fn points_limits(duration_ms: u32) -> (u32, u32) {
    (EDITOR_POINTS_MIN, max_points_for_duration_s(f64::from(duration_ms) / 1000.0))
}

/// A stored pattern's length and points as an editor opens them: the
/// length on the 0.1 s step (at least one), the fields' limits widened
/// to reach the stored length and points, which are kept (#497; a sync
/// or an import can bring any of these). The editor's own limits apply
/// again once the user changes the length or the points.
pub fn editor_start(duration_ms: u32, intensities: &[f32]) -> EditorStart {
    // At least one step: a synced 30 ms must not open as a silent 0 s.
    let duration_ms = self::duration_ms(f64::from(duration_ms) / 1000.0).max(EDITOR_DURATION_STEP_MS);
    let (points_min, points_max) = points_limits(duration_ms);
    // No points at all (a damaged row): the fewest, so there is something to drag.
    let intensities = if intensities.is_empty() { resample_envelope(&[], EDITOR_POINTS_MIN as usize) } else { intensities.to_vec() };
    let n = intensities.len() as u32;
    EditorStart {
        duration_ms,
        min_ms: EDITOR_DURATION_MIN_MS.min(duration_ms),
        max_ms: EDITOR_DURATION_MAX_MS.max(duration_ms),
        intensities,
        points_min: points_min.min(n),
        points_max: points_max.max(n),
    }
}

/// What an editor opens a new pattern with.
pub fn editor_start_new() -> EditorStart {
    editor_start(duration_ms(EDITOR_DEFAULT_DURATION_S), &[0.5; EDITOR_DEFAULT_POINTS])
}

/// Max number of control points allowed at a given duration,
/// respecting both the absolute POINTS_MAX cap and the
/// MIN_POINT_SPACING_MS floor. Returns at least `EDITOR_POINTS_MIN`
/// so very short patterns still have something to author.
pub fn max_points_for_duration_s(duration_s: f64) -> u32 {
    let by_spacing =
        (duration_s * 1000.0 / f64::from(EDITOR_MIN_POINT_SPACING_MS)).floor() as u32;
    EDITOR_POINTS_MAX.min(by_spacing).max(EDITOR_POINTS_MIN)
}

/// Project `old` (an N-sample envelope) onto a new equally-spaced
/// grid of `new_n` samples by linear interpolation. Preserves the
/// curve shape across Points-spinner changes. Returns a fresh Vec.
pub fn resample_envelope(old: &[f32], new_n: usize) -> Vec<f32> {
    if new_n == 0 {
        return Vec::new();
    }
    let old_n = old.len();
    if old_n == 0 {
        return vec![0.5; new_n];
    }
    if old_n == 1 {
        return vec![old[0]; new_n];
    }
    if new_n == old_n {
        return old.to_vec();
    }
    let mut out = Vec::with_capacity(new_n);
    for i in 0..new_n {
        out.push(lerp_at(old, point_x_fraction(i, new_n) as f32 * (old_n - 1) as f32));
    }
    out
}

/// One pre-laid-out x-axis label for the editor chart. Caller
/// passes its native cairo / canvas extents; this struct is the
/// shell-agnostic input to `select_xlabel_indices`.
#[derive(Debug, Clone, Copy)]
pub struct XLabelLayout {
    /// Left x-position of the label box, in chart-coordinates.
    pub lx: f64,
    /// Label width, in chart-coordinates.
    pub lw: f64,
}

/// Greedy left-to-right "minimum gap" interior-label selection.
/// Always includes the first and last layout (provided
/// `layouts.len() >= 2`); interior layouts are kept only if they
/// fit without overlapping either the running last-drawn label
/// (left side) or the final anchor (right side), with `min_gap`
/// breathing room on both sides.
///
/// Returns the indices to render, in left-to-right order. Pure —
/// no cairo, no glib, no widget refs.
pub fn select_xlabel_indices(layouts: &[XLabelLayout], min_gap: f64) -> Vec<usize> {
    let n = layouts.len();
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![0];
    }
    let last = &layouts[n - 1];
    let mut selected = Vec::with_capacity(n);
    selected.push(0);
    let mut last_right = layouts[0].lx + layouts[0].lw;
    for (i, li) in layouts.iter().enumerate().take(n - 1).skip(1) {
        if li.lx <= last_right + min_gap {
            continue;
        }
        if li.lx + li.lw + min_gap > last.lx {
            continue;
        }
        selected.push(i);
        last_right = li.lx + li.lw;
    }
    if last.lx > last_right + min_gap {
        selected.push(n - 1);
    }
    selected
}

// ── Editor chart geometry (shell-agnostic, decisions in core) ────────

/// Touch/click pick radius (chart px) for grabbing a control-point
/// handle, in both editors.
pub const EDITOR_HIT_RADIUS_PX: f64 = 28.0;

/// X fraction (0..=1) of control point `i` of `n`, equally
/// spaced. `n <= 1` → 0.0 (a lone point sits at the left edge).
pub fn point_x_fraction(i: usize, n: usize) -> f64 {
    if n <= 1 {
        0.0
    } else {
        i as f64 / (n - 1) as f64
    }
}

/// Index of the control point nearest `(px, py)` within
/// `hit_radius`, for a chart of size `chart_w` × `chart_h` where
/// point `i` sits at `x = point_x_fraction(i,n)*chart_w`,
/// `y = (1 - intensity)*chart_h`: both editors' 2-D nearest-handle
/// pick. `None` when the list is
/// empty or nothing is in range.
pub fn nearest_point(
    intensities: &[f32],
    px: f64,
    py: f64,
    chart_w: f64,
    chart_h: f64,
    hit_radius: f64,
) -> Option<usize> {
    let n = intensities.len();
    if n == 0 {
        return None;
    }
    let mut best_i = 0usize;
    let mut best = f64::MAX;
    for (i, &v) in intensities.iter().enumerate() {
        let hx = point_x_fraction(i, n) * chart_w;
        let hy = (1.0 - f64::from(v)) * chart_h;
        let d = ((hx - px).powi(2) + (hy - py).powi(2)).sqrt();
        if d < best {
            best = d;
            best_i = i;
        }
    }
    if best < hit_radius {
        Some(best_i)
    } else {
        None
    }
}

/// Snap an intensity to the 10 % grid and clamp to `[0, 1]`: the
/// grid Bar plays on, so authored == rendered.
pub fn snap_intensity(raw: f32) -> f32 {
    decile(raw) as f32 / 10.0
}

/// Intensity for a pointer at vertical position `y` in a chart of
/// height `chart_h` (absolute mapping: `y = 0` top → 1.0,
/// `y = chart_h` bottom → 0.0), snapped + clamped. The Slint
/// shell uses this absolute form (`TouchArea.moved` gives
/// absolute coords); GTK's delta form lands on the same grid via
/// `snap_intensity`. `chart_h <= 0` → 0.0 (degenerate layout).
pub fn intensity_from_y(y: f64, chart_h: f64) -> f32 {
    if chart_h <= 0.0 {
        return 0.0;
    }
    snap_intensity((1.0 - (y / chart_h)) as f32)
}

// ── Graceful degradation for no-amplitude-control vibrators ──────────

/// Collapse an authored intensity to ON/OFF. On a vibrator with
/// no amplitude control the platform can only do 0% or 100%, so
/// those devices edit binary patterns: a control point at or
/// above the mid-line is ON (1.0), below it is OFF (0.0). Decision
/// lives here (core) so the rule is one place + testable; the
/// Android shell applies it when the device reports no amplitude
/// control.
pub fn binarize(v: f32) -> f32 {
    if v >= 0.5 {
        1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::ChartKind;

    // PreviewToggle behaviour tests live in `crate::preview::tests`
    // alongside the type itself; vibration's test surface focuses
    // on the math below.

    fn pattern(
        duration_ms: u32,
        intensities: Vec<f32>,
        chart_kind: ChartKind,
    ) -> VibrationPattern {
        VibrationPattern {
            id: 0,
            uuid: crate::db::VibrationPatternUuid::new(""),
            name: String::new(),
            duration_ms,
            intensities,
            chart_kind,
            is_bundled: false,
            created_iso: String::new(),
            updated_iso: String::new(),
        }
    }

    // ── build_master_envelope: empty / zero-duration ────────────────────

    /// A shape plays nothing exactly when its envelope is empty.
    #[test]
    fn a_shape_without_points_or_length_plays_nothing() {
        for (duration_ms, intensities, kind, nothing) in [
            (1000, &[][..], ChartKind::Line, true),
            (0, &[0.5][..], ChartKind::Bar, true),
            (1000, &[0.0][..], ChartKind::Bar, false),
            (1000, &[0.2, 0.8][..], ChartKind::Line, false),
        ] {
            let shape = Shape { duration_ms, intensities, chart_kind: kind };
            assert_eq!(shape.plays_nothing(), nothing, "{shape:?}");
            assert_eq!(build_master_envelope(shape, MotorProfile::Plain).is_empty(), nothing, "{shape:?}");
        }
    }

    #[test]
    fn master_envelope_empty_for_empty_intensities() {
        let p = pattern(1000, vec![], ChartKind::Line);
        assert!(build_master_envelope(p.shape(), MotorProfile::Plain).is_empty());
    }

    #[test]
    fn master_envelope_empty_for_zero_duration() {
        let p = pattern(0, vec![0.5, 1.0], ChartKind::Line);
        assert!(build_master_envelope(p.shape(), MotorProfile::Plain).is_empty());
    }

    // ── build_master_envelope: Bar mode + RLE ────────────────────────────

    #[test]
    fn master_envelope_bar_emits_one_segment_per_distinct_amplitude_run() {
        // 5 bars × 200 ms each. Adjacent same-amp runs collapse via
        // RLE: [0.5, 0.5, 0.5, 1.0, 1.0] → [(0.5, 600), (1.0, 400)].
        let p = pattern(1000, vec![0.5, 0.5, 0.5, 1.0, 1.0], ChartKind::Bar);
        let m = build_master_envelope(p.shape(), MotorProfile::Plain);
        assert_eq!(m, vec![(0.5, 600), (1.0, 400)]);
    }

    #[test]
    fn master_envelope_bar_distinct_amplitudes_keep_their_segments() {
        // 1003 ms / 5 distinct bars = 200 base + 3 ms on the last.
        let p = pattern(1003, vec![0.2, 0.5, 1.0, 0.5, 0.2], ChartKind::Bar);
        let m = build_master_envelope(p.shape(), MotorProfile::Plain);
        assert_eq!(m.len(), 5);
        for s in &m[..4] { assert_eq!(s.1, 200); }
        assert_eq!(m[4].1, 203);
        let total: u32 = m.iter().map(|s| s.1).sum();
        assert_eq!(total, 1003);
    }

    #[test]
    fn master_envelope_bar_quantises_amplitudes_to_10_percent() {
        // 0.05 rounds to 0.1, 0.04 to 0.0, 0.95 to 1.0. Editor will
        // snap to 10% in practice but the runtime guarantees it too.
        let p = pattern(400, vec![0.04, 0.05, 0.95, 0.96], ChartKind::Bar);
        let m = build_master_envelope(p.shape(), MotorProfile::Plain);
        let amps: Vec<f64> = m.iter().map(|s| (s.0 * 10.0).round() / 10.0).collect();
        // 0.04 → 0.0, 0.05 → 0.1, 0.95 → 1.0, 0.96 → 1.0 → 1.0+1.0 RLE-merge.
        assert_eq!(amps, vec![0.0, 0.1, 1.0]);
    }

    // ── build_master_envelope: Line mode + RLE ───────────────────────────

    #[test]
    fn master_envelope_line_constant_intensity_collapses_to_one_segment() {
        // Constant 0.5 for 5 s → after RLE this is a single segment
        // (0.5, 5000). Major win for "buzz steady" patterns.
        let p = pattern(5000, vec![0.5; 7], ChartKind::Line);
        let m = build_master_envelope(p.shape(), MotorProfile::Plain);
        assert_eq!(m.len(), 1);
        assert!((m[0].0 - 0.5).abs() < 1e-9);
        assert_eq!(m[0].1, 5000);
    }

    /// A slow rise plays the line's own value in the middle of every
    /// 40 ms piece, not the 10 % grid (measured on the Librem 5: 40 ms
    /// is as smooth as its motor goes).
    #[test]
    fn a_line_plays_its_exact_value_every_40_ms() {
        let p = pattern(10_000, vec![0.3, 1.0], ChartKind::Line);
        let m = build_master_envelope(p.shape(), MotorProfile::Plain);
        assert_eq!(m.len(), 250);
        assert!(m.iter().all(|s| s.1 == 40), "{m:?}");
        for (i, want) in [(0, 0.3014), (1, 0.3042), (100, 0.5814), (249, 0.9986)] {
            assert!((m[i].0 - want).abs() < 1e-5, "piece {i}: {} not {want}", m[i].0);
        }
    }

    #[test]
    fn master_envelope_line_user_example_ramp_then_hold() {
        // The user's mental model: 0% → 100% over 1 s, then 50% held
        // for 2 s. Total 3 s. Three control points: [0.0, 1.0, 0.5].
        // Wait — that wouldn't give a clean ramp-then-hold. Use the
        // exact shape via a denser control-point set instead.
        //
        // Actually the cleanest way to author it is to set the second
        // control point at t = 1/3 of duration with intensity 1.0 and
        // a third at intensity 0.5, but linear interp between (1.0)
        // and (0.5) at t = 1/3..1.0 doesn't hold flat. So this test
        // covers the encoder's contract, not the literal authoring.
        //
        // For the encoder: a master envelope where the value is 0.5
        // for ⅔ of the duration should RLE-collapse that ⅔ into a
        // single long segment.
        let p = pattern(3000, vec![0.5; 7], ChartKind::Line);
        let m = build_master_envelope(p.shape(), MotorProfile::Plain);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].1, 3000);
    }

    /// 950 ms is 24 pieces of 39 or 40 ms that add up exactly.
    #[test]
    fn a_line_keeps_its_exact_length() {
        let p = pattern(950, vec![0.0, 1.0], ChartKind::Line);
        let m = build_master_envelope(p.shape(), MotorProfile::Plain);
        assert_eq!(m.len(), 24);
        assert!(m.iter().all(|s| (39..=40).contains(&s.1)), "{m:?}");
        assert_eq!(m.iter().map(|s| s.1).sum::<u32>(), 950);
    }

    /// On the Librem 5 a 10 % bar plays at 35.2 %, zero stays off, and a
    /// strength past 100 % from an import never plays above 100 %.
    #[test]
    fn the_librem_lifts_every_strength_above_zero() {
        let p = pattern(900, vec![0.1, 0.0, 1.0], ChartKind::Bar);
        let m = build_master_envelope(p.shape(), MotorProfile::Librem5);
        assert_eq!(m.len(), 3);
        for (s, (amp, ms)) in m.iter().zip([(0.352, 300), (0.0, 300), (1.0, 300)]) {
            assert!((s.0 - amp).abs() < 1e-9 && s.1 == ms, "{m:?}");
        }
        let past = pattern(400, vec![1.5, -0.2], ChartKind::Line);
        let m = build_master_envelope(past.shape(), MotorProfile::Librem5);
        assert!(m.iter().all(|s| (0.0..=1.0).contains(&s.0)), "{m:?}");
        assert_eq!(m[0].0, 1.0);
        // A Line rise too: its first piece (0-42 ms of 250, 8.4 % in its middle) plays at 34.048 %.
        let rise = pattern(250, vec![0.0, 1.0], ChartKind::Line);
        let m = build_master_envelope(rise.shape(), MotorProfile::Librem5);
        assert!((m[0].0 - 0.34048).abs() < 1e-5, "{m:?}");
    }

    /// A line through 0 % is off around the dip, below half a step of
    /// the editor's grid, as a 0 % bar is: a phone that can only buzz
    /// fully (the FP5) still pauses there, and the Librem's lift
    /// leaves it off.
    #[test]
    fn a_line_is_off_where_it_dips_to_zero() {
        let p = pattern(10_000, vec![1.0, 0.0, 1.0], ChartKind::Line);
        for profile in [MotorProfile::Plain, MotorProfile::Librem5] {
            let m = build_master_envelope(p.shape(), profile);
            assert!(m.contains(&(0.0, 480)), "{profile:?}: {m:?}");
        }
    }

    /// Without a profile the same pattern plays as drawn.
    #[test]
    fn other_devices_play_the_strength_unchanged() {
        let p = pattern(900, vec![0.1, 0.0, 1.0], ChartKind::Bar);
        assert_eq!(build_master_envelope(p.shape(), MotorProfile::Plain), vec![(0.1, 300), (0.0, 300), (1.0, 300)]);
    }

    #[test]
    fn the_librem_is_recognised_by_its_machine_name() {
        for (name, want) in [
            ("Purism Librem 5r4\n", MotorProfile::Librem5),
            ("Purism Librem 5 Evergreen", MotorProfile::Librem5),
            ("Pine64 PinePhone\n", MotorProfile::Plain),
            ("", MotorProfile::Plain),
        ] {
            assert_eq!(MotorProfile::for_machine(name), want, "{name:?}");
        }
    }

    // ── split_into_chunks and each chunk's start ────────────────────────

    fn flat_master(n: usize, seg_dur_ms: u32) -> Vec<(f64, u32)> {
        (0..n).map(|i| (i as f64 / 100.0, seg_dur_ms)).collect()
    }

    #[test]
    fn split_returns_empty_for_empty_master() {
        assert!(split_into_chunks(&[]).is_empty());
    }

    #[test]
    fn split_returns_single_chunk_when_master_fits() {
        let m = flat_master(10, 100);
        let chunks = split_into_chunks(&m);
        assert_eq!(chunks.len(), 1);
        assert_eq!(chunks[0].0, 0);
        assert_eq!(chunks[0].1.len(), 10);
    }

    #[test]
    fn split_emits_two_chunks_with_two_segment_overlap_for_s_eq_18() {
        // S=18: chunk 0 [0..10), chunk 1 [8..18). Overlap = master[8..10].
        let m = flat_master(18, 100);
        let chunks = split_into_chunks(&m);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].1.len(), 10);
        assert_eq!(chunks[1].1.len(), 10);
        assert_eq!(chunks[0].1[8], chunks[1].1[0], "overlap segment 0");
        assert_eq!(chunks[0].1[9], chunks[1].1[1], "overlap segment 1");
    }

    #[test]
    fn split_handles_partial_last_chunk() {
        // S=12: chunk 0 [0..10), chunk 1 [8..12) → 4 segments.
        let m = flat_master(12, 100);
        let chunks = split_into_chunks(&m);
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[0].1.len(), 10);
        assert_eq!(chunks[1].1.len(), 4);
        assert_eq!(chunks[0].1[8], chunks[1].1[0]);
        assert_eq!(chunks[0].1[9], chunks[1].1[1]);
    }

    #[test]
    fn split_thirteen_chunks_for_full_10s_envelope() {
        // S=100 → 1 + ceil((100 - 10) / 8) = 13 chunks.
        let m = flat_master(100, 100);
        let chunks = split_into_chunks(&m);
        assert_eq!(chunks.len(), 13);
        // Every adjacent chunk pair shares 2 segments.
        for w in chunks.windows(2) {
            let prev = &w[0].1;
            let next = &w[1].1;
            assert_eq!(prev[prev.len() - 2], next[0]);
            assert_eq!(prev[prev.len() - 1], next[1]);
        }
    }

    #[test]
    fn chunk_start_offset_aligns_with_supersede_intent() {
        // Uniform 100 ms segments. Stride = 8 → chunk K fires at
        // 8 * K * 100 ms in master time.
        let m = flat_master(100, 100);
        let offsets: Vec<u32> = split_into_chunks(&m).iter().map(|c| c.0).collect();
        assert_eq!(offsets, [0, 800, 1600, 2400, 3200, 4000, 4800, 5600, 6400, 7200, 8000, 8800, 9600]);
    }

    #[test]
    fn chunk_start_offset_handles_variable_segment_durations() {
        // Bar-style master: first three at 200 ms, rest at 50 ms.
        // Chunk 0's last four 50 ms segments make the 200 ms overlap,
        // so chunk 1 starts at master[6]: 3 × 200 + 3 × 50 = 750 ms.
        let mut m = vec![(0.5, 200u32); 3];
        m.extend(std::iter::repeat_n((0.5, 50u32), 20));
        assert_eq!(split_into_chunks(&m)[1].0, 750);
    }

    /// Long bars overlap by one: it already holds the 200 ms.
    #[test]
    fn long_bars_overlap_by_one() {
        let chunks = split_into_chunks(&flat_master(19, 500));
        assert_eq!(chunks.len(), 2);
        assert_eq!(chunks[1].0, 4500);
        assert_eq!(chunks[0].1[9], chunks[1].1[0]);
    }

    /// A slow 10 s Line rise hands over to each next feedbackd call with
    /// 200 ms still playing: a late timer (a busy main loop at a
    /// session's end bell) leaves no gap.
    #[test]
    fn a_long_line_hands_over_with_200_ms_to_spare() {
        let p = pattern(10_000, vec![0.3, 1.0], ChartKind::Line);
        let chunks = split_into_chunks(&build_master_envelope(p.shape(), MotorProfile::Plain));
        for w in chunks.windows(2) {
            let (prev, next) = (&w[0], &w[1]);
            let prev_end = prev.0 + prev.1.iter().map(|s| s.1).sum::<u32>();
            assert!(prev_end >= next.0 + 200, "chunk at {} ends {prev_end}", next.0);
        }
    }

    // ── patterns_equivalent ──────────────────────────────────────────────

    #[test]
    fn patterns_equivalent_matches_when_user_meaningful_fields_match() {
        let a = pattern(1000, vec![0.5, 1.0, 0.5], ChartKind::Line);
        let b = pattern(1000, vec![0.5, 1.0, 0.5], ChartKind::Line);
        assert!(patterns_equivalent(&a, &b));
    }

    #[test]
    fn patterns_equivalent_ignores_uuid_and_timestamps() {
        let a = pattern(1000, vec![0.5], ChartKind::Bar);
        let mut b = pattern(1000, vec![0.5], ChartKind::Bar);
        b.uuid = "different-uuid".into();
        b.created_iso = "2026-01-01T00:00:00".to_string();
        b.updated_iso = "2026-05-10T00:00:00".to_string();
        assert!(patterns_equivalent(&a, &b));
    }

    #[test]
    fn patterns_equivalent_distinguishes_different_durations() {
        let a = pattern(1000, vec![0.5], ChartKind::Bar);
        let b = pattern(2000, vec![0.5], ChartKind::Bar);
        assert!(!patterns_equivalent(&a, &b));
    }

    #[test]
    fn patterns_equivalent_distinguishes_different_chart_kinds() {
        let a = pattern(1000, vec![0.5], ChartKind::Bar);
        let b = pattern(1000, vec![0.5], ChartKind::Line);
        assert!(!patterns_equivalent(&a, &b));
    }

    #[test]
    fn patterns_equivalent_distinguishes_different_intensities() {
        let a = pattern(1000, vec![0.5, 0.6], ChartKind::Line);
        let b = pattern(1000, vec![0.5, 0.7], ChartKind::Line);
        assert!(!patterns_equivalent(&a, &b));
    }

    #[test]
    fn patterns_equivalent_distinguishes_different_intensity_lengths() {
        let a = pattern(1000, vec![0.5, 0.6], ChartKind::Line);
        let b = pattern(1000, vec![0.5, 0.6, 0.7], ChartKind::Line);
        assert!(!patterns_equivalent(&a, &b));
    }

    #[test]
    fn patterns_equivalent_tolerates_tiny_intensity_drift() {
        // f32 round-tripping through f64 / DB / JSON can introduce
        // sub-microvolt drift; the tolerance keeps that under the
        // "is this user-meaningfully equal" bar.
        let a = pattern(1000, vec![0.5], ChartKind::Bar);
        let b = pattern(1000, vec![0.5 + 1e-7], ChartKind::Bar);
        assert!(patterns_equivalent(&a, &b));
    }

    #[test]
    fn patterns_equivalent_distinguishes_different_names() {
        let mut a = pattern(1000, vec![0.5], ChartKind::Bar);
        let mut b = pattern(1000, vec![0.5], ChartKind::Bar);
        a.name = "old".to_string();
        b.name = "new".to_string();
        assert!(!patterns_equivalent(&a, &b));
    }

    // ── Editor helpers ────────────────────────────────────────────

    #[test]
    fn max_points_floors_to_min_spacing() {
        // 0.5 s, the editor's shortest → 5; 1.5 s → 15.
        assert_eq!(max_points_for_duration_s(0.5), 5);
        assert_eq!(max_points_for_duration_s(1.5), 15);
        // 1.0 s → 1000 ms / 100 ms = 10 → clamped by POINTS_MAX (24).
        assert_eq!(max_points_for_duration_s(1.0), 10);
        // 2.4 s → 24 → exactly POINTS_MAX.
        assert_eq!(max_points_for_duration_s(2.4), 24);
        // 3.0 s → would be 30 → clamped at 24.
        assert_eq!(max_points_for_duration_s(3.0), 24);
    }

    #[test]
    fn max_points_never_drops_below_min() {
        // 0.1 s → by_spacing = 1 → clamped up to POINTS_MIN (3).
        assert_eq!(max_points_for_duration_s(0.1), 3);
        assert_eq!(max_points_for_duration_s(0.0), 3);
    }

    #[test]
    fn resample_handles_empty_inputs() {
        assert!(resample_envelope(&[], 0).is_empty());
        // Empty input but non-zero output → 0.5 default fill.
        assert_eq!(resample_envelope(&[], 4), vec![0.5; 4]);
    }

    #[test]
    fn resample_preserves_endpoints() {
        let old: Vec<f32> = vec![0.0, 1.0];
        let new = resample_envelope(&old, 5);
        assert_eq!(new.len(), 5);
        assert!((new[0] - 0.0).abs() < 1e-6);
        assert!((new[4] - 1.0).abs() < 1e-6);
        assert!((new[2] - 0.5).abs() < 1e-6, "the ramp's midpoint");
    }

    #[test]
    fn resample_shortens_a_curve_by_picking_grid_samples() {
        let down = resample_envelope(&[0.0, 0.25, 0.5, 0.75, 1.0], 3);
        assert_eq!(down.len(), 3);
        for (got, want) in down.iter().zip([0.0, 0.5, 1.0]) {
            assert!((got - want).abs() < 1e-6, "got {got}, want {want}");
        }
    }

    #[test]
    fn resample_fills_out_a_single_sample() {
        assert_eq!(resample_envelope(&[0.7], 4), vec![0.7; 4]);
    }

    #[test]
    fn resample_to_zero_points_is_empty() {
        assert!(resample_envelope(&[0.0, 1.0], 0).is_empty());
    }

    #[test]
    fn resample_identity_when_lengths_match() {
        let old: Vec<f32> = vec![0.1, 0.3, 0.5, 0.7];
        let new = resample_envelope(&old, 4);
        assert_eq!(new, old);
    }

    #[test]
    fn select_xlabels_keeps_first_and_last() {
        // Two well-spaced labels — both kept.
        let layouts = vec![
            XLabelLayout { lx: 0.0, lw: 10.0 },
            XLabelLayout { lx: 100.0, lw: 10.0 },
        ];
        assert_eq!(select_xlabel_indices(&layouts, 6.0), vec![0, 1]);
    }

    #[test]
    fn select_xlabels_drops_overlapping_interior() {
        let layouts = vec![
            XLabelLayout { lx: 0.0, lw: 10.0 },   // 0
            XLabelLayout { lx: 12.0, lw: 10.0 },  // 1: collides with 0 (right of 0 is 10, gap=6 → need >= 16)
            XLabelLayout { lx: 50.0, lw: 10.0 },  // 2: ok between
            XLabelLayout { lx: 100.0, lw: 10.0 }, // 3: last anchor
        ];
        let selected = select_xlabel_indices(&layouts, 6.0);
        assert_eq!(selected, vec![0, 2, 3]);
    }

    #[test]
    fn select_xlabels_drops_interior_too_close_to_last_anchor() {
        let layouts = vec![
            XLabelLayout { lx: 0.0, lw: 10.0 },
            XLabelLayout { lx: 90.0, lw: 10.0 },  // would collide with last anchor's left edge
            XLabelLayout { lx: 100.0, lw: 10.0 }, // last anchor at 100..110
        ];
        let selected = select_xlabel_indices(&layouts, 6.0);
        assert_eq!(selected, vec![0, 2]);
    }

    #[test]
    fn select_xlabels_single_input_keeps_only_that_one() {
        let layouts = vec![XLabelLayout { lx: 0.0, lw: 10.0 }];
        assert_eq!(select_xlabel_indices(&layouts, 6.0), vec![0]);
    }

    #[test]
    fn select_xlabels_empty_input_is_empty() {
        assert!(select_xlabel_indices(&[], 6.0).is_empty());
    }

    // ── Editor chart geometry ───────────────────────────────────

    #[test]
    fn point_x_fraction_spans_endpoints_evenly() {
        assert_eq!(point_x_fraction(0, 5), 0.0);
        assert_eq!(point_x_fraction(4, 5), 1.0);
        assert!((point_x_fraction(2, 5) - 0.5).abs() < 1e-9);
        // Degenerate counts pin to the left edge, never NaN/inf.
        assert_eq!(point_x_fraction(0, 1), 0.0);
        assert_eq!(point_x_fraction(0, 0), 0.0);
    }

    #[test]
    fn snap_intensity_rounds_to_step_and_clamps() {
        assert!((snap_intensity(0.46) - 0.5).abs() < 1e-6);
        assert!((snap_intensity(0.44) - 0.4).abs() < 1e-6);
        assert_eq!(snap_intensity(-0.3), 0.0);
        assert_eq!(snap_intensity(1.7), 1.0);
        // On-grid values are stable.
        assert!((snap_intensity(0.3) - 0.3).abs() < 1e-6);
    }

    /// A half step lands where playback plays it.
    #[test]
    fn the_editor_snaps_where_playback_plays() {
        assert!((snap_intensity(0.65) - 0.7).abs() < 1e-6, "65 % plays as 70 %");
        for v in [0.05_f32, 0.15, 0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.85, 0.95] {
            let played = build_master_envelope(Shape { duration_ms: 1000, intensities: &[v], chart_kind: ChartKind::Bar }, MotorProfile::Plain)[0].0;
            assert!((f64::from(snap_intensity(v)) - played).abs() < 1e-6, "{v}");
        }
    }

    /// A typed length between tenths keeps what the field shows, and
    /// both apps store the same length (#369).
    #[test]
    fn a_length_is_kept_to_the_tenth() {
        assert_eq!(duration_ms(1.3), 1300);
        assert_eq!(duration_ms(1.55), 1600);
        assert_eq!(duration_ms(1.54), 1500);
        assert_eq!(duration_ms(1.0004), 1000);
        assert_eq!(duration_ms(0.5), 500);
        // A length outside the editor's limits (bundled Pulse, an
        // import) is kept: only the fields stop at them.
        assert_eq!(duration_ms(0.4), 400);
        assert_eq!(duration_ms(15.0), 15_000);
    }

    /// A stored pattern opens in either editor as it can be shown and
    /// stored: its length on the step, its points kept (#497), both
    /// fields reaching them (#369).
    #[test]
    fn a_stored_pattern_opens_within_the_editor() {
        let pulse = editor_start(400, &[0.0, 1.0, 0.0]);
        assert_eq!((pulse.duration_ms, pulse.min_ms, pulse.max_ms), (400, 400, 10_000), "Pulse keeps 0.4 s");
        assert_eq!(pulse.intensities, [0.0, 1.0, 0.0]);
        let long = editor_start(15_000, &[0.5; 5]);
        assert_eq!((long.duration_ms, long.min_ms, long.max_ms), (15_000, 500, 15_000));
        assert_eq!(editor_start(1550, &[0.5; 3]).duration_ms, 1600);
        // Stored points are kept (#497); the field reaches them.
        let crowded = editor_start(1000, &[0.5; 24]);
        assert_eq!((crowded.intensities.len(), crowded.points_min, crowded.points_max), (24, 3, 24));
        let sparse = editor_start(2000, &[0.5, 1.0]);
        assert_eq!((sparse.intensities.len(), sparse.points_min, sparse.points_max), (2, 2, 20));
        // No points at all (a damaged row): the fewest, to drag.
        let empty = editor_start(2000, &[]);
        assert_eq!((empty.intensities, empty.points_min), (vec![0.5; 3], 3));
        assert_eq!(editor_start(30, &[1.0; 3]).duration_ms, 100, "a synced 30 ms never opens as silent 0 s");
        assert_eq!(points_limits(1000), (3, 10), "a change brings the editor's own limits back");
        let new = editor_start_new();
        assert_eq!((new.duration_ms, new.min_ms, new.max_ms), (2000, 500, 10_000), "a new pattern");
        assert_eq!(new.intensities, [0.5; 7]);
        let plain = editor_start(2000, &[0.0, 1.0, 0.0]);
        assert_eq!((plain.min_ms, plain.max_ms), (EDITOR_DURATION_MIN_MS, EDITOR_DURATION_MAX_MS));
        assert_eq!((plain.points_min, plain.points_max), (3, 20));
        assert_eq!((new.points_min, new.points_max), (3, 20));
    }

    #[test]
    fn intensity_from_y_is_inverted_and_snapped() {
        // Top of the chart = full intensity, bottom = none.
        assert_eq!(intensity_from_y(0.0, 200.0), 1.0);
        assert_eq!(intensity_from_y(200.0, 200.0), 0.0);
        // Mid maps to 0.5 (already on the 10% grid).
        assert!((intensity_from_y(100.0, 200.0) - 0.5).abs() < 1e-6);
        // Snaps: 30% down from top → 0.7.
        assert!((intensity_from_y(60.0, 200.0) - 0.7).abs() < 1e-6);
        // Degenerate height never divides by zero.
        assert_eq!(intensity_from_y(10.0, 0.0), 0.0);
    }

    #[test]
    fn nearest_point_picks_closest_handle_in_radius() {
        // 3 points: left=full(top), mid=0, right=full. Chart
        // 300x100 → handles at (0,0),(150,100),(300,0).
        let ints = [1.0_f32, 0.0, 1.0];
        // Right next to the middle handle.
        assert_eq!(
            nearest_point(&ints, 150.0, 95.0, 300.0, 100.0, 28.0),
            Some(1)
        );
        // Near the left handle.
        assert_eq!(
            nearest_point(&ints, 5.0, 4.0, 300.0, 100.0, 28.0),
            Some(0)
        );
        // Dead centre of the chart is far from every handle.
        assert_eq!(
            nearest_point(&ints, 150.0, 50.0, 300.0, 100.0, 28.0),
            None
        );
        // Empty list never panics.
        assert_eq!(nearest_point(&[], 0.0, 0.0, 10.0, 10.0, 5.0), None);
    }

    #[test]
    fn binarize_splits_at_the_midline() {
        assert_eq!(binarize(0.0), 0.0);
        assert_eq!(binarize(0.49), 0.0);
        assert_eq!(binarize(0.5), 1.0); // mid-line counts as ON
        assert_eq!(binarize(0.7), 1.0);
        assert_eq!(binarize(1.0), 1.0);
    }
}
