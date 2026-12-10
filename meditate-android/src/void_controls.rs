//! Void-Controls: turns and shakes from the motion sensors, which the
//! session service feeds in reading by reading. A side counts once
//! gravity stays this far along the screen's axis this long; a shake
//! is movement beyond gravity, in any direction, this hard for this
//! long within the window, and turns are ignored for a while after it.
//! Time hard, not counted peaks (#31): rings, jolts and footfalls are
//! short, a shake is not, at any reading rate. The movement comes from
//! the phone's linear sensor where the service registered it (gravity
//! taken out with the gyroscope, so a turn is no movement), else from the
//! accelerometer minus a smoothed gravity, where a brisk turn can look
//! like movement.

use std::collections::VecDeque;

use crate::app::SessionTap;

const FACE_MS2: f32 = 8.0;
const FACE_HOLD_MS: i64 = 500;
const SHAKE_MS2: f32 = 8.0;
const SHAKE_HARD_MS: i64 = 250;
const SHAKE_WINDOW_MS: i64 = 500;
const SHAKE_QUIET_MS: i64 = 2000;
/// A reading stands for the time since the one before, at most this.
const READING_MAX_MS: i64 = 100;
/// Gravity follows the readings this slowly: a shake passes it.
const GRAVITY_TAU_MS: f32 = 100.0;

#[derive(Debug, Default)]
pub struct Detector {
    /// 1 face up, -1 face down, 0 not known yet: the first side is the
    /// baseline, so starting face down pauses nothing.
    side: i8,
    candidate: i8,
    candidate_since: i64,
    /// Hard readings in the window: their time and the time they stand for.
    hard: VecDeque<(i64, i64)>,
    quiet_until: i64,
    /// The last accelerometer reading's time and the gravity estimate up to it.
    gravity: Option<(i64, [f32; 3])>,
    /// The last linear reading's time.
    linear_at: Option<i64>,
    /// The linear sensor sends the movement, not the accelerometer.
    linear: bool,
}

impl Detector {
    /// A fresh detector; `linear` when the phone's linear sensor (gravity
    /// taken out with the gyroscope) sends the movement.
    pub fn new(linear: bool) -> Self {
        Detector { linear, ..Detector::default() }
    }

    /// One reading of the linear sensor: the shake it completes, if any.
    pub fn feed_linear(&mut self, t: i64, x: f32, y: f32, z: f32) -> Option<SessionTap> {
        let last = *self.linear_at.get_or_insert(t);
        if t < last {
            return None;
        }
        self.linear_at = Some(t);
        self.moved(t, t - last, [x, y, z])
    }

