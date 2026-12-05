//! The Nextcloud app password in the Android Keystore
//! (`MeditateKeychain`), the analogue of the Linux keyring. No
//! account-remove flow exists in either app, so there is no clear.

#![cfg(target_os = "android")]

use android_activity::AndroidApp;

use crate::jni_call::{call, Arg};
use crate::kotlin;

/// Store the app password for `url` and `username`; false on any
/// Keystore or file failure.
pub fn store_password(app: &AndroidApp, url: &str, username: &str, password: &str) -> bool {
    call(app, &kotlin::STORE_PASSWORD, &[Arg::Ctx, Arg::Str(url), Arg::Str(username), Arg::Str(password)])
        .unwrap_or(false)
}

/// The stored password; None when there is none, it belongs to
/// another account, or can't be decrypted: the caller asks again.
pub fn read_password(app: &AndroidApp, url: &str, username: &str) -> Option<String> {
    crate::jni_call::call_str(app, &kotlin::READ_PASSWORD, &[Arg::Ctx, Arg::Str(url), Arg::Str(username)])
}
