//! The Kotlin foreground service (`MeditateSessionService`), driven
//! by the AppState transitions in `ui.rs`: Idle → Active fires
//! `start(app)`, Active → Idle / Finished fires `stop(app)`. Each
//! call is best-effort: a failure is logged and the UI stays usable,
//! only without screen-off survival.

#![cfg(target_os = "android")]

use android_activity::AndroidApp;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::jni_call::{call, Arg};
use crate::kotlin;

/// Between `start` and `stop`: only then may the service hear the
/// Void-Controls switch, or it would start without a session.
static LIVE: AtomicBool = AtomicBool::new(false);

/// Start the foreground service. Called when AppState transitions
/// Idle → Active, with the notification's line before the first
/// buttons, its channel's name and description, in the app's language.
pub fn start(app: &AndroidApp, running: &str, channel: &str, channel_about: &str) {
    // A "Meditation complete" left from the last session is stale now.
    clear_complete(app);
    LIVE.store(true, Ordering::Relaxed);
    call::<()>(app, &kotlin::SERVICE_START, &[Arg::Ctx, Arg::Str(running), Arg::Str(channel), Arg::Str(channel_about)]);
}

/// Meditate's own Do Not Disturb rule on or off.
pub fn set_dnd(app: &AndroidApp, on: bool) {
    call::<()>(app, &kotlin::SET_DND, &[Arg::Ctx, Arg::Bool(on)]);
}

/// May the app turn Do Not Disturb on? False when the call fails.
pub fn dnd_access(app: &AndroidApp) -> bool {
    call::<bool>(app, &kotlin::DND_ACCESS, &[Arg::Ctx]).unwrap_or(false)
}

/// Open Android's page that grants Do Not Disturb access; false when
/// this phone has none.
pub fn ask_dnd_access(app: &AndroidApp) -> bool {
    call::<bool>(app, &kotlin::ASK_DND_ACCESS, &[Arg::Ctx]).unwrap_or(false)
}

/// Meditate's own Do Not Disturb rule needs Android 10.
pub fn dnd_supported() -> bool {
    AndroidApp::sdk_version() >= 29
}

/// Stop the foreground service. Called when AppState transitions
/// Active → Idle or Active → Finished.
pub fn stop(app: &AndroidApp) {
    LIVE.store(false, Ordering::Relaxed);
    call::<()>(app, &kotlin::SERVICE_STOP, &[Arg::Ctx]);
}

/// Stop a service left running by an earlier screen; starts none.
pub fn stop_leftover(app: &AndroidApp) {
    LIVE.store(false, Ordering::Relaxed);
    call::<()>(app, &kotlin::SERVICE_STOP_LEFTOVER, &[Arg::Ctx]);
}

/// Release the wake lock while the session is paused; the service
/// and its notification stay.
pub fn pause(app: &AndroidApp) {
    call::<()>(app, &kotlin::SERVICE_PAUSE, &[Arg::Ctx]);
}

/// Take the wake lock back on resume.
pub fn resume(app: &AndroidApp) {
    call::<()>(app, &kotlin::SERVICE_RESUME, &[Arg::Ctx]);
}

/// Turn the Void-Controls listener on or off in a live session's
/// service; nothing without one.
pub fn set_void_controls(app: &AndroidApp, on: bool) {
    if LIVE.load(Ordering::Relaxed) {
        call::<()>(app, &kotlin::VOID_CONTROLS, &[Arg::Ctx, Arg::Bool(on)]);
    }
}

/// Show the media control's buttons; the payload is built by
/// `ui::send_media_buttons`.
pub fn show_buttons(app: &AndroidApp, payload: &str) {
    call::<()>(app, &kotlin::SHOW_BUTTONS, &[Arg::Ctx, Arg::Str(payload)]);
}

/// Post the "Meditation complete" notification on its channel `channel`.
pub fn notify_complete(app: &AndroidApp, channel: &str, title: &str, body: &str) {
    call::<()>(app, &kotlin::NOTIFY_COMPLETE, &[Arg::Ctx, Arg::Str(channel), Arg::Str(title), Arg::Str(body)]);
}

/// Withdraw a "Meditation complete" notification, if one is showing.
pub fn clear_complete(app: &AndroidApp) {
    call::<()>(app, &kotlin::CLEAR_COMPLETE, &[Arg::Ctx]);
}
