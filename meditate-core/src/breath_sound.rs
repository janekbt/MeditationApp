//! The bundled Box Breath sounds: filtered noise the app makes at the
//! length of the phase it cues, swelling over In and fading over Out.

use std::time::Duration;

use crate::db::Phase;

/// A phase cue's phase and its length: the length a breath sound is
/// made at. `None` for a bell.
pub type Breath = Option<(Phase, Duration)>;

/// The five breath sound styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BreathStyle {
    Air,
    Ocean,
    Whisper,
    Wind,
    Natural,
}

const RATE: u32 = 22_050;
/// Bands are re-tuned every this many samples as the breath moves.
const BLOCK: usize = 256;

/// One noise band: its gain and its edges in Hz at the start and the
/// end of an inhale; an exhale runs them backwards.
type Band = (f64, (f64, f64), (f64, f64));

struct Shape {
    bands: &'static [Band],
    /// Extra softness on the swell (1 = none).
    soften: f64,
    /// Slow random gusts on the level.
    gusts: bool,
    /// Loudness as RMS in dBFS, about the bells' -16 LUFS.
    level_db: f64,
}

/// One band, its swell unsoftened, at the bells' loudness.
const fn plain(bands: &'static [Band]) -> Shape {
    Shape { bands, soften: 1.0, gusts: false, level_db: -16.0 }
}

impl BreathStyle {
    // Tuned by ear from the samples the maintainer chose (2026-12-09).
    fn shape(self, phase: Phase) -> Shape {
        let inhale = phase == Phase::In;
        match self {
            // The exhale of Air and Ocean isn't the inhale backwards.
            Self::Air if inhale => plain(&[(1.0, (240.0, 640.0), (960.0, 2560.0))]),
            Self::Air => plain(&[(1.0, (210.0, 560.0), (840.0, 2240.0))]),
            Self::Ocean if inhale => plain(&[(1.0, (120.0, 320.0), (420.0, 1120.0))]),
            Self::Ocean => plain(&[(1.0, (108.0, 288.0), (390.0, 1040.0))]),
            Self::Whisper => Shape { bands: &[(1.0, (2500.0, 7000.0), (4000.0, 9000.0))], soften: 1.4, gusts: false, level_db: -22.0 },
            Self::Wind => Shape { bands: &[(1.0, (300.0, 2500.0), (1200.0, 5000.0))], soften: 1.0, gusts: true, level_db: -17.0 },
            Self::Natural => Shape {
                bands: &[
                    (1.0, (510.0, 690.0), (586.5, 793.5)),
                    (0.7, (1105.0, 1495.0), (1270.75, 1719.25)),
                    (0.4, (2210.0, 2990.0), (2541.5, 3438.5)),
                ],
                soften: 1.0,
                gusts: false,
                level_db: -17.0,
            },
        }
    }
}

/// The level at `t` (0 to 1 through the phase): an inhale swells and
/// closes quickly at the end, an exhale opens at once and fades.
fn envelope(t: f64, inhale: bool) -> f64 {
    if inhale {
        (std::f64::consts::FRAC_PI_2 * (t / 0.85).min(1.0)).sin().powf(1.5) * ((1.0 - t) / 0.08).min(1.0)
    } else {
        (t / 0.06).min(1.0) * (1.0 - t).powf(1.3)
    }
}

/// A band-pass biquad (RBJ, 0 dB peak), run twice for a steeper skirt.
#[derive(Default)]
struct BandPass {
    coeffs: [f64; 5],
    state: [[f64; 4]; 2],
}

impl BandPass {
    fn tune(&mut self, lo: f64, hi: f64) {
        let hi = hi.min(f64::from(RATE) / 2.0 - 100.0);
        let f0 = (lo * hi).sqrt();
        let w = std::f64::consts::TAU * f0 / f64::from(RATE);
        let alpha = w.sin() * (hi - lo) / (2.0 * f0);
        let a0 = 1.0 + alpha;
        self.coeffs = [alpha / a0, 0.0, -alpha / a0, -2.0 * w.cos() / a0, (1.0 - alpha) / a0];
    }

    fn run(&mut self, mut x: f64) -> f64 {
        let [b0, b1, b2, a1, a2] = self.coeffs;
        for [x1, x2, y1, y2] in &mut self.state {
            let y = b0 * x + b1 * *x1 + b2 * *x2 - a1 * *y1 - a2 * *y2;
            (*x2, *x1, *y2, *y1) = (*x1, x, *y1, y);
            x = y;
        }
        x
    }
}

