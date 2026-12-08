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

/// Adjacent chunks overlap by this many segments. Each chunk's
/// last `CHUNK_OVERLAP_SEGMENTS` slots replay what the next chunk
/// will start on, so the supersede-instant lands on matching
/// amplitudes — no audible jump even with ~50 ms scheduling
/// jitter.
const CHUNK_OVERLAP_SEGMENTS: u32 = 2;

/// Sampling tick for the Line-mode reference envelope (the
/// envelope is sampled at this resolution and the resulting
/// quantised amplitudes are run-length encoded). Matches the
/// LRA's perception floor: amplitude transitions inside a 100 ms
/// window blur into a single perceived step.
const LINE_TICK_MS: u32 = 100;

/// Quantise an amplitude in `[0, 1]` to the nearest 0.10 (the LRA
/// can render maybe 5–10 distinct intensity levels; finer
/// authoring is wasted, and quantising lets RLE collapse held-
/// amplitude stretches into single segments — editor's
/// snap-to-decile is the same idea).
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

/// Build the (amplitude, duration_ms) sequence we'll ship through
/// feedbackd. Both shape modes:
///
/// 1. Sample a fine reference envelope (Bar: bar-by-bar; Line:
///    100 ms-tick centre sampling of the linearly-interpolated
///    envelope).
/// 2. Quantise each sample to 10% amplitude steps.
/// 3. Run-length encode consecutive same-quantum runs into one
///    segment with the summed duration.
///
/// The win: a long held intensity collapses to a single segment
/// regardless of duration, so a "ramp-then-hold" pattern (e.g.
/// 0% → 100% over 1 s, then 50% held for 2 s) needs ~11 segments
/// total and fits in 2 chunks, not 30 segments / 4 chunks.
///
/// Segment durations sum to `duration_ms` exactly (the
/// remainder of the integer division lands on the last tick).
/// Returns an empty vec for empty / zero-duration inputs.
pub fn build_master_envelope(shape: Shape) -> Vec<(f64, u32)> {
    if shape.plays_nothing() {
        return Vec::new();
    }
    let Shape { duration_ms, intensities, chart_kind } = shape;
    let n_in = intensities.len();

    match chart_kind {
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
            let n_ticks = duration_ms.div_ceil(LINE_TICK_MS).max(1);
            let base = duration_ms / n_ticks;
            let last_dur = duration_ms - base * (n_ticks - 1);
            let ticks = (0..n_ticks).map(|i| {
                let t_ms = ((2 * i + 1) * duration_ms) / (2 * n_ticks);
                let xf = (t_ms as f32 / duration_ms as f32) * (n_in - 1).max(1) as f32;
                let amp = quantise_amplitude(lerp_at(intensities, xf));
                let dur = if i == n_ticks - 1 { last_dur } else { base };
                (amp, dur)
            });
            rle_consecutive(ticks)
        }
    }
}

