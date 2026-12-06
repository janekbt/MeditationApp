//! Storage of the Nextcloud app-password in the user's freedesktop
//! Secret Service via the `oo7` crate. Hybrid two-path design:
//!
//! 1. Try `oo7::Keyring::new()` first. Outside flatpak that's the
//!    Secret Service over D-Bus; inside flatpak with a working
//!    `org.freedesktop.portal.Secret` backend (e.g. xdg-desktop-portal-
//!    gnome on a regular GNOME desktop), oo7 uses a portal-derived
//!    master key to encrypt a sandboxed file keyring. Both are the
//!    "proper" paths.
//!
//! 2. If that fails specifically with the file-backend's
//!    `WeakKey(PasswordTooShort)` signal — the case where the portal
//!    is registered but no backend is wired up to actually fulfil
//!    `RetrieveSecret`, so it returns 0 bytes (Phosh on PureOS as of
//!    2026-04 — `xdg-desktop-portal-gtk` doesn't implement Secret) —
//!    fall back to a self-keyed file backend. We generate a random
//!    32-byte master key on first use, store it in our flatpak data
//!    dir alongside the encrypted keyring file. That gets us a
//!    flatpak-isolated keyring that works without depending on host
//!    packages.
//!
//! Honest threat-model note for the fallback: the master key sits
//! next to the encrypted data in the same flatpak-private directory.
//! An attacker with read access to that dir can grab both and recover
//! the password — the encryption mostly buys protection against
//! accidental exposure (backup tools that snapshot one file but not
//! the other, casual file inspection). Real at-rest protection comes
//! from filesystem permissions plus flatpak's per-app data isolation.
//! That's the same model gnome-keyring's "login" keyring uses on
//! systems where PAM doesn't unlock it (which is the case on Phosh
//! today anyway), so we're not losing real security on this platform
//! relative to the "proper" portal path.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

const SCHEMA: &str = "io.github.janekbt.Meditate.NextcloudSync";
const ATTR_URL: &str = "url";
const ATTR_USER: &str = "username";

/// Filename of the encrypted keyring within our flatpak data dir.
const SELF_KEYED_KEYRING_FILENAME: &str = "nextcloud-sync.keyring";
/// Filename of the master key file alongside the keyring. Stored
/// verbatim (32 random bytes); the `Keyring::load` call uses it as
/// the HKDF input for AES-CBC + HMAC.
const SELF_KEYED_MASTER_FILENAME: &str = "nextcloud-sync.master";

/// An oo7 / Secret Service / file-backend failure. The text is opaque:
/// callers put it in the diagnostics log, they don't act on it.
#[derive(Debug)]
pub struct KeychainError(String);

impl fmt::Display for KeychainError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "keychain: {}", self.0)
    }
}

impl std::error::Error for KeychainError {}

impl From<oo7::Error> for KeychainError {
    fn from(e: oo7::Error) -> Self { Self(e.to_string()) }
}

impl From<oo7::file::Error> for KeychainError {
    fn from(e: oo7::file::Error) -> Self { Self(e.to_string()) }
}

impl From<std::io::Error> for KeychainError {
    fn from(e: std::io::Error) -> Self { Self(format!("io: {e}")) }
}

pub type Result<T> = std::result::Result<T, KeychainError>;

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
    with_backend(true, &Op::Store { label: &label, secret: password.as_bytes() }, &attributes(url, username)).map(drop)
}

pub fn read_password(url: &str, username: &str) -> Result<Option<String>> {
    with_backend(false, &Op::Read, &attributes(url, username))
}

/// What a call does with the item of `attrs`.
enum Op<'a> {
    Store { label: &'a str, secret: &'a [u8] },
    Read,
}

/// One keyring call at a time, on the process's one `Keychain`. The
/// lock is held for the whole call: one connection, never two copies of
/// a file keyring (each keeps its items in memory, so a second would
/// read stale), and a call waits for an open unlock prompt rather than
/// raising a second one. Every caller is off the main thread.
fn with_backend(may_fall_back: bool, op: &Op, attrs: &HashMap<&str, &str>) -> Result<Option<String>> {
    static KEYCHAIN: OnceLock<Mutex<Keychain>> = OnceLock::new();
    let mut keychain = KEYCHAIN
        .get_or_init(|| Mutex::new(Keychain::new(crate::data_dir())))
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    rt().block_on(keychain.run(may_fall_back, open_portal, op, attrs))
}

