//! Vibration through feedbackd's D-Bus API (org.sigxcpu.Feedback):
//! bells, phase cues and previews. Silent where feedbackd or a motor is
//! missing (a laptop).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::i18n::gettext;

use meditate_core::vibration::{build_master_envelope, split_into_chunks, MotorProfile};

/// Probe whether the device exposes feedbackd's `Haptic` interface:
/// `Vibrate(app_id, [])`, the documented stop, so it doesn't buzz. The
/// interface is exported only with a motor, so success means both.
/// `false` on any failure (no bus, no service on a laptop, no motor,
/// the 500 ms timeout). Auto-start is allowed so a phone whose
/// feedbackd starts lazily answers `true` on the first launch. Runs
/// once on a thread at startup (`MeditateApplication::has_haptic`).
pub fn probe_haptic() -> bool {
    let Ok(conn) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else {
        return false;
    };
    conn.call_sync(
        Some(FEEDBACKD), FEEDBACKD_PATH, HAPTIC, "Vibrate",
        Some(&vibrate_args(&[])), None, gio::DBusCallFlags::NONE, 500, gio::Cancellable::NONE,
    )
    .is_ok()
}

const FEEDBACKD: &str = "org.sigxcpu.Feedback";
const FEEDBACKD_PATH: &str = "/org/sigxcpu/Feedback";
const HAPTIC: &str = "org.sigxcpu.Feedback.Haptic";

/// `Haptic.Vibrate`'s `(s, a(du))`: the app id and its
/// (amplitude, duration_ms) segments; none is the documented stop.
fn vibrate_args(segments: &[(f64, u32)]) -> glib::Variant {
    (crate::config::APP_ID, segments.to_vec()).to_variant()
}

/// Send `segments` to feedbackd unless `cancelled` by then (also
/// after the bus lookup, which can take a main-loop pass: a replaced
/// pattern's late part must not override the new one, #77); a failure
/// only means no buzz.
async fn vibrate(segments: &[(f64, u32)], cancelled: impl Fn() -> bool) {
    if cancelled() {
        return;
    }
    let Ok(conn) = gio::bus_get_future(gio::BusType::Session).await else {
        return;
    };
    if cancelled() {
        return;
    }
    let _ = conn
        .call_future(
            Some(FEEDBACKD), FEEDBACKD_PATH, HAPTIC, "Vibrate",
            Some(&vibrate_args(segments)), None, gio::DBusCallFlags::NONE, -1,
        )
        .await;
}

/// Handle for an in-flight feedbackd vibration. `stop()`, and Drop
/// where something may play, fires `Vibrate(app_id, [])` to cancel:
/// feedbackd's documented stop. Spawned async on the GLib main context so the
/// caller never blocks waiting for DBus.
///
/// `cancel_on_drop` is false where nothing ever played (no haptics).
/// `disarm` also sets it false, used when this handle is being replaced by
/// a new `Vibrate(app_id, ...)` call from the same app, since
/// feedbackd already replaces in-flight patterns per-app on each
/// new Vibrate. Without disarm the cancel would race behind the
/// new pattern's call_future and silently kill it.
#[derive(Debug)]
pub struct PatternPlayback {
    cancel: Arc<AtomicBool>,
    cancel_on_drop: bool,
}

impl PatternPlayback {
    /// Why a preview of `shape` would play nothing, or `None` when it plays (#556).
    pub fn cant_play(app: &crate::application::MeditateApplication, shape: meditate_core::vibration::Shape) -> Option<String> {
        if !app.has_haptic() {
            Some(gettext("This device can't vibrate, so nothing plays"))
        } else if shape.plays_nothing() {
            Some(gettext("This pattern has nothing to play. Edit it, or pick another pattern."))
        } else {
            None
        }
    }

    /// Play a pattern's shape through feedbackd. Returns a handle
    /// whose Drop / stop() cancels mid-playback. No-op when
    /// `app.has_haptic()` is false: the laptop stays off the bus.
    pub fn play(
        app: &crate::application::MeditateApplication,
        shape: meditate_core::vibration::Shape,
    ) -> Self {
        let cancel = Arc::new(AtomicBool::new(false));
        // Nothing plays here, so nothing to stop when it goes.
        if !app.has_haptic() {
            return Self { cancel, cancel_on_drop: false };
        }
        // The kernel's machine name (the Flatpak sandbox reads it); none on a laptop.
        let machine = std::fs::read_to_string("/sys/devices/soc0/machine").unwrap_or_default();
        let master = build_master_envelope(shape, MotorProfile::for_machine(&machine));
        if master.is_empty() {
            // Dropped (session Stop, page left) it still stops the buzz
            // that played before it in its slot.
            return Self { cancel, cancel_on_drop: true };
        }
        // Each chunk fires at its start, shortly before the one before
        // it ends (equal deadlines run in order): feedbackd's per-app supersede swaps it in,
        // and the 200 ms overlap plays the same amplitude at the
        // swap, so it can't be felt.
        for (offset_ms, segments) in split_into_chunks(&master) {
            let cancel = cancel.clone();
            let fire = move || {
                if cancel.load(Ordering::Relaxed) { return; }
                glib::MainContext::default().spawn_local(async move {
                    vibrate(&segments, || cancel.load(Ordering::Relaxed)).await;
                });
            };
            glib::timeout_add_local_once(std::time::Duration::from_millis(u64::from(offset_ms)), fire);
        }

        Self { cancel, cancel_on_drop: true }
    }

