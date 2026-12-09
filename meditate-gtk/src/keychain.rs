//! Storage of the Nextcloud app-password in the user's keyring via the
//! `oo7` crate: inside Flatpak only the file keyring the secret portal's
//! key encrypts (the app may not talk to the Secret Service there),
//! outside it the Secret Service over D-Bus. Nothing else: without
//! one, the password is not kept and the user is told how to get a
//! keyring (#387).

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::sync::{Mutex, OnceLock, PoisonError};

use meditate_core::sync::credentials::KeyringError;

const SCHEMA: &str = "io.github.janekbt.Meditate.NextcloudSync";
const ATTR_URL: &str = "url";
const ATTR_USER: &str = "username";

/// The key file and keyring file older releases wrote next to each
/// other when the portal had no key (Phosh). A key beside the data it
/// locks protects nothing, so they go unread; the user enters the
/// password again.
const OLD_KEY_FILES: [&str; 2] = ["nextcloud-sync.keyring", "nextcloud-sync.master"];

/// The shortest portal key taken as a key. Phosh's portal hands out an
/// empty one, and oo7 0.7 would encrypt the password with it.
const MIN_PORTAL_KEY_LEN: usize = 4;

pub type Result<T> = std::result::Result<T, KeyringError>;

fn failed(e: impl std::fmt::Display) -> KeyringError {
    KeyringError::Failed(format!("keychain: {e}"))
}

/// Global tokio runtime driving oo7's async D-Bus / file-backend work.
fn rt() -> &'static tokio::runtime::Runtime {
    static R: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    R.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("create tokio runtime for oo7 (keychain)")
    })
}

fn attributes<'a>(url: &'a str, username: &'a str) -> HashMap<&'a str, &'a str> {
    let mut attrs = HashMap::with_capacity(3);
    attrs.insert(oo7::XDG_SCHEMA_ATTRIBUTE, SCHEMA);
    attrs.insert(ATTR_URL, url);
    attrs.insert(ATTR_USER, username);
    attrs
}

// ── Public API: blocking, so call it off the main thread ────────────────────

pub fn store_password(url: &str, username: &str, password: &str) -> Result<()> {
    let label = format!("Meditate sync — {username} on {url}");
    with_keyring(&Op::Store { label: &label, secret: password.as_bytes() }, &attributes(url, username)).map(drop)
}

pub fn read_password(url: &str, username: &str) -> Result<Option<String>> {
    with_keyring(&Op::Read, &attributes(url, username))
}

/// What a call does with the item of `attrs`.
enum Op<'a> {
    Store { label: &'a str, secret: &'a [u8] },
    Read,
}

impl Op<'_> {
    /// `self` on the item of `attrs`: a read's password; `None` after a store.
    async fn run(&self, keyring: &oo7::Keyring, attrs: &HashMap<&str, &str>) -> oo7::Result<Option<String>> {
        keyring.unlock().await?;
        match *self {
            Op::Store { label, secret } => keyring.create_item(label, attrs, secret, true).await.map(|()| None),
            Op::Read => {
                let Some(item) = keyring.search_items(attrs).await?.into_iter().next() else { return Ok(None) };
                // Not UTF-8 as a file IO error, the closest oo7 variant.
                String::from_utf8(item.secret().await?.to_vec()).map(Some).map_err(|_| {
                    oo7::file::Error::Io(std::io::Error::new(
                        std::io::ErrorKind::InvalidData,
                        "stored password is not valid UTF-8",
                    ))
                    .into()
                })
            }
        }
    }
}

/// One keyring call at a time, on the process's one opened keyring
/// (a D-Bus connection, or the loaded file keyring; never a password).
/// The lock is held for the whole call: never two copies of a file
/// keyring (each keeps its items in memory, so a second would read
/// stale), and a call waits for an open unlock prompt rather than
/// raising a second one. Every caller is off the main thread.
fn with_keyring(op: &Op, attrs: &HashMap<&str, &str>) -> Result<Option<String>> {
    static KEPT: OnceLock<Mutex<Option<oo7::Keyring>>> = OnceLock::new();
    let mut kept = KEPT
        .get_or_init(|| {
            forget_old_key_files(&crate::data_dir());
            Mutex::new(None)
        })
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    rt().block_on(run(&mut kept, open_keyring, op, attrs))
}