/// Search + secret-read against one backend.
async fn read_one_secret(
    backend: &Backend,
    attrs: &HashMap<&str, &str>,
) -> std::result::Result<Option<String>, oo7::Error> {
    let items = backend.search_items(attrs).await?;
    let Some(item) = items.into_iter().next() else { return Ok(None); };
    let secret = item.secret().await?;
    let utf8 = String::from_utf8(secret.to_vec()).map_err(|_| {
        // "Not valid UTF-8" as a synthetic file IO error, the closest
        // oo7 variant, rather than a variant for a very unlikely path.
        oo7::Error::File(oo7::file::Error::Io(
            std::io::Error::new(std::io::ErrorKind::InvalidData,
                                "stored password is not valid UTF-8")))
    })?;
    Ok(Some(utf8))
}

// ── Backend choice with deferred fallback ───────────────────────────────────
//
// `oo7::Keyring::new()` succeeds with a 0-byte portal key on Phosh —
// the WeakKey/PasswordTooShort signal only surfaces when we actually
// try to encrypt/decrypt. So the fallback decision can't happen at
// open time; it happens on the first operation that touches the
// master key.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BackendChoice {
    Undecided,
    Portal,
    SelfKeyed,
}

/// The keyring as this process uses it. Keeps only the opened
/// backend (a D-Bus connection, or the loaded file keyring), never a
/// password; any failed call drops it, so the next opens a fresh one.
struct Keychain {
    dir: PathBuf,
    choice: BackendChoice,
    open: Option<Backend>,
}

impl Keychain {
    fn new(dir: PathBuf) -> Self {
        Self { dir, choice: BackendChoice::Undecided, open: None }
    }

    fn master_path(&self) -> PathBuf { self.dir.join(SELF_KEYED_MASTER_FILENAME) }

    async fn run<F: Future<Output = Result<Backend>>>(
        &mut self,
        may_fall_back: bool,
        portal: impl Fn() -> F,
        op: &Op<'_>,
        attrs: &HashMap<&str, &str>,
    ) -> Result<Option<String>> {
        let kept = self.open.take();
        let was_kept = kept.is_some();
        let backend = match kept {
            Some(b) => b,
            None => self.open_chosen(may_fall_back, portal()).await?,
        };
        let err = match backend.run(op, attrs).await {
            Ok(v) => {
                self.keep(backend);
                return Ok(v);
            }
            Err(e) => e,
        };
        drop(backend);
        let second = if oo7_error_is_weak_key(&err) {
            // The portal opened but its key is unusable (Phosh): every
            // call, a read too, moves to the own key file for good.
            meditate_core::log(
                "keychain",
                &format!("portal returned unusable master key ({err}); falling back to self-keyed file backend"),
            );
            self.choice = BackendChoice::SelfKeyed;
            self.open_self_keyed().await?
        } else if was_kept && retry_on_fresh(&err) {
            // A kept connection may be stale (the keyring daemon
            // restarted): once more on a fresh one. Never onto the own
            // key file: a daemon still starting must not move us there.
            meditate_core::log("keychain", &format!("kept connection failed ({err}); opening a fresh one"));
            self.open_chosen(false, portal()).await?
        } else {
            return Err(err.into());
        };
        let v = second.run(op, attrs).await?;
        self.keep(second);
        Ok(v)
    }

    fn keep(&mut self, backend: Backend) {
        self.choice = match backend {
            Backend::Portal(_) => BackendChoice::Portal,
            Backend::SelfKeyed(_) => BackendChoice::SelfKeyed,
        };
        self.open = Some(backend);
    }

