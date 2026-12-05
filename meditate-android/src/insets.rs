//! System window insets (status and navigation bar) in Slint logical
//! px, from `MeditateInsets`.

#![cfg(target_os = "android")]

use android_activity::AndroidApp;

/// `(top, bottom)`; None before the window is attached or on failure,
/// and the caller keeps its previous values.
pub fn get_insets(app: &AndroidApp) -> Option<(f32, f32)> {
    match crate::jni_call::call::<Vec<f32>>(app, &crate::kotlin::GET_INSETS, &[crate::jni_call::Arg::Ctx])?[..] {
        [top, bottom] => Some((top, bottom)),
        _ => None,
    }
}