/// `op` on the kept keyring, or on one `open` opens; a failed call
/// drops it, so the next opens a fresh one.
async fn run<F: Future<Output = Result<oo7::Keyring>>>(
    kept: &mut Option<oo7::Keyring>,
    open: impl Fn() -> F,
    op: &Op<'_>,
    attrs: &HashMap<&str, &str>,
) -> Result<Option<String>> {
    let was_kept = kept.is_some();
    let keyring = match kept.take() {
        Some(k) => k,
        None => open().await?,
    };
    let (keyring, result) = match op.run(&keyring, attrs).await {
        // A kept connection may be stale (the keyring daemon restarted):
        // once more on a fresh one.
        Err(e) if was_kept && retry_on_fresh(&e) => {
            meditate_core::log("keychain", &format!("kept connection failed ({e}); opening a fresh one"));
            let fresh = open().await?;
            let result = op.run(&fresh, attrs).await;
            (fresh, result)
        }
        result => (keyring, result),
    };
    let v = result.map_err(failed)?;
    *kept = Some(keyring);
    Ok(v)
}

/// The keyring: inside Flatpak the portal's, else the Secret Service.
async fn open_keyring() -> Result<oo7::Keyring> {
    if oo7::ashpd::is_sandboxed() {
        // oo7 asks the portal again: its keyring file's path is private.
        open_portal(oo7::Secret::sandboxed().await, |_| oo7::Keyring::sandboxed()).await
    } else {
        oo7::Keyring::host().await.map_err(|e| if no_secret_service(&e) { KeyringError::NoKeyring } else { failed(e) })
    }
}

/// `open` the portal's keyring when `key` may lock the password. No
/// portal, or an empty key (Phosh's), is no keyring: oo7 0.7 would lock
/// the password with an empty key. Any other portal failure may pass
/// (a portal still starting at login): try again.
async fn open_portal<F: Future<Output = oo7::Result<oo7::Keyring>>>(
    key: std::result::Result<oo7::Secret, oo7::file::Error>,
    open: impl FnOnce(oo7::Secret) -> F,
) -> Result<oo7::Keyring> {
    match key {
        Ok(key) if key.len() >= MIN_PORTAL_KEY_LEN => open(key).await.map_err(failed),
        Ok(key) => {
            meditate_core::log("keychain", &format!("the portal's key is {} bytes: no keyring", key.len()));
            Err(KeyringError::NoKeyring)
        }
        Err(e) if no_portal(&e) => {
            meditate_core::log("keychain", &format!("{e}: no keyring"));
            Err(KeyringError::NoKeyring)
        }
        Err(e) => Err(failed(e)),
    }
}

/// Whether the desktop has no secret portal, or no portal service at all.
fn no_portal(e: &oo7::file::Error) -> bool {
    use oo7::ashpd::Error;
    matches!(e, oo7::file::Error::Portal(Error::PortalNotFound(_)))
        || matches!(e, oo7::file::Error::Portal(Error::Zbus(z)) if not_on_the_bus(z))
}

/// Whether opening failed because no Secret Service runs.
fn no_secret_service(err: &oo7::Error) -> bool {
    use oo7::dbus::{Error, ServiceError};
    matches!(err, oo7::Error::DBus(Error::ZBus(e) | Error::Service(ServiceError::ZBus(e))) if not_on_the_bus(e))
}

/// Whether the service a call went to isn't there: nobody owns its
/// name, or there is no session bus at all.
fn not_on_the_bus(e: &oo7::zbus::Error) -> bool {
    use oo7::zbus::fdo::Error as Fdo;
    match e {
        oo7::zbus::Error::FDO(f) => matches!(**f, Fdo::ServiceUnknown(_) | Fdo::NameHasNoOwner(_)),
        // No session bus: its socket is missing or refuses.
        oo7::zbus::Error::InputOutput(e) => {
            matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused)
        }
        _ => false,
    }
}