    /// One accelerometer reading at `t_ms` (m/s² along the screen's
    /// axes): the gesture it completes, if any.
    pub fn feed(&mut self, t: i64, x: f32, y: f32, z: f32) -> Option<SessionTap> {
        let a = [x, y, z];
        let (last, g) = self.gravity.get_or_insert((t, a));
        if t < *last {
            return None;
        }
        let dt = t - *last;
        *last = t;
        if !self.linear {
            let moved = std::array::from_fn(|i| a[i] - g[i]);
            for i in 0..3 {
                g[i] += dt as f32 / (GRAVITY_TAU_MS + dt as f32) * (a[i] - g[i]);
            }
            if let Some(tap) = self.moved(t, dt, moved) {
                return Some(tap);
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

    /// Movement beyond gravity at `t`, `dt` after the reading before: a
    /// shake once it was hard long enough.
    fn moved(&mut self, t: i64, dt: i64, m: [f32; 3]) -> Option<SessionTap> {
        if t < self.quiet_until {
            return None;
        }
        if m.iter().map(|v| v * v).sum::<f32>() > SHAKE_MS2 * SHAKE_MS2 {
            self.hard.push_back((t, dt.min(READING_MAX_MS)));
        }
        while self.hard.front().is_some_and(|&(h, _)| h <= t - SHAKE_WINDOW_MS) {
            self.hard.pop_front();
        }
        if self.hard.iter().map(|&(_, ms)| ms).sum::<i64>() < SHAKE_HARD_MS {
            return None;
        }
        // The side it ends on is the new baseline.
        *self = Detector { quiet_until: t + SHAKE_QUIET_MS, ..Detector::new(self.linear) };
        Some(SessionTap::Shake)
    }
}

/// The detector for `MeditateSessionService.kt`'s `external fun`s.
#[cfg(target_os = "android")]
pub mod native {
    use std::sync::{Mutex, MutexGuard};

    use jni::objects::JClass;
    use jni::sys::{jboolean, jfloat, jint, jlong};
    use jni::EnvUnowned;

    fn detector() -> MutexGuard<'static, Option<super::Detector>> {
        static DETECTOR: Mutex<Option<super::Detector>> = Mutex::new(None);
        DETECTOR.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub extern "system" fn feed(_: EnvUnowned, _: JClass, t_ms: jlong, x: jfloat, y: jfloat, z: jfloat, linear: jboolean) -> jint {
        let mut d = detector();
        let d = d.get_or_insert_with(Default::default);
        let tap = if linear { d.feed_linear(t_ms, x, y, z) } else { d.feed(t_ms, x, y, z) };
        tap.map_or(-1, |tap| tap.code())
    }

    pub extern "system" fn reset(_: EnvUnowned, _: JClass, linear: jboolean) {
        *detector() = Some(super::Detector::new(linear));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::{PI, TAU};

    const G: f32 = 9.8;
    const FLAT: [f32; 3] = [0.0, 0.0, G];

    /// A back-and-forth of `ms2` at `hz`, `t - from` ms in.
    fn wave(t: i64, from: i64, ms2: f32, hz: f32) -> f32 {
        ms2 * (TAU * hz * (t - from) as f32 / 1000.0).sin()
    }

    /// Gravity `t - from` ms into turning over evenly within `ms`.
    fn turned(t: i64, from: i64, ms: i64, to_up: bool) -> [f32; 3] {
        let a = PI * (t - from) as f32 / ms as f32;
        let sign = if to_up { -1.0 } else { 1.0 };
        [G * a.sin(), 0.0, sign * G * a.cos()]
    }

    /// A knock ringing back and forth through rest, every 20 ms.
    fn ring_at(t: i64, from: i64) -> f32 {
        [20.0, 0.0, -20.0, 0.0][((t - from) / 20) as usize % 4]
    }

    /// Accelerometer readings every `step` ms.
    fn feed(d: &mut Detector, from: i64, to: i64, step: usize, f: impl Fn(i64) -> [f32; 3]) -> Vec<SessionTap> {
        (from..to)
            .step_by(step)
            .filter_map(|t| {
                let [x, y, z] = f(t);
                d.feed(t, x, y, z)
            })
            .collect()
    }

    /// Lying still on one side: gravity along the screen's axis.
    fn lying(d: &mut Detector, from: i64, to: i64, up: bool) -> Vec<SessionTap> {
        feed(d, from, to, 20, |_| [0.0, 0.0, if up { G } else { -G }])
    }

    /// Turning over evenly within `ms` (half a second, as a hand does).
    fn turn(d: &mut Detector, from: i64, ms: i64, to_up: bool) -> Vec<SessionTap> {
        feed(d, from, from + ms, 20, |t| turned(t, from, ms, to_up))
    }

    /// Lying face up and shaken back and forth along one screen axis.
    fn shake(d: &mut Detector, from: i64, ms: i64, axis: usize, ms2: f32, hz: f32, step: usize) -> Vec<SessionTap> {
        feed(d, from, from + ms, step, |t| {
            let mut a = FLAT;
            a[axis] += wave(t, from, ms2, hz);
            a
        })
    }

    #[test]
    fn a_held_turn_counts_once() {
        let mut d = Detector::default();
        assert_eq!(lying(&mut d, 0, 1000, true), vec![], "the first side is only the baseline");
        let mut got = turn(&mut d, 1000, 500, false);
        got.extend(lying(&mut d, 1500, 2100, false));
        assert_eq!(got, vec![SessionTap::FaceDown]);
        assert_eq!(lying(&mut d, 2100, 3000, false), vec![], "once");
        let mut got = turn(&mut d, 3000, 500, true);
        got.extend(lying(&mut d, 3500, 4100, true));
        assert_eq!(got, vec![SessionTap::FaceUp]);
    }

    #[test]
    fn a_short_turn_counts_nothing() {
        let mut d = Detector::default();
        lying(&mut d, 0, 1000, true);
        // Face down from about 1420 to 1820: under half a second.
        let mut got = turn(&mut d, 1000, 500, false);
        got.extend(lying(&mut d, 1500, 1740, false));
        got.extend(turn(&mut d, 1740, 500, true));
        got.extend(lying(&mut d, 2240, 3100, true));
        assert_eq!(got, vec![]);
        // On its edge (gravity split between axes) is no side.
        assert_eq!(feed(&mut d, 3100, 4100, 20, |_| [7.0, 0.0, -7.0]), vec![]);
    }

    #[test]
    fn a_shake_needs_a_quarter_second_of_hard_movement_and_quiets_turns() {
        let mut d = Detector::default();
        lying(&mut d, 0, 1000, true);
        // A knock: several hard readings.
        let mut got = feed(&mut d, 1000, 1100, 20, |_| [0.0, 0.0, G + 30.0]);
        got.extend(lying(&mut d, 1100, 2000, true));
        // A knock that rings for 300 ms.
        got.extend(feed(&mut d, 2000, 2300, 20, |t| [ring_at(t, 2000), 0.0, G]));
        got.extend(lying(&mut d, 2300, 3000, true));
        // Single jolts spread over a second.
        for at in [3000, 3300, 3600] {
            got.extend(d.feed(at, 0.0, 20.0, G));
            got.extend(lying(&mut d, at + 20, at + 300, true));
        }
        assert_eq!(got, vec![]);
        // Half a second of shaking: one shake.
        assert_eq!(shake(&mut d, 4000, 500, 1, 20.0, 4.0, 20), vec![SessionTap::Shake]);
        // Face down right after: ignored for two seconds, and then the
        // side it ends on is the baseline, so nothing is reported.
        let mut got = turn(&mut d, 4500, 500, false);
        got.extend(lying(&mut d, 5000, 7000, false));
        assert_eq!(got, vec![]);
        let mut got = turn(&mut d, 7000, 500, true);
        got.extend(lying(&mut d, 7500, 8100, true));
        assert_eq!(got, vec![SessionTap::FaceUp]);
    }

    #[test]
    fn a_shake_counts_in_every_direction() {
        // At the usual reading rate and at a phone's fastest.
        for step in [20, 5] {
            let mut d = Detector::default();
            lying(&mut d, 0, 1000, true);
            // Sideways, towards oneself, up and down; then slow and wide,
            // and as fast as a hand goes: one second each, one shake each.
            let shakes = [(0, 15.0, 4.0), (1, 15.0, 4.0), (2, 15.0, 4.0), (0, 20.0, 2.0), (0, 20.0, 7.0)];
            for (i, (axis, ms2, hz)) in shakes.into_iter().enumerate() {
                let from = 1000 + i as i64 * 3000;
                let got = shake(&mut d, from, 1000, axis, ms2, hz, step);
                assert_eq!(got, vec![SessionTap::Shake], "axis {axis}, {ms2} m/s² at {hz} Hz, every {step} ms");
                lying(&mut d, from + 1000, from + 3000, true);
            }
            // Held at about 45° and shaken along the screen, towards oneself.
            let (gy, gz) = (G * 0.8f32.sin(), G * 0.8f32.cos());
            assert_eq!(feed(&mut d, 16000, 17000, step, |_| [0.0, gy, gz]), vec![]);
            let tilted = feed(&mut d, 17000, 18000, step, |t| [0.0, gy + wave(t, 17000, 15.0, 4.0), gz]);
            assert_eq!(tilted, vec![SessionTap::Shake], "held at 45°, every {step} ms");
        }
        // A phone that reads only every 60 ms.
        let mut d = Detector::default();
        assert_eq!(feed(&mut d, 0, 1000, 60, |_| FLAT), vec![]);
        assert_eq!(shake(&mut d, 1000, 1000, 0, 15.0, 3.0, 60), vec![SessionTap::Shake], "every 60 ms");
    }

    #[test]
    fn gentle_movement_is_no_shake() {
        let mut d = Detector::default();
        lying(&mut d, 0, 1000, true);
        for (axis, from) in [(0, 1000), (1, 2500), (2, 4000)] {
            assert_eq!(shake(&mut d, from, 1000, axis, 10.0, 4.0, 20), vec![], "axis {axis}");
            lying(&mut d, from + 1000, from + 1500, true);
        }
        // Turned over evenly and back: the turns, no shake.
        let mut got = turn(&mut d, 5500, 500, false);
        got.extend(lying(&mut d, 6000, 6600, false));
        got.extend(turn(&mut d, 6600, 500, true));
        got.extend(lying(&mut d, 7100, 7700, true));
        assert_eq!(got, vec![SessionTap::FaceDown, SessionTap::FaceUp]);
        // Turned within 120 ms, set down hard so it rings, and quickly
        // back as soon as it paused: a pause and a resume, no shake.
        let mut got = turn(&mut d, 7700, 120, false);
        got.extend(feed(&mut d, 7820, 7980, 20, |t| [ring_at(t, 7820), 0.0, -G]));
        got.extend(lying(&mut d, 7980, 8400, false));
        got.extend(turn(&mut d, 8400, 120, true));
        got.extend(lying(&mut d, 8520, 9100, true));
        assert_eq!(got, vec![SessionTap::FaceDown, SessionTap::FaceUp]);
        // Walking with it: a footfall of 20 m/s² for 60 ms twice a second.
        let walk = feed(&mut d, 9100, 12100, 20, |t| [0.0, 0.0, if (t - 9100) % 500 < 60 { G + 20.0 } else { G }]);
        assert_eq!(walk, vec![]);
        // One jolt after a gap in the readings is a jolt, not the gap long.
        assert_eq!(d.feed(12080 + 300, 0.0, 20.0, G), None);
        // A reading with the same or an older time is no movement.
        assert_eq!(d.feed(12400, 0.0, 0.0, G), None);
        assert_eq!(d.feed(12400, 0.0, 0.0, G), None);
        assert_eq!(d.feed(12300, 0.0, 20.0, G), None);
        assert_eq!(lying(&mut d, 12420, 12500, true), vec![]);
        assert_eq!(shake(&mut d, 12500, 1000, 0, 15.0, 4.0, 20), vec![SessionTap::Shake], "still counting");
    }

    /// The accelerometer and the linear sensor side by side, as a phone
    /// with a gyroscope sends them: `accel` and `linear` at time `t`.
    fn both(d: &mut Detector, from: i64, to: i64, step: usize, f: impl Fn(i64) -> ([f32; 3], [f32; 3])) -> Vec<SessionTap> {
        (from..to)
            .step_by(step)
            .flat_map(|t| {
                let (a, l) = f(t);
                [d.feed(t, a[0], a[1], a[2]), d.feed_linear(t, l[0], l[1], l[2])]
            })
            .flatten()
            .collect()
    }

    #[test]
    fn a_shake_on_the_linear_sensor_counts_in_every_direction() {
        for step in [20, 5] {
            let mut d = Detector::new(true);
            assert_eq!(both(&mut d, 0, 1000, step, |_| (FLAT, [0.0; 3])), vec![]);
            for (i, (axis, ms2)) in [(0, 15.0), (1, 15.0), (2, 15.0), (0, 10.0)].into_iter().enumerate() {
                let from = 1000 + i as i64 * 3000;
                let got = both(&mut d, from, from + 3000, step, |t| {
                    let mut l = [0.0; 3];
                    if t < from + 1000 {
                        l[axis] = wave(t, from, ms2, 4.0);
                    }
                    (FLAT, l)
                });
                let want = if ms2 > 10.0 { vec![SessionTap::Shake] } else { vec![] };
                assert_eq!(got, want, "axis {axis}, {ms2} m/s², every {step} ms");
            }
        }
    }

    #[test]
    fn with_the_linear_sensor_a_quick_turn_is_no_shake() {
        let mut d = Detector::new(true);
        let still = |up: bool| move |_| ([0.0, 0.0, if up { G } else { -G }], [0.0; 3]);
        let turning = |from: i64, ms: i64, to_up: bool| move |t: i64| (turned(t, from, ms, to_up), [0.0; 3]);
        let mut got = both(&mut d, 0, 1000, 20, still(true));
        // Turned at a brisk pace and set down so it rings (the ring is
        // real movement, both sensors see it): a pause.
        got.extend(both(&mut d, 1000, 1260, 20, turning(1000, 260, false)));
        got.extend(both(&mut d, 1260, 1420, 20, |t| ([ring_at(t, 1260), 0.0, -G], [ring_at(t, 1260), 0.0, 0.0])));
        got.extend(both(&mut d, 1420, 2100, 20, still(false)));
        // Up and straight back down within half a second: nothing.
        got.extend(both(&mut d, 2100, 2260, 20, turning(2100, 160, true)));
        got.extend(both(&mut d, 2260, 2360, 20, still(true)));
        got.extend(both(&mut d, 2360, 2520, 20, turning(2360, 160, false)));
        got.extend(both(&mut d, 2520, 3100, 20, still(false)));
        assert_eq!(got, vec![SessionTap::FaceDown]);
    }
}
