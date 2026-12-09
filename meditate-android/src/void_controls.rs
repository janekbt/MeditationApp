//! Void-Controls: turns and shakes from the accelerometer, which the
//! session service feeds in reading by reading. Tuned on the FP5: a
//! side counts once gravity stays this far along the screen's axis
//! this long; a shake is this many readings this hard within the
//! window, and turns are ignored for a while after it.

use std::collections::VecDeque;

use crate::app::SessionTap;

const FACE_MS2: f32 = 8.0;
const FACE_HOLD_MS: i64 = 500;
const SHAKE_MS2: f32 = 25.0;
const SHAKE_RELEASE_MS2: f32 = 15.0;
const SHAKE_PEAKS: usize = 3;
const SHAKE_WINDOW_MS: i64 = 1000;
const SHAKE_QUIET_MS: i64 = 2000;

#[derive(Debug, Default)]
pub struct Detector {
    /// 1 face up, -1 face down, 0 not known yet: the first side is the
    /// baseline, so starting face down pauses nothing.
    side: i8,
    candidate: i8,
    candidate_since: i64,
    peaks: VecDeque<i64>,
    quiet_until: i64,
    /// A peak counts when the force rises past the threshold and is
    /// released only well below it, so one knock or a hard set-down
    /// (several readings, maybe wobbling) is one peak.
    above: bool,
}

impl Detector {
    /// One reading at `t_ms` (m/s² along the screen's axes): the
    /// gesture it completes, if any.
    pub fn feed(&mut self, t: i64, x: f32, y: f32, z: f32) -> Option<SessionTap> {
        let force = x * x + y * y + z * z;
        let hard = force > SHAKE_MS2 * SHAKE_MS2;
        let rising = hard && !self.above;
        if hard {
            self.above = true;
        } else if force < SHAKE_RELEASE_MS2 * SHAKE_RELEASE_MS2 {
            self.above = false;
        }
        if rising {
            self.peaks.push_back(t);
            self.peaks.retain(|&p| p >= t - SHAKE_WINDOW_MS);
            if self.peaks.len() >= SHAKE_PEAKS {
                // The side it ends on is the new baseline, and the stretch
                // that finished the shake is no new peak.
                *self = Detector { above: true, quiet_until: t + SHAKE_QUIET_MS, ..Detector::default() };
                return Some(SessionTap::Shake);
            }
        }
        if t < self.quiet_until {
            return None;
        }
        let now = if z > FACE_MS2 { 1 } else if z < -FACE_MS2 { -1 } else { 0 };
        if now == 0 || now == self.side {
            self.candidate = 0;
            return None;
        }
        if now != self.candidate {
            self.candidate = now;
            self.candidate_since = t;
            return None;
        }
        if t - self.candidate_since < FACE_HOLD_MS {
            return None;
        }
        let was = std::mem::replace(&mut self.side, now);
        self.candidate = 0;
        (was != 0).then_some(if now < 0 { SessionTap::FaceDown } else { SessionTap::FaceUp })
    }
}

/// The detector for `MeditateSessionService.kt`'s `external fun`s.
#[cfg(target_os = "android")]
pub mod native {
    use std::sync::{Mutex, MutexGuard};

    use jni::objects::JClass;
    use jni::sys::{jfloat, jint, jlong};
    use jni::EnvUnowned;

    fn detector() -> MutexGuard<'static, Option<super::Detector>> {
        static DETECTOR: Mutex<Option<super::Detector>> = Mutex::new(None);
        DETECTOR.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub extern "system" fn feed(_: EnvUnowned, _: JClass, t_ms: jlong, x: jfloat, y: jfloat, z: jfloat) -> jint {
        detector().get_or_insert_with(Default::default).feed(t_ms, x, y, z).map_or(-1, |tap| tap.code())
    }

    pub extern "system" fn reset(_: EnvUnowned, _: JClass) {
        *detector() = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lying still on one side: gravity along the screen's axis.
    fn lying(d: &mut Detector, from: i64, to: i64, up: bool) -> Vec<SessionTap> {
        let z = if up { 9.8 } else { -9.8 };
        (from..to).step_by(20).filter_map(|t| d.feed(t, 0.0, 0.0, z)).collect()
    }

    #[test]
    fn a_held_turn_counts_once() {
        let mut d = Detector::default();
        assert_eq!(lying(&mut d, 0, 1000, true), vec![], "the first side is only the baseline");
        assert_eq!(lying(&mut d, 1000, 1600, false), vec![SessionTap::FaceDown]);
        assert_eq!(lying(&mut d, 1600, 3000, false), vec![], "once");
        assert_eq!(lying(&mut d, 3000, 3600, true), vec![SessionTap::FaceUp]);
    }

    #[test]
    fn a_short_turn_counts_nothing() {
        let mut d = Detector::default();
        lying(&mut d, 0, 1000, true);
        assert_eq!(lying(&mut d, 1000, 1400, false), vec![]);
        assert_eq!(lying(&mut d, 1400, 2400, true), vec![]);
        // On its edge (gravity split between axes) is no side.
        assert_eq!((2400..3400).step_by(20).filter_map(|t| d.feed(t, 7.0, 0.0, -7.0)).count(), 0);
    }

    #[test]
    fn a_shake_needs_three_peaks_and_quiets_turns() {
        let mut d = Detector::default();
        lying(&mut d, 0, 1000, true);
        // A knock: several hard readings wobbling around the threshold, one peak.
        let knock = [30.0, 24.0, 28.0, 20.0, 26.0];
        let mut t = 1000;
        for f in knock {
            assert_eq!(d.feed(t, 0.0, 0.0, f), None);
            t += 10;
        }
        lying(&mut d, t, t + 1500, true);
        // Three peaks, released between them, within a second: one shake.
        let mut got = Vec::new();
        for i in 0..3 {
            let at = 3000 + i * 200;
            got.extend(d.feed(at, 0.0, 30.0, 0.0));
            got.extend(d.feed(at + 50, 0.0, 9.8, 0.0));
        }
        assert_eq!(got, vec![SessionTap::Shake]);
        // Face down right after: ignored for two seconds, and then the
        // side it ends on is the baseline, so nothing is reported.
        assert_eq!(lying(&mut d, 3500, 6000, false), vec![]);
        assert_eq!(lying(&mut d, 6000, 6600, true), vec![SessionTap::FaceUp]);
        // Three peaks spread over more than a second: no shake.
        let spread: Vec<_> =
            [8000, 8600, 9200].iter().flat_map(|&at| [d.feed(at, 0.0, 30.0, 0.0), d.feed(at + 50, 0.0, 9.8, 0.0)]).flatten().collect();
        assert_eq!(spread, vec![]);
    }
}