/// Delete the key files of older releases in `dir`, unread (on the
/// process's first keyring use).
fn forget_old_key_files(dir: &Path) {
    for name in OLD_KEY_FILES {
        match std::fs::remove_file(dir.join(name)) {
            Ok(()) => meditate_core::log("keychain", &format!("deleted the old {name}")),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => meditate_core::log("keychain", &format!("couldn't delete the old {name}: {e}")),
        }
    }
}

/// Whether a failed call on a kept connection is tried once more on a
/// fresh one: a D-Bus failure (a restarted daemon answers the old
/// session with `NoSession`), but not the user's answer to the unlock
/// prompt, which must not be asked again; and a kept file keyring
/// whose file changed on disk (a restored backup), which a fresh copy
/// reads. Any other file keyring error comes back the same.
fn retry_on_fresh(err: &oo7::Error) -> bool {
    use oo7::dbus::{Error, ServiceError};
    match err {
        oo7::Error::DBus(e) => !matches!(e, Error::Dismissed | Error::Service(ServiceError::IsLocked(_))),
        oo7::Error::File(e) => matches!(**e, oo7::file::Error::TargetFileChanged(_)),
    }
}

#[cfg(test)]
mod tests {
    //! Tests for what runs without a Secret Service or portal: the key
    //! check, error classification, the old files, and calls on a file
    //! keyring. The round-trips through a real keyring:
    //! `examples/keychain_smoke.rs`.

    use super::*;
    use oo7::file::Error as FileError;