/// A breath sound for `phase` (In swells, any other fades) lasting
/// `length`, as a 16-bit mono WAV.
#[must_use]
pub fn render(style: BreathStyle, phase: Phase, length: Duration) -> Vec<u8> {
    let inhale = phase == Phase::In;
    let shape = style.shape(phase);
    let n = usize::try_from(length.as_millis() * u128::from(RATE) / 1000).unwrap_or(0);
    // White noise from a fixed seed, so a length always sounds the same.
    let mut state = 0x9E37_79B9_7F4A_7C15 ^ ((style as u64 + 1) << 8) ^ u64::from(inhale);
    let mut noise = || {
        let (unit, next) = crate::bells::xorshift64(state);
        state = next;
        unit * 2.0 - 1.0
    };
    let gust_points: Vec<f64> = (0..12).map(|_| noise()).collect();
    let mut filters: Vec<BandPass> = shape.bands.iter().map(|_| BandPass::default()).collect();
    let lerp = |a: f64, b: f64, p: f64| a + (b - a) * p;
    let level = |t: f64| {
        let gust = if shape.gusts {
            let g = t * 11.0;
            let k = (g as usize).min(10);
            1.0 + 0.25 * lerp(gust_points[k], gust_points[k + 1], g - k as f64)
        } else {
            1.0
        };
        envelope(t, inhale).powf(shape.soften) * gust
    };
    let last = n as f64 - 1.0;
    let mut out: Vec<f32> = Vec::with_capacity(n);
    let (mut squares, mut peak) = (0.0, 0.0_f64);
    for start in (0..n).step_by(BLOCK) {
        let t = start as f64 / last;
        let p = if inhale { t } else { 1.0 - t };
        for (f, b) in filters.iter_mut().zip(shape.bands) {
            f.tune(lerp(b.1.0, b.2.0, p), lerp(b.1.1, b.2.1, p));
        }
        // The level moves smoothly across the block.
        let end = (start + BLOCK).min(n);
        let (from, to) = (level(t), level((end as f64 - 1.0) / last));
        for i in start..end {
            let x = noise();
            let mut y = 0.0;
            for (f, b) in filters.iter_mut().zip(shape.bands) {
                y += b.0 * f.run(x);
            }
            let y = y * lerp(from, to, (i - start) as f64 / (end - start - 1).max(1) as f64);
            squares += y * y;
            peak = peak.max(y.abs());
            out.push(y as f32);
        }
    }
    let rms = (squares / n as f64).sqrt();
    let scale = if rms > 0.0 { (10f64.powf(shape.level_db / 20.0) / rms).min(0.95 / peak) } else { 0.0 };
    let samples: Vec<i16> = out.iter().map(|&x| (f64::from(x) * scale * f64::from(i16::MAX)) as i16).collect();
    crate::lead_in::wav(&samples, RATE, 1)
}

/// The file a breath sound plays from: made for `breath` in `dir`, the
/// app's cache. `None` for no phase, or when it can't be written: then
/// the cue is silent, as a missing file (the maintainer's call, 2026-12-10).
pub fn made(dir: &std::path::Path, style: BreathStyle, breath: Breath) -> Option<std::path::PathBuf> {
    let (phase, length) = breath?;
    write_file(dir, style, phase, length).inspect_err(|e| crate::log("sound.breath", &format!("FAILED: {e}"))).ok()
}

/// `dir`'s file of this sound at `length`, made once; the cache keeps
/// one per direction. The `v1` changes with `render`, so a cache from an
/// older release isn't played.
fn write_file(dir: &std::path::Path, style: BreathStyle, phase: Phase, length: Duration) -> std::io::Result<std::path::PathBuf> {
    let prefix = format!("breath-{}", phase.as_db_str());
    let name = format!("{prefix}-v1-{style:?}-{}ms.wav", length.as_millis());
    crate::audio_files::cached_file(dir, &prefix, &name, || render(style, phase, length))
}

