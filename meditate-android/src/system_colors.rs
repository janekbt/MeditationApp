//! The phone's Material 3 colour scheme (Android 14+), read from the
//! `android` package's `system_*` colour resources by name in one
//! Kotlin call, so the build needs no API 34 constants.

#![cfg(target_os = "android")]

use android_activity::AndroidApp;
use slint::Color;

use crate::MaterialSchemes;

/// `baseline` with the phone's roles, `None` below Android 14, when a
/// role is missing, or on a JNI failure (logged).
pub fn read(app: &AndroidApp, baseline: &MaterialSchemes) -> Option<MaterialSchemes> {
    if AndroidApp::sdk_version() < 34 {
        return None;
    }
    // Some roles share a resource: ask for each once.
    let mut names = crate::theme::SYSTEM_COLOR_NAMES.to_vec();
    names.sort_unstable();
    names.dedup();
    let argbs: Vec<i32> = crate::jni_call::call(
        app,
        &crate::kotlin::SYSTEM_COLORS,
        &[crate::jni_call::Arg::Ctx, crate::jni_call::Arg::Strs(&names)],
    )?;
    // 0: a role this phone doesn't have (the system colours are opaque).
    let colors: std::collections::HashMap<&str, i32> = names.iter().copied().zip(argbs).collect();
    crate::theme::system_schemes(baseline, |name| {
        colors.get(name).filter(|&&argb| argb != 0).map(|&argb| Color::from_argb_encoded(argb as u32))
    })
}