    /// Phosh's portal hands out an empty key; oo7 0.7 would lock the
    /// password with it, which protects nothing. No portal is no keyring
    /// too: the app may only use the portal. Another portal failure
    /// may pass, so it says "try again".
    #[test]
    fn an_empty_portal_key_is_no_keyring() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keyring.keyring");
        let open = |key| oo7::Keyring::sandboxed_with_path(&path, key);
        let no_portal = oo7::ashpd::Error::PortalNotFound(oo7::zbus::names::OwnedInterfaceName::try_from("org.freedesktop.portal.Secret").unwrap());
        for key in [Ok(oo7::Secret::blob([])), Ok(oo7::Secret::blob([7, 7, 7])), Err(FileError::Portal(no_portal))] {
            assert_eq!(rt().block_on(open_portal(key, open)).err(), Some(KeyringError::NoKeyring));
        }
        let no_portal_service = FileError::Portal(oo7::ashpd::Error::Zbus(oo7::zbus::Error::FDO(Box::new(
            oo7::zbus::fdo::Error::ServiceUnknown("org.freedesktop.portal.Desktop".into()),
        ))));
        assert_eq!(rt().block_on(open_portal(Err(no_portal_service), open)).err(), Some(KeyringError::NoKeyring));
        let failing = FileError::Portal(oo7::ashpd::Error::Response(oo7::ashpd::desktop::ResponseError::Other));
        assert!(matches!(rt().block_on(open_portal(Err(failing), open)).err(), Some(KeyringError::Failed(_))));
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "no file holds a password or a key");
        assert!(rt().block_on(open_portal(Ok(oo7::Secret::blob([7; 64])), open)).is_ok(), "a real key opens the keyring");
    }

    /// Outside Flatpak with no keyring daemon, the bus answers that no
    /// one owns the Secret Service name; without a session bus its
    /// socket is missing.
    #[test]
    fn no_secret_service_on_the_bus_is_no_keyring() {
        use oo7::dbus::Error as DBusError;
        use oo7::zbus::fdo::Error as Fdo;
        let zbus = |e: oo7::zbus::Error| oo7::Error::DBus(DBusError::ZBus(e));
        let fdo = |f: Fdo| zbus(oo7::zbus::Error::FDO(Box::new(f)));
        assert!(no_secret_service(&fdo(Fdo::ServiceUnknown("org.freedesktop.secrets".into()))));
        assert!(no_secret_service(&fdo(Fdo::NameHasNoOwner("org.freedesktop.secrets".into()))));
        let io = |kind| zbus(oo7::zbus::Error::InputOutput(std::sync::Arc::new(std::io::Error::from(kind))));
        assert!(no_secret_service(&io(std::io::ErrorKind::NotFound)), "no session bus socket");
        assert!(no_secret_service(&io(std::io::ErrorKind::ConnectionRefused)));
        assert!(!no_secret_service(&io(std::io::ErrorKind::PermissionDenied)));
        assert!(!no_secret_service(&fdo(Fdo::AccessDenied("no".into()))));
        assert!(!no_secret_service(&oo7::Error::DBus(DBusError::Dismissed)));
    }

    /// Older releases kept the password in a file keyring with its key
    /// beside it. The process's first keyring use deletes both unread;
    /// the password then lives only in the keyring, so the next sync
    /// asks for it (core's `a_missing_password_offers_only_enter_password`).
    #[test]
    fn the_old_key_files_are_deleted_unread() {
        let dir = tempfile::tempdir().unwrap();
        for name in OLD_KEY_FILES {
            std::fs::write(dir.path().join(name), b"old").unwrap();
        }
        forget_old_key_files(dir.path());
        for name in OLD_KEY_FILES {
            assert!(!dir.path().join(name).exists(), "{name}");
        }
        forget_old_key_files(dir.path()); // already gone: no error
    }

    /// A stored password reads back, on the kept keyring and a new one.
    #[test]
    fn a_stored_password_reads_back() {
        let dir = tempfile::tempdir().unwrap();
        let keyring = dir.path().join("keyring.keyring");
        let open = || async { oo7::Keyring::sandboxed_with_path(&keyring, oo7::Secret::blob([7; 64])).await.map_err(failed) };
        let attrs = attributes("https://nc.example/", "janek");
        let mut kept = None;
        rt().block_on(run(&mut kept, open, &Op::Store { label: "test", secret: b"app-password" }, &attrs)).unwrap();
        assert!(kept.is_some(), "the keyring stays open");
        assert_eq!(rt().block_on(run(&mut kept, open, &Op::Read, &attrs)), Ok(Some("app-password".into())));
        assert_eq!(rt().block_on(run(&mut None, open, &Op::Read, &attrs)), Ok(Some("app-password".into())));
    }

    /// A failed call on a kept connection is tried once more on a fresh
    /// one (a restarted keyring daemon answers the old session with
    /// `NoSession`), except when the user answered the unlock prompt:
    /// a dismissed or still locked keyring must not ask a second time.
    #[test]
    fn a_kept_connection_is_retried_unless_the_user_answered() {
        use oo7::dbus::{Error as DBusError, ServiceError};
        for retried in [
            DBusError::Service(ServiceError::NoSession("old".into())),
            DBusError::Service(ServiceError::NoSuchObject("old".into())),
            DBusError::ZBus(oo7::zbus::Error::Failure("gone".into())),
        ] {
            assert!(retry_on_fresh(&oo7::Error::DBus(retried)));
        }
        assert!(retry_on_fresh(&FileError::TargetFileChanged("restored".into()).into()));
        assert!(!retry_on_fresh(&oo7::Error::DBus(DBusError::Dismissed)));
        assert!(!retry_on_fresh(&oo7::Error::DBus(DBusError::Service(ServiceError::IsLocked("login".into())))));
        assert!(!retry_on_fresh(&FileError::IncorrectSecret.into()), "a fresh copy fails the same");
    }

    // ── Schema / attributes ─────────────────────────────────────────────────

    #[test]
    fn schema_constant_namespaces_to_our_app_id() {
        // Renaming this orphans every keyring item the user has stored
        // — tripping a cheap test is much better than the user
        // discovering it the next time they open the app.
        assert_eq!(SCHEMA, "io.github.janekbt.Meditate.NextcloudSync");
    }

    #[test]
    fn attributes_includes_schema_url_and_username() {
        let attrs = attributes("https://nc.example/", "janek");
        assert_eq!(attrs.get(oo7::XDG_SCHEMA_ATTRIBUTE), Some(&SCHEMA));
        assert_eq!(attrs.get(ATTR_URL), Some(&"https://nc.example/"));
        assert_eq!(attrs.get(ATTR_USER), Some(&"janek"));
        assert_eq!(attrs.len(), 3, "no stray attributes leak into search keys");
    }

    #[test]
    fn attribute_keys_are_stable_strings() {
        // Renaming either of these orphans existing items; pin the
        // wire names in a test.
        assert_eq!(ATTR_URL, "url");
        assert_eq!(ATTR_USER, "username");
    }
}