    /// The backend chosen before; undecided, the portal/D-Bus path.
    ///
    /// The master file on disk is the choice of an earlier run: with
    /// it, the password sits in the self-keyed store, and the (empty)
    /// portal store would answer "no password".
    ///
    /// `may_fall_back`: only a store may move to the self-keyed file
    /// when the portal/D-Bus won't open, and only before it worked in
    /// this run. A read that did (one cancelled unlock prompt is enough)
    /// created the master file, and every later launch then read that
    /// empty store instead of the keyring holding the password.
    async fn open_chosen(
        &mut self,
        may_fall_back: bool,
        portal: impl Future<Output = Result<Backend>>,
    ) -> Result<Backend> {
        if self.choice == BackendChoice::SelfKeyed
            || (self.choice == BackendChoice::Undecided && self.master_path().exists())
        {
            self.choice = BackendChoice::SelfKeyed;
            return self.open_self_keyed().await;
        }
        match portal.await {
            Ok(b) => Ok(b),
            // Once the keyring worked in this run, a failed open is a
            // passing hitch (a daemon restarting), not a reason to move.
            Err(e) if !may_fall_back || self.choice == BackendChoice::Portal => Err(e),
            Err(e) => {
                meditate_core::log("keychain", &format!("portal/D-Bus open failed ({e}); using self-keyed file backend"));
                self.choice = BackendChoice::SelfKeyed;
                self.open_self_keyed().await
            }
        }
    }

    async fn open_self_keyed(&self) -> Result<Backend> {
        let secret = load_or_create_master_key(&self.master_path())?;
        let keyring = self.dir.join(SELF_KEYED_KEYRING_FILENAME);
        Ok(Backend::SelfKeyed(oo7::file::Keyring::load(&keyring, secret).await?))
    }
}

/// Typed classifier — runs against the original `oo7::Error` BEFORE
/// any string conversion strips the variant info. Catches every
/// `WeakKey` sub-variant.
fn oo7_error_is_weak_key(err: &oo7::Error) -> bool {
    matches!(err, oo7::Error::File(oo7::file::Error::WeakKey(_)))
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
        oo7::Error::File(e) => matches!(e, oo7::file::Error::TargetFileChanged(_)),
    }
}

/// Both backends behind the same surface.
enum Backend {
    Portal(oo7::Keyring),
    SelfKeyed(oo7::file::Keyring),
}

impl Backend {
    /// `op` on the item of `attrs`: a read's password; `None` after a store.
    async fn run(&self, op: &Op<'_>, attrs: &HashMap<&str, &str>) -> std::result::Result<Option<String>, oo7::Error> {
        match *op {
            Op::Store { label, secret } => self.create_item(label, attrs, secret).await.map(|()| None),
            Op::Read => read_one_secret(self, attrs).await,
        }
    }

    /// Store `secret`, replacing an item with the same attributes.
    async fn create_item(&self, label: &str, attrs: &HashMap<&str, &str>, secret: &[u8])
        -> std::result::Result<(), oo7::Error>
    {
        match self {
            Backend::Portal(kr) => {
                kr.unlock().await?;
                kr.create_item(label, attrs, secret, true).await
            }
            Backend::SelfKeyed(kr) => {
                kr.create_item(label, attrs, secret, true).await
                    .map(|_item| ())
                    .map_err(oo7::Error::File)
            }
        }
    }

    async fn search_items(&self, attrs: &HashMap<&str, &str>)
        -> std::result::Result<Vec<BackendItem>, oo7::Error>
    {
        match self {
            Backend::Portal(kr) => {
                kr.unlock().await?;
                Ok(kr.search_items(attrs).await?
                    .into_iter().map(BackendItem::Portal).collect())
            }
            Backend::SelfKeyed(kr) => {
                Ok(kr.search_items(attrs).await
                    .map_err(oo7::Error::File)?
                    .into_iter().map(BackendItem::SelfKeyed).collect())
            }
        }
    }
}

enum BackendItem {
    Portal(oo7::Item),
    SelfKeyed(oo7::file::Item),
}

impl BackendItem {
    async fn secret(&self) -> std::result::Result<oo7::Secret, oo7::Error> {
        match self {
            BackendItem::Portal(item) => item.secret().await,
            BackendItem::SelfKeyed(item) => Ok(item.secret()),
        }
    }
}

async fn open_portal() -> Result<Backend> {
    Ok(Backend::Portal(oo7::Keyring::new().await?))
}