/// Slice `master` into chunks of at most `MAX_SEGMENTS_PER_CHUNK`
/// segments each, with `CHUNK_OVERLAP_SEGMENTS` segments shared
/// between adjacent chunks, each with the master time (ms) it
/// starts at. Returns one chunk for masters that already fit in a
/// single Vibrate call.
pub fn split_into_chunks(master: &[(f64, u32)]) -> Vec<(u32, Vec<(f64, u32)>)> {
    let chunk_len = MAX_SEGMENTS_PER_CHUNK as usize;
    let stride = chunk_len - CHUNK_OVERLAP_SEGMENTS as usize;
    let mut out = Vec::new();
    let (mut start, mut offset_ms) = (0usize, 0u32);
    while start < master.len() {
        let end = (start + chunk_len).min(master.len());
        out.push((offset_ms, master[start..end].to_vec()));
        if end == master.len() {
            break;
        }
        offset_ms += master[start..start + stride].iter().map(|(_, d)| d).sum::<u32>();
        start += stride;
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
/// rounding playback uses, so authored == rendered.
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
            assert_eq!(build_master_envelope(shape).is_empty(), nothing, "{shape:?}");
        }
    }

    #[test]
    fn master_envelope_empty_for_empty_intensities() {
        let p = pattern(1000, vec![], ChartKind::Line);
        assert!(build_master_envelope(p.shape()).is_empty());
    }

    #[test]
    fn master_envelope_empty_for_zero_duration() {
        let p = pattern(0, vec![0.5, 1.0], ChartKind::Line);
        assert!(build_master_envelope(p.shape()).is_empty());
    }

    // ── build_master_envelope: Bar mode + RLE ────────────────────────────

    #[test]
    fn master_envelope_bar_emits_one_segment_per_distinct_amplitude_run() {
        // 5 bars × 200 ms each. Adjacent same-amp runs collapse via
        // RLE: [0.5, 0.5, 0.5, 1.0, 1.0] → [(0.5, 600), (1.0, 400)].
        let p = pattern(1000, vec![0.5, 0.5, 0.5, 1.0, 1.0], ChartKind::Bar);
        let m = build_master_envelope(p.shape());
        assert_eq!(m, vec![(0.5, 600), (1.0, 400)]);
    }

    #[test]
    fn master_envelope_bar_distinct_amplitudes_keep_their_segments() {
        // 1003 ms / 5 distinct bars = 200 base + 3 ms on the last.
        let p = pattern(1003, vec![0.2, 0.5, 1.0, 0.5, 0.2], ChartKind::Bar);
        let m = build_master_envelope(p.shape());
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
        let m = build_master_envelope(p.shape());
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
        let m = build_master_envelope(p.shape());
        assert_eq!(m.len(), 1);
        assert!((m[0].0 - 0.5).abs() < 1e-9);
        assert_eq!(m[0].1, 5000);
    }

    #[test]
    fn master_envelope_line_ramp_quantises_to_ten_percent_steps() {
        // 0 → 1 ramp over 1 s. Center sampling at 100 ms ticks lands
        // values at 0.05, 0.15, 0.25, …, 0.95. Each rounds away-from-
        // zero to 0.1, 0.2, 0.3, …, 1.0 — 10 distinct segments.
        let p = pattern(1000, vec![0.0, 1.0], ChartKind::Line);
        let m = build_master_envelope(p.shape());
        assert_eq!(m.len(), 10);
        let amps: Vec<f64> = m.iter().map(|s| s.0).collect();
        for (i, &a) in amps.iter().enumerate() {
            let expected = (i + 1) as f64 / 10.0;
            assert!((a - expected).abs() < 1e-3,
                "segment {i}: got {a}, expected {expected}");
        }
        for s in m.iter() { assert_eq!(s.1, 100); }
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
        let m = build_master_envelope(p.shape());
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].1, 3000);
    }

    #[test]
    fn master_envelope_line_total_duration_preserved_after_rle() {
        // 950 ms with a 0→1 ramp. Whatever segment count and durations
        // RLE produces, the sum must equal 950 ms exactly.
        let p = pattern(950, vec![0.0, 1.0], ChartKind::Line);
        let m = build_master_envelope(p.shape());
        let total: u32 = m.iter().map(|s| s.1).sum();
        assert_eq!(total, 950);
    }

    #[test]
    fn master_envelope_line_long_sparse_pattern_collapses_aggressively() {
        // 10 s pattern with 3 control points [0, 1, 0]. The slow
        // up-and-down ramp visits each 10% level once on the way up
        // and once on the way down → ~20 distinct segments via RLE,
        // not 100 (the old 100 ms-tick count).
        let p = pattern(10_000, vec![0.0, 1.0, 0.0], ChartKind::Line);
        let m = build_master_envelope(p.shape());
        assert!(m.len() <= 22, "RLE should collapse held quantisation runs: got {}", m.len());
        let total: u32 = m.iter().map(|s| s.1).sum();
        assert_eq!(total, 10_000);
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
        // Stride = 8. Chunk 1 starts at master[8].
        let mut m = vec![(0.5, 200u32); 3];
        m.extend(std::iter::repeat_n((0.5, 50u32), 20));
        // master[0..8] = 3 × 200 + 5 × 50 = 850 ms.
        assert_eq!(split_into_chunks(&m)[1].0, 850);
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
            let played = build_master_envelope(Shape { duration_ms: 1000, intensities: &[v], chart_kind: ChartKind::Bar })[0].0;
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
