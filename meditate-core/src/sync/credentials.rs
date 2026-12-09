//! Sync-credentials validation + connection test.
//!
//! The Preferences → Data page's Save and Test Connection buttons run
//! near-identical validation chains over `(url, username, typed
//! password, stored password)`. The decisions — trim, reject empty,
//! fall back to keychain, enforce HTTPS — are portable; the keychain
//! access and the HTTP transport are shell-specific. These helpers own
//! the decision shape so every shell agrees on the rules.
//!
//! Pairs with `sync::settings` which owns the persisted account (URL,
//! username, sync-status timestamps). This module is concerned only
//! with what the user is currently typing, not what's already on disk.

use crate::sync::indicator::SyncFailureKey;
use crate::sync::{WebDav, WebDavError};

// ── Connection test ──────────────────────────────────────────────────

/// The Test button: one listing of the WebDAV root, cheap and without
/// a write. A failure is named as the sync status would name it, but a
/// 404, which here means a wrong address. The detail goes to the log.
pub fn test_connection_with<W: WebDav>(webdav: &W) -> Result<(), SyncFailureKey> {
    let result = webdav.list_collection("/");
    crate::diag::log("test_connection", &result.as_ref().map_or_else(ToString::to_string, |_| "ok".into()));
    result.map(drop).map_err(|e| match e {
        WebDavError::NotFound => SyncFailureKey::NotWebDavRoot,
        e => (&e).into(),
    })
}

/// `test_connection_with` against the server. Synchronous: callers run
/// it on a worker thread. Doesn't touch local state.
pub fn test_connection(url: &str, username: &str, password: &str) -> Result<(), SyncFailureKey> {
    test_connection_with(&crate::sync::HttpWebDav::new(url, username, password))
}

// ── Save/Test prep ──────────────────────────────────────────────────

/// Failure modes the Save and Test-Connection validation chains
/// surface. Shell maps each variant to its gettext toast. Save runs
/// Test's checks, so both can return every variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncSettingsError {
    EmptyUrl,
    EmptyUsername,
    /// URL scheme isn't `https://` (or a missing scheme entirely).
    /// HTTP would send the Basic-auth password in cleartext on every
    /// request — the auth header is just `base64(user:pw)` over the
    /// wire — so the sync layer refuses to attempt it. Shell maps
    /// this to a user-facing "URL must start with https://" toast.
    /// Test refuses it too: it would send the password in the clear.
    InsecureUrl,
    /// User left the password row empty AND no keychain entry
    /// exists for this URL and username — they need to type one in.
    NoPassword,
    /// Keychain access failed (D-Bus error, locked keyring, etc.).
    /// Shell logs the underlying error to diag before returning it;
    /// the toast just signals the user to try again.
    KeyringFailed,
    /// No keyring to keep the password safe (Linux only).
    NoKeyring,
}

/// A failed keyring call, as the apps report it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyringError {
    /// No keyring to keep the password safe (Linux only): in Flatpak no
    /// secret portal, or one that hands out an empty key (Phosh);
    /// outside it no Secret Service.
    NoKeyring,
    /// Any other failure (locked, dismissed); the text is for the log.
    Failed(String),
}

/// What the shell should do with the password row's contents after
/// the user taps Save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasswordAction {
    /// User left the password row empty and the keychain already
    /// holds one for this URL and username: leave it untouched.
    Keep,
    /// User typed a non-empty password — write it to the keychain.
    Store(String),
}

/// Resolved plan from a successful Save validation. Shell calls
/// `keychain::store_password` per `password` then
/// `set_nextcloud_account(url, username)` then `trigger_sync`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveSyncPlan {
    pub url: String,
    pub username: String,
    pub password: PasswordAction,
}

/// Validate the user's Save-button input: Test's checks, then whether
/// the typed password should be stored or the stored one kept. An
/// empty field with nothing stored for this URL and username is
/// `NoPassword`, so a changed URL can't leave sync without one. The
/// keychain write + DB update + `trigger_sync` ordering stays in the
/// shell (it owns the keychain transport + the threading model).
pub fn prepare_save(
    url: &str,
    username: &str,
    typed_password: &str,
    stored_password: impl FnOnce() -> std::result::Result<Option<String>, KeyringError>,
) -> std::result::Result<SaveSyncPlan, SyncSettingsError> {
    let creds = prepare_test(url, username, typed_password, stored_password)?;
    let password = if typed_password.is_empty() {
        PasswordAction::Keep
    } else {
        PasswordAction::Store(creds.password)
    };
    Ok(SaveSyncPlan { url: creds.url, username: creds.username, password })
}

