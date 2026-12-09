//! Keep-screen-awake bridge (the Android analogue of GTK's
//! `gtk_application_inhibit`). Sets / clears the NativeActivity
//! window's `FLAG_KEEP_SCREEN_ON` through `MeditateScreen`. Driven from the
//! session lifecycle in `on_state_changed`: on when a session
//! starts in a mode whose `*_keep_screen_awake` setting is true,
//! off on every session-end path.

#![cfg(target_os = "android")]

use android_activity::AndroidApp;
use crate::jni_call::{call, Arg};
use crate::kotlin;

/// Add / clear the activity window's keep-screen-on flag.
/// Best-effort: a failure is logged and the session simply runs
/// without it.
pub fn set_keep_awake(app: &AndroidApp, on: bool) {
    call::<()>(app, &kotlin::SET_KEEP_AWAKE, &[Arg::Ctx, Arg::Bool(on)]);
}

/// Close the app's screen (the database error page's Quit).
pub fn finish(app: &AndroidApp) {
    let result = crate::jni_call::with_env(app, |env, activity| {
        env.call_method(activity, jni::jni_str!("finish"), jni::jni_sig!("()V"), &[])?;
        Ok(())
    });
    if let Err(e) = result {
        // Quit must never do nothing: end the process instead.
        meditate_core::log("screen", &format!("finish FAILED: {e:?}"));
        std::process::exit(0);
    }
}