    /// Skip the Drop cancel. Use when this handle is being replaced
    /// by another `Vibrate(...)` from the same app — feedbackd
    /// already supersedes per-app, so an explicit cancel here would
    /// race behind the replacement and silently kill it. Its later
    /// chunks are skipped, so they can't replace the new pattern.
    fn disarm(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel_on_drop = false;
    }

    /// Cancel the in-flight pattern. Sets the cancel flag (so the
    /// async task short-circuits if it hasn't fired the call yet) AND
    /// fires `Vibrate(app_id, [])` to stop any pattern feedbackd is
    /// already playing. Latency = one DBus round-trip (~10–30 ms).
    pub fn stop(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        glib::MainContext::default().spawn_local(vibrate(&[], || false));
    }
}

/// Put `new` in the slot of the playing vibration. A bell without
/// vibration (`None`) leaves the running one playing; a new one
/// supersedes it.
pub fn replace_playback(slot: &mut Option<PatternPlayback>, new: Option<PatternPlayback>) {
    let Some(new) = new else { return };
    if let Some(mut old) = slot.replace(new) {
        old.disarm();
    }
}

impl Drop for PatternPlayback {
    fn drop(&mut self) {
        if self.cancel_on_drop {
            self.stop();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn probe_haptic_returns_false_when_no_feedbackd_present() {
        // Smoke test: on the dev laptop there's no feedbackd service
        // exposing org.sigxcpu.Feedback.Haptic, so the probe must
        // return false gracefully — without panicking, without
        // blocking past the 500 ms timeout, and without an unhandled
        // DBus error escaping. This is the path every laptop user
        // hits at startup; the on-device "returns true" half of the
        // contract is verified in the on-device test pass (step 10).
        assert!(!probe_haptic());
    }

    #[test]
    fn vibrate_args_are_app_id_and_segments() {
        let args = vibrate_args(&[(0.5, 200), (1.0, 300)]);
        assert_eq!(args.type_().as_str(), "(sa(du))");
        let (app_id, segments) = args.get::<(String, Vec<(f64, u32)>)>().unwrap();
        assert_eq!(app_id, crate::config::APP_ID);
        assert_eq!(segments, [(0.5, 200), (1.0, 300)]);
    }

    /// Without haptics (a laptop; here the probe never ran) a played
    /// pattern's handle calls no D-Bus when it goes.
    #[test]
    fn a_pattern_that_never_played_sends_no_stop() {
        crate::gtk_test::run(|| {
            let app = crate::application::MeditateApplication::new();
            assert!(!app.has_haptic());
            let handle = PatternPlayback::play(&app, meditate_core::vibration::Shape { duration_ms: 1000, intensities: &[0.5, 1.0], chart_kind: crate::db::ChartKind::Bar });
            assert!(!handle.cancel_on_drop);
        });
    }

    /// A handle that never cancels on drop, so no test reaches DBus,
    /// and its cancel flag to look at.
    fn quiet_handle() -> (PatternPlayback, Arc<AtomicBool>) {
        let cancel = Arc::new(AtomicBool::new(false));
        (PatternPlayback { cancel: cancel.clone(), cancel_on_drop: false }, cancel)
    }

    /// Two bells at 10:00, one Vibration, one Sound: the sound-only
    /// bell dropped the running vibration (#127).
    #[test]
    fn a_bell_without_vibration_keeps_the_running_one() {
        let (running, cancel) = quiet_handle();
        let mut slot = Some(running);
        replace_playback(&mut slot, None);
        assert!(slot.is_some(), "still the running vibration");
        assert!(!cancel.load(Ordering::Relaxed));
    }

    /// A replaced long pattern kept sending its later parts over the
    /// new one (#77).
    #[test]
    fn a_replaced_pattern_sends_no_more_parts() {
        let (old, old_cancel) = quiet_handle();
        let (new, new_cancel) = quiet_handle();
        let mut slot = Some(old);
        replace_playback(&mut slot, Some(new));
        assert!(old_cancel.load(Ordering::Relaxed), "the old pattern's later parts are skipped");
        assert!(!new_cancel.load(Ordering::Relaxed));
    }
}