/// Load the master-key file at `path`, or create it (32 random bytes,
/// mode 0600, parent directory created if missing) on first call.
/// Subsequent calls read the same bytes — that's how the file keyring
/// stays decryptable across app restarts.
fn load_or_create_master_key(path: &Path) -> Result<oo7::Secret> {
    if path.exists() {
        let bytes = std::fs::read(path)?;
        return Ok(oo7::Secret::from(bytes));
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let secret = oo7::Secret::random()
        .map_err(|e| KeychainError(format!("getrandom: {e}")))?;
    write_secret_file(path, secret.as_bytes())?;
    Ok(secret)
}

/// Atomic-ish write of secret bytes with mode 0600. Fails if the file
/// already exists — the caller is supposed to have checked that, and a
/// race here would corrupt the existing key.
fn write_secret_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    //! Tests for what runs without a Secret Service or D-Bus session:
    //! the backend choice, error classification and the key file. The
    //! round-trips through a real keyring: `examples/keychain_smoke.rs`.

    use super::*;
    use oo7::file::{Error as FileError, WeakKeyError};

    /// One failed keyring open on a read (a cancelled unlock prompt is
    /// enough) created the app's own key file, and from then on every
    /// launch read that empty file instead of the keyring.
    #[test]
    fn only_a_store_may_fall_back_to_the_own_key_file() {
        let dir = tempfile::tempdir().unwrap();
        let refused = || async { Err(KeychainError("no portal".into())) };
        let attrs = attributes("https://nc.example/", "janek");
        let mut keychain = Keychain::new(dir.path().to_path_buf());
        assert!(rt().block_on(keychain.run(false, refused, &Op::Read, &attrs)).is_err(), "a read fails");
        assert!(!keychain.master_path().exists(), "no key file of our own");

        let store = Op::Store { label: "test", secret: b"app-password" };
        rt().block_on(keychain.run(true, refused, &store, &attrs)).unwrap();
        assert!(keychain.master_path().exists(), "a store moves to the own key file");
        assert!(matches!(keychain.open, Some(Backend::SelfKeyed(_))), "and keeps it open");

        // A keyring that worked in this run: a store doesn't move away.
        let mut worked = Keychain::new(dir.path().join("worked"));
        worked.choice = BackendChoice::Portal;
        assert!(rt().block_on(worked.run(true, refused, &store, &attrs)).is_err());
        assert!(!worked.master_path().exists(), "a store after the keyring worked stays with it");

        // The next launch reads the own key file without asking the portal.
        let mut next = Keychain::new(dir.path().to_path_buf());
        let read = rt().block_on(next.run(false, refused, &Op::Read, &attrs)).unwrap();
        assert_eq!((read.as_deref(), next.choice), (Some("app-password"), BackendChoice::SelfKeyed));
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
        assert!(retry_on_fresh(&oo7::Error::File(FileError::TargetFileChanged("restored".into()))));
        assert!(!retry_on_fresh(&oo7::Error::DBus(DBusError::Dismissed)));
        assert!(!retry_on_fresh(&oo7::Error::DBus(DBusError::Service(ServiceError::IsLocked("login".into())))));
        assert!(!retry_on_fresh(&oo7::Error::File(FileError::IncorrectSecret)), "a fresh copy fails the same");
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

    #[test]
    fn keychain_error_display_is_descriptive() {
        let err = KeychainError("D-Bus connection refused".to_string());
        assert_eq!(err.to_string(), "keychain: D-Bus connection refused");
    }

    // ── Backend-selection classifier ────────────────────────────────────────

    #[test]
    fn oo7_error_is_weak_key_matches_password_too_short() {
        // The exact case we hit on Phosh: portal call succeeds at the
        // protocol level but returns 0 bytes, oo7's file backend
        // refuses to use that as a master key, surfaces as
        // `WeakKey(PasswordTooShort)`. Our classifier MUST catch it.
        let e = oo7::Error::File(FileError::WeakKey(WeakKeyError::PasswordTooShort(0)));
        assert!(oo7_error_is_weak_key(&e),
            "PasswordTooShort must trigger the self-keyed fallback");
    }

    #[test]
    fn oo7_error_is_weak_key_matches_other_weak_key_variants() {
        // The fallback should fire for ALL WeakKey variants — a portal
        // that returns a too-short salt or too-low iteration count is
        // just as broken as one that returns an empty password. The
        // self-keyed backend is the right answer in every case.
        for v in [
            WeakKeyError::IterationCountTooLow(1),
            WeakKeyError::SaltTooShort(0),
            WeakKeyError::StrengthUnknown,
        ] {
            let e = oo7::Error::File(FileError::WeakKey(v));
            assert!(oo7_error_is_weak_key(&e),
                "every WeakKey variant should route to fallback: {e}");
        }
    }

    #[test]
    fn oo7_error_is_weak_key_does_not_match_legit_file_errors() {
        // `IncorrectSecret` means we have a master key that's wrong
        // for the existing keyring file (e.g. user deleted the master
        // file but kept the keyring). That's a real error — surfacing
        // it gives the user a chance to act. Don't silently fall back.
        let e = oo7::Error::File(FileError::IncorrectSecret);
        assert!(!oo7_error_is_weak_key(&e),
            "IncorrectSecret is a legitimate error, not a fallback signal");
    }

    #[test]
    fn oo7_error_is_weak_key_does_not_match_dbus_errors() {
        // The DBus-side errors aren't portal-related and shouldn't
        // fall back. (We construct a synthetic DBus error here — the
        // particular variant doesn't matter, just that it's not File.)
        // We can't easily construct a `dbus::Error` from outside the
        // crate, so we test the negative via a non-WeakKey File error
        // — the same `matches!` discrimination.
        let e = oo7::Error::File(FileError::NoData);
        assert!(!oo7_error_is_weak_key(&e),
            "non-WeakKey errors don't trigger the fallback");
    }

    // ── Master-key file management ──────────────────────────────────────────

    #[test]
    fn load_or_create_master_key_creates_file_with_random_bytes_when_missing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("master");
        assert!(!path.exists());

        let secret = load_or_create_master_key(&path).unwrap();
        assert!(path.exists(), "master key file must be written");
        assert!(secret.as_bytes().len() >= 32,
            "secret must be substantial enough for HKDF — got {} bytes",
            secret.as_bytes().len());
        // First-call key must NOT be all zeros (would indicate a
        // failed RNG falling back to default-init).
        assert!(secret.as_bytes().iter().any(|&b| b != 0),
            "secret must come from getrandom, not default-init zeros");
    }

    #[test]
    fn load_or_create_master_key_returns_same_secret_on_subsequent_calls() {
        // The whole point of persisting the master is that we can
        // decrypt the keyring next time. A fresh random key on every
        // call would lock the user out of their own data.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("master");
        let first = load_or_create_master_key(&path).unwrap();
        let second = load_or_create_master_key(&path).unwrap();
        assert_eq!(first.as_bytes(), second.as_bytes(),
            "subsequent calls must return the same persisted key");
    }

    #[test]
    fn load_or_create_master_key_creates_parent_directory_if_missing() {
        // First-run scenario on a fresh install: the meditate data
        // directory may not exist yet. The keychain init must create
        // it rather than failing.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("deep").join("master");
        assert!(!path.parent().unwrap().exists());

        load_or_create_master_key(&path).unwrap();
        assert!(path.exists());
    }

    #[test]
    #[cfg(unix)]
    fn load_or_create_master_key_writes_with_mode_0600() {
        // The master key is the only thing protecting the encrypted
        // keyring's contents from inspection. Filesystem perms 0600
        // (owner-only read/write) are the actual security boundary on
        // Unix; an accidental 0644 would expose the key to anyone with
        // an account on the host. Pin it.
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("master");
        load_or_create_master_key(&path).unwrap();
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600,
            "master key file must be owner-only, got {:o}", mode & 0o777);
    }

    #[test]
    fn master_path_existence_is_the_persistence_signal_for_self_keyed_choice() {
        // The master file's existence carries the self-keyed choice
        // across launches, and both files hold the user's password:
        // renaming either orphans it.
        assert_eq!(SELF_KEYED_MASTER_FILENAME, "nextcloud-sync.master");
        assert_eq!(SELF_KEYED_KEYRING_FILENAME, "nextcloud-sync.keyring");
    }
}