/// What a slot's preview makes a breath sound for: its phase at the
/// stored length; `None` for a bell.
pub fn preview_phase(db: &crate::db::Database, slot: crate::bell_volume::BellSlot) -> crate::db::Result<Breath> {
    let crate::bell_volume::BellSlot::BoxBreathCue(phase) = slot else { return Ok(None) };
    let (pattern, _) = crate::settings_keys::breathing_from_db(db)?;
    Ok(Some((phase, pattern.duration_for(phase))))
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLES: [BreathStyle; 5] = [BreathStyle::Air, BreathStyle::Ocean, BreathStyle::Whisper, BreathStyle::Wind, BreathStyle::Natural];

    /// The WAV's samples, checking the header says 16-bit mono.
    fn samples(wav: &[u8]) -> (u32, Vec<i16>) {
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(&wav[8..16], b"WAVEfmt ");
        assert_eq!(u16::from_le_bytes([wav[22], wav[23]]), 1, "mono");
        assert_eq!(u16::from_le_bytes([wav[34], wav[35]]), 16, "16 bit");
        let rate = u32::from_le_bytes(wav[24..28].try_into().unwrap());
        assert_eq!(&wav[36..40], b"data");
        let len = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
        assert_eq!(wav.len(), 44 + len);
        (rate, wav[44..].as_chunks::<2>().0.iter().map(|&b| i16::from_le_bytes(b)).collect())
    }

    fn rms(s: &[i16]) -> f64 {
        (s.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / s.len() as f64).sqrt()
    }

    #[test]
    fn a_breath_sound_lasts_exactly_its_phase() {
        for style in STYLES {
            for (phase, ms) in [(Phase::In, 4000), (Phase::Out, 8000), (Phase::Out, 1000)] {
                let (rate, s) = samples(&render(style, phase, Duration::from_millis(ms)));
                assert_eq!(s.len() as u64 * 1000, u64::from(rate) * ms, "{style:?} {phase:?} {ms} ms");
            }
        }
    }

    #[test]
    fn an_inhale_swells_and_an_exhale_fades() {
        for style in STYLES {
            let quarter = |phase, n: usize| {
                let (_, s) = samples(&render(style, phase, Duration::from_secs(4)));
                let q = s.len() / 4;
                rms(&s[n * q..(n + 1) * q])
            };
            assert!(quarter(Phase::In, 0) * 2.0 < quarter(Phase::In, 2), "{style:?} In swells");
            assert!(quarter(Phase::Out, 2) * 2.0 < quarter(Phase::Out, 0), "{style:?} Out fades");
        }
    }

    #[test]
    fn a_breath_sound_is_made_once_and_replaces_the_last_of_its_direction() {
        let dir = tempfile::tempdir().unwrap();
        let file = |style, phase, secs| write_file(dir.path(), style, phase, Duration::from_secs(secs)).unwrap();
        let inhale = file(BreathStyle::Air, Phase::In, 4);
        std::fs::write(dir.path().join("breath-out.wav"), b"from an older scheme").unwrap();
        let out = file(BreathStyle::Air, Phase::Out, 8);
        assert!(!dir.path().join("breath-out.wav").exists());
        assert_eq!(std::fs::read(&out).unwrap(), render(BreathStyle::Air, Phase::Out, Duration::from_secs(8)));
        // The next cue of the same sound plays the file already there.
        std::fs::write(&out, b"kept").unwrap();
        assert_eq!(file(BreathStyle::Air, Phase::Out, 8), out);
        assert_eq!(std::fs::read(&out).unwrap(), b"kept");
        // Another style or length makes a new file and drops the old one.
        let wind = file(BreathStyle::Wind, Phase::Out, 8);
        assert_eq!(std::fs::read(&wind).unwrap(), render(BreathStyle::Wind, Phase::Out, Duration::from_secs(8)));
        assert!(!out.exists());
        let longer = file(BreathStyle::Wind, Phase::Out, 9);
        assert!(!wind.exists() && longer.exists());
        // The inhale's file stays, so In and Out don't remake each other.
        assert!(inhale.exists());
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn a_preview_plays_the_phase_at_its_stored_length() {
        use crate::bell_volume::BellSlot;
        let db = crate::db::Database::open_in_memory().unwrap();
        crate::settings_keys::set_breathing(&db, crate::breath::BreathPattern::clamp_from_raw(4, 7, 8, 0), 600).unwrap();
        assert_eq!(preview_phase(&db, BellSlot::BoxBreathCue(Phase::Out)).unwrap(), Some((Phase::Out, Duration::from_secs(8))));
        assert_eq!(preview_phase(&db, BellSlot::BoxBreathCue(Phase::In)).unwrap(), Some((Phase::In, Duration::from_secs(4))));
        assert_eq!(preview_phase(&db, BellSlot::Starting).unwrap(), None);
    }

    #[test]
    fn a_breath_sound_starts_and_ends_silent() {
        // No click at either end: the last block is shorter than the others.
        for style in STYLES {
            for phase in [Phase::In, Phase::Out] {
                let (_, s) = samples(&render(style, phase, Duration::from_secs(4)));
                assert_eq!((s[0], s[s.len() - 1]), (0, 0), "{style:?} {phase:?}");
            }
        }
    }

    #[test]
    fn the_same_length_gives_the_same_sound_and_never_clips() {
        for style in STYLES {
            let a = render(style, Phase::In, Duration::from_secs(20));
            assert_eq!(a, render(style, Phase::In, Duration::from_secs(20)));
            let (_, s) = samples(&a);
            assert!(s.iter().all(|&x| x > i16::MIN && x < i16::MAX), "{style:?} clips");
        }
    }
}