/// Validated credentials ready for the `test_connection` call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credentials {
    pub url: String,
    pub username: String,
    pub password: String,
}

/// Validate the user's Test-Connection input. Trims url + username,
/// rejects empty and non-https, falls back to the keychain when typed
/// password is empty.
///
/// `stored_password` is the shell's keychain read, deferred behind a
/// closure so it only fires when actually needed (typed password
/// empty). `Ok(Some)` is a found entry, `Ok(None)` becomes
/// `NoPassword`, `NoKeyring` stays itself, any other `Err` becomes
/// `KeyringFailed`; the shell logs its cause.
pub fn prepare_test(
    url: &str,
    username: &str,
    typed_password: &str,
    stored_password: impl FnOnce() -> std::result::Result<Option<String>, KeyringError>,
) -> std::result::Result<Credentials, SyncSettingsError> {
    let url = url.trim();
    if url.is_empty() {
        return Err(SyncSettingsError::EmptyUrl);
    }
    // URL schemes are case-insensitive per RFC 3986; lowercase
    // before comparing so "HTTPS://…" and "Https://…" pass.
    if !url.to_ascii_lowercase().starts_with("https://") {
        return Err(SyncSettingsError::InsecureUrl);
    }
    let username = username.trim();
    if username.is_empty() {
        return Err(SyncSettingsError::EmptyUsername);
    }
    let password = if typed_password.is_empty() {
        match stored_password() {
            Ok(Some(p)) => p,
            Ok(None) => return Err(SyncSettingsError::NoPassword),
            Err(KeyringError::NoKeyring) => return Err(SyncSettingsError::NoKeyring),
            Err(KeyringError::Failed(_)) => return Err(SyncSettingsError::KeyringFailed),
        }
    } else {
        typed_password.to_string()
    };
    Ok(Credentials {
        url: url.to_string(),
        username: username.to_string(),
        password,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync::fake::AlwaysErrs;
    use crate::sync::FakeWebDav;

    #[test]
    fn the_connection_test_names_the_sync_reasons() {
        use SyncFailureKey as K;
        assert_eq!(test_connection_with(&FakeWebDav::new()), Ok(()));
        for (error, expected) in [
            (WebDavError::from_status(401, None, ""), K::Unauthorized),
            (WebDavError::from_status(404, None, ""), K::NotWebDavRoot),
            (WebDavError::from_status(503, None, "<html>"), K::Server(Some(503))),
            (WebDavError::Network("dns failed".into()), K::Network),
            (WebDavError::from_status(302, None, ""), K::Redirected),
        ] {
            assert_eq!(test_connection_with(&AlwaysErrs(error)), Err(expected));
        }
    }

    // ── prepare_save ────────────────────────────────────────────────

    #[test]
    fn prepare_save_rejects_empty_url() {
        assert_eq!(prepare_save("", "user", "pw", ok_none), Err(SyncSettingsError::EmptyUrl));
        assert_eq!(prepare_save("   ", "user", "pw", ok_none), Err(SyncSettingsError::EmptyUrl));
    }

    #[test]
    fn prepare_save_rejects_empty_username() {
        assert_eq!(
            prepare_save("https://nx.example", "", "pw", ok_none),
            Err(SyncSettingsError::EmptyUsername),
        );
        assert_eq!(
            prepare_save("https://nx.example", "  ", "pw", ok_none),
            Err(SyncSettingsError::EmptyUsername),
        );
    }

    #[test]
    fn prepare_save_rejects_http_url() {
        // Basic-auth over HTTP sends `base64(user:pw)` in cleartext
        // on every request — the sync layer refuses to attempt it.
        assert_eq!(
            prepare_save("http://nx.example", "user", "pw", ok_none),
            Err(SyncSettingsError::InsecureUrl),
        );
    }

    #[test]
    fn prepare_save_rejects_scheme_less_url() {
        // A typo without scheme would otherwise reach the HTTP client,
        // which infers http — also cleartext.
        assert_eq!(
            prepare_save("nx.example", "user", "pw", ok_none),
            Err(SyncSettingsError::InsecureUrl),
        );
    }

    #[test]
    fn prepare_save_rejects_non_http_schemes() {
        // Belt-and-braces: only https is accepted. ftp, file,
        // gemini, anything else gets the same insecure-url toast.
        assert_eq!(
            prepare_save("ftp://nx.example", "user", "pw", ok_none),
            Err(SyncSettingsError::InsecureUrl),
        );
    }

    #[test]
    fn prepare_save_accepts_https_url_case_insensitively() {
        // RFC 3986: URL schemes are case-insensitive.
        for scheme in ["https://", "HTTPS://", "Https://", "HttPs://"] {
            let url = format!("{scheme}nx.example");
            let plan = prepare_save(&url, "user", "pw", ok_none)
                .unwrap_or_else(|e| panic!("{url} should be accepted, got {e:?}"));
            assert_eq!(plan.username, "user");
        }
    }

    #[test]
    fn prepare_save_keep_when_password_empty() {
        let plan = prepare_save("https://nx.example", "user", "", || -> Result<Option<String>, KeyringError> {
            Ok(Some("stored".into()))
        })
        .unwrap();
        assert_eq!(plan.password, PasswordAction::Keep);
        assert_eq!(plan.url, "https://nx.example");
        assert_eq!(plan.username, "user");
    }

    #[test]
    fn prepare_save_store_when_password_present() {
        let plan = prepare_save("https://nx.example", "user", "secret", ok_none).unwrap();
        assert_eq!(plan.password, PasswordAction::Store("secret".into()));
    }

    #[test]
    fn prepare_save_trims_url_and_username() {
        let plan = prepare_save("  https://nx.example  ", "  user  ", "x", ok_none).unwrap();
        assert_eq!(plan.url, "https://nx.example");
        assert_eq!(plan.username, "user");
    }

    /// After fixing a URL typo with the password field left empty, Save
    /// said "saved" and every sync then failed for want of a password.
    #[test]
    fn prepare_save_needs_a_password_when_none_is_stored_for_the_account() {
        assert_eq!(
            prepare_save("https://nx.example", "user", "", ok_none),
            Err(SyncSettingsError::NoPassword),
        );
        assert_eq!(
            prepare_save("https://nx.example", "user", "", err_keyring),
            Err(SyncSettingsError::KeyringFailed),
        );
    }

    // ── prepare_test ────────────────────────────────────────────────

    /// Test sent the app password over plain http before Save refused it.
    #[test]
    fn prepare_test_refuses_http_before_reading_the_keyring() {
        assert_eq!(
            prepare_test("http://nx", "user", "pw", ok_none),
            Err(SyncSettingsError::InsecureUrl),
        );
        assert_eq!(
            prepare_test("http://nx", "user", "", || -> Result<Option<String>, KeyringError> {
                panic!("an http URL must not reach the keyring")
            }),
            Err(SyncSettingsError::InsecureUrl),
        );
    }

    fn ok_none() -> Result<Option<String>, KeyringError> { Ok(None) }
    fn err_keyring() -> Result<Option<String>, KeyringError> { Err(KeyringError::Failed("locked".into())) }

    #[test]
    fn prepare_test_rejects_empty_url() {
        assert_eq!(
            prepare_test("", "user", "pw", ok_none),
            Err(SyncSettingsError::EmptyUrl),
        );
    }

    #[test]
    fn prepare_test_rejects_empty_username() {
        assert_eq!(
            prepare_test("https://nx", "", "pw", ok_none),
            Err(SyncSettingsError::EmptyUsername),
        );
    }

    #[test]
    fn prepare_test_uses_typed_password_directly() {
        let creds = prepare_test(
            "https://nx", "user", "typed",
            || -> Result<Option<String>, KeyringError> {
                panic!("should not be called when typed_pw is non-empty")
            },
        ).unwrap();
        assert_eq!(creds.password, "typed");
    }

    #[test]
    fn prepare_test_falls_back_to_stored_password_when_typed_empty() {
        let creds = prepare_test(
            "https://nx", "user", "",
            || -> Result<Option<String>, KeyringError> {
                Ok(Some("from-keyring".into()))
            },
        ).unwrap();
        assert_eq!(creds.password, "from-keyring");
    }

    #[test]
    fn prepare_test_returns_no_password_when_typed_empty_and_keyring_empty() {
        assert_eq!(
            prepare_test("https://nx", "user", "", ok_none),
            Err(SyncSettingsError::NoPassword),
        );
    }

    #[test]
    fn prepare_test_returns_keyring_failed_on_keychain_error() {
        assert_eq!(
            prepare_test("https://nx", "user", "", err_keyring),
            Err(SyncSettingsError::KeyringFailed),
        );
    }

    /// Phosh's portal hands out an empty key: Save and Test say how to
    /// get a keyring instead of "unlock it".
    #[test]
    fn no_keyring_is_its_own_error() {
        let none = || -> Result<Option<String>, KeyringError> { Err(KeyringError::NoKeyring) };
        assert_eq!(prepare_test("https://nx", "user", "", none), Err(SyncSettingsError::NoKeyring));
        assert_eq!(prepare_save("https://nx", "user", "", none), Err(SyncSettingsError::NoKeyring));
    }
}
