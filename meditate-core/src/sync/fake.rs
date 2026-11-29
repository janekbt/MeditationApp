//! In-memory `WebDav` impl for tests. Models a flat key-value store of
//! `path → bytes` plus implicit directories: directories don't need
//! to be MKCOL'd before files inside them are PUT, and MKCOL never
//! fails. Nextcloud is stricter; the orchestrator tests' `StrictWebDav`
//! models its folder answers.
//!
//! `Clone`-friendly via `Arc<Mutex<...>>` so two `Sync` instances
//! standing in for two devices can share the same "remote".

use super::webdav::{WebDav, WebDavError, WebDavResult};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
pub struct FakeWebDav {
    files: Arc<Mutex<HashMap<String, Vec<u8>>>>,
}

impl FakeWebDav {
    pub fn new() -> Self {
        Self::default()
    }

    /// Test helper: how many files are currently stored, regardless of
    /// path. Useful for "X events are visible on the remote" assertions.
    pub fn file_count(&self) -> usize {
        self.files.lock().unwrap().len()
    }

    /// Test helper: list every stored path. Sorted for deterministic
    /// assertions.
    pub fn paths(&self) -> Vec<String> {
        let mut v: Vec<String> = self.files.lock().unwrap().keys().cloned().collect();
        v.sort();
        v
    }
}

pub(crate) fn norm(path: &str) -> String {
    // Treat leading slashes as optional and idempotent so callers don't
    // have to be picky about the exact form ("/x", "x", "/x/" all
    // address the same thing for path-prefix purposes).
    format!("/{}", path.trim_matches('/'))
}

impl WebDav for FakeWebDav {
    fn list_collection(&self, path: &str) -> WebDavResult<Vec<String>> {
        let prefix = format!("{}/", norm(path).trim_end_matches('/'));
        let files = self.files.lock().unwrap();
        let mut names = Vec::new();
        for full_path in files.keys() {
            if let Some(rest) = full_path.strip_prefix(&prefix) {
                // Direct children only, not deeper descendants.
                if !rest.contains('/') && !rest.is_empty() {
                    names.push(rest.to_string());
                }
            }
        }
        Ok(names)
    }

    fn get_to(&self, path: &str, max_bytes: u64, out: &mut dyn std::io::Write) -> WebDavResult<std::io::Result<()>> {
        let files = self.files.lock().unwrap();
        let body = files.get(&norm(path)).ok_or(WebDavError::NotFound)?;
        if body.len() as u64 > max_bytes {
            return Err(WebDavError::ResponseTooLarge { limit: max_bytes });
        }
        Ok(out.write_all(body))
    }

    fn put(&self, path: &str, body: &[u8]) -> WebDavResult<()> {
        let key = norm(path);
        self.files.lock().unwrap().insert(key, body.to_vec());
        Ok(())
    }

    fn mkcol(&self, _path: &str) -> WebDavResult<()> {
        // Directories are implicit in our flat store. MKCOL is always
        // a no-op success — matches the spirit of "make sure this exists",
        // which is all the production caller cares about.
        Ok(())
    }

    fn delete(&self, path: &str) -> WebDavResult<()> {
        let key = norm(path);
        if self.files.lock().unwrap().remove(&key).is_some() {
            Ok(())
        } else {
            Err(WebDavError::NotFound)
        }
    }

    fn move_to(&self, from: &str, to: &str) -> WebDavResult<()> {
        let from_key = norm(from);
        let to_key = norm(to);
        let mut files = self.files.lock().unwrap();
        let body = files.remove(&from_key).ok_or(WebDavError::NotFound)?;
        files.insert(to_key, body);
        Ok(())
    }
}

/// A `WebDav` whose folder listing fails with a fixed error, the first
/// call every sync and connection test makes. Lets us exercise the error-mapping branches one
/// variant at a time without touching the network.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct AlwaysErrs(pub(crate) WebDavError);

#[cfg(test)]
impl WebDav for AlwaysErrs {
    fn list_collection(&self, _: &str) -> WebDavResult<Vec<String>> {
        Err(self.0.clone())
    }
    fn get_to(&self, _: &str, _: u64, _: &mut dyn std::io::Write) -> WebDavResult<std::io::Result<()>> { unreachable!() }
    fn put(&self, _: &str, _: &[u8]) -> WebDavResult<()> { unreachable!() }
    fn mkcol(&self, _: &str) -> WebDavResult<()> { unreachable!() }
    fn delete(&self, _: &str) -> WebDavResult<()> { unreachable!() }
    fn move_to(&self, _: &str, _: &str) -> WebDavResult<()> { unreachable!() }
}

#[cfg(test)]
type PathScript<'a> = std::rc::Rc<dyn Fn(&str) -> Option<WebDavError> + 'a>;

/// A server whose listing, uploads and downloads answer a scripted
/// error where the script gives one, and `inner`'s answer otherwise;
/// `refused` counts the uploads the script answered.
#[cfg(test)]
#[derive(Clone)]
pub(crate) struct Scripted<'a> {
    pub(crate) inner: FakeWebDav,
    list: std::rc::Rc<dyn Fn() -> Option<WebDavError> + 'a>,
    put: PathScript<'a>,
    get: PathScript<'a>,
    refused: std::rc::Rc<std::cell::Cell<usize>>,
    /// Every request, as `"<verb> <path>"`.
    requests: std::rc::Rc<std::cell::RefCell<Vec<String>>>,
}

#[cfg(test)]
impl<'a> Scripted<'a> {
    pub(crate) fn puts(put: impl Fn(&str) -> Option<WebDavError> + 'a) -> Self {
        Self {
            inner: FakeWebDav::new(),
            list: std::rc::Rc::new(|| None),
            put: std::rc::Rc::new(put),
            get: std::rc::Rc::new(|_| None),
            refused: Default::default(),
            requests: Default::default(),
        }
    }
    pub(crate) fn lists(list: impl Fn() -> Option<WebDavError> + 'a) -> Self {
        Self { list: std::rc::Rc::new(list), ..Self::puts(|_| None) }
    }
    pub(crate) fn gets(get: impl Fn(&str) -> Option<WebDavError> + 'a) -> Self {
        Self { get: std::rc::Rc::new(get), ..Self::puts(|_| None) }
    }
    /// Uploads into `dir` ("/guided/" or "/sounds/") answer `status`.
    pub(crate) fn refusing(dir: &'static str, status: u16) -> Self {
        Self::puts(move |p| p.contains(dir).then(|| WebDavError::from_status(status, None, "")))
    }
    /// Downloads from `dir` answer `e`.
    pub(crate) fn failing_gets(dir: &'static str, e: WebDavError) -> Self {
        Self::gets(move |p| p.contains(dir).then(|| e.clone()))
    }
    /// Every upload answers `e` too.
    pub(crate) fn failing_puts(self, e: WebDavError) -> Self {
        Self { put: std::rc::Rc::new(move |_| Some(e.clone())), ..self }
    }
    /// The same script against `inner`'s files.
    pub(crate) fn on(self, inner: &FakeWebDav) -> Self {
        Self { inner: inner.clone(), ..self }
    }
    pub(crate) fn refused(&self) -> usize {
        self.refused.get()
    }
    /// The audio files requested since the last `take_requests`.
    pub(crate) fn audio_gets(&self) -> usize {
        self.requests.borrow().iter().filter(|r| r.starts_with("GET") && (r.contains("/sounds/") || r.contains("/guided/"))).count()
    }
    /// The requests sent since the last call.
    pub(crate) fn take_requests(&self) -> Vec<String> {
        self.requests.take()
    }
    fn log(&self, verb: &str, path: &str) {
        self.requests.borrow_mut().push(format!("{verb} {path}"));
    }
}

#[cfg(test)]
impl WebDav for Scripted<'_> {
    fn list_collection(&self, p: &str) -> WebDavResult<Vec<String>> {
        self.log("PROPFIND", p);
        (self.list)().map_or_else(|| self.inner.list_collection(p), Err)
    }
    fn get_to(&self, p: &str, max_bytes: u64, out: &mut dyn std::io::Write) -> WebDavResult<std::io::Result<()>> {
        self.log("GET", p);
        (self.get)(p).map_or_else(|| self.inner.get_to(p, max_bytes, out), Err)
    }
    fn put(&self, p: &str, body: &[u8]) -> WebDavResult<()> {
        self.log("PUT", p);
        let Some(e) = (self.put)(p) else { return self.inner.put(p, body) };
        self.refused.set(self.refused.get() + 1);
        Err(e)
    }
    fn mkcol(&self, p: &str) -> WebDavResult<()> {
        self.log("MKCOL", p);
        self.inner.mkcol(p)
    }
    fn delete(&self, p: &str) -> WebDavResult<()> {
        self.log("DELETE", p);
        self.inner.delete(p)
    }
    fn move_to(&self, from: &str, to: &str) -> WebDavResult<()> {
        self.log("MOVE", from);
        self.inner.move_to(from, to)
    }
}

#[cfg(test)]
pub(crate) const BELL: &str = "7a6b5c4d-3e2f-4a1b-9c8d-7e6f5a4b3c2d";
#[cfg(test)]
pub(crate) const GUIDE: &str = "5d4c3b2a-1f0e-4d9c-8b7a-6f5e4d3c2b1a";

/// The bell sound BELL ("Gong") and the guided file GUIDE ("Body scan"),
/// rows and files, in `sounds` and `guided`.
#[cfg(test)]
pub(crate) fn with_audio(db: &crate::db::Database, sounds: &std::path::Path, guided: &std::path::Path) {
    db.insert_guided_file_with_uuid(GUIDE, "Body scan", "/x/b.ogg", 600, false).unwrap();
    std::fs::write(guided.join(format!("{GUIDE}.ogg")), b"OggS").unwrap();
    db.insert_bell_sound_with_uuid(BELL, "Gong", "/x/gong.wav", false, "audio/wav", crate::db::BellSoundCategory::General)
        .unwrap();
    std::fs::write(sounds.join(format!("{BELL}.wav")), b"RIFF").unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_then_get_round_trips() {
        let fs = FakeWebDav::new();
        fs.put("/foo.json", b"hello").unwrap();
        assert_eq!(fs.get("/foo.json", u64::MAX).unwrap(), b"hello");
    }

    #[test]
    fn put_overwrites_existing_file() {
        let fs = FakeWebDav::new();
        fs.put("/foo.json", b"v1").unwrap();
        fs.put("/foo.json", b"v2").unwrap();
        assert_eq!(fs.get("/foo.json", u64::MAX).unwrap(), b"v2");
    }

    #[test]
    fn get_missing_path_returns_not_found() {
        let fs = FakeWebDav::new();
        assert!(matches!(fs.get("/missing", u64::MAX).unwrap_err(), WebDavError::NotFound));
    }

    #[test]
    fn list_collection_returns_direct_children_only() {
        let fs = FakeWebDav::new();
        fs.put("/dir/a.json", b"").unwrap();
        fs.put("/dir/b.json", b"").unwrap();
        fs.put("/dir/sub/c.json", b"").unwrap();
        fs.put("/other/d.json", b"").unwrap();
        let mut names = fs.list_collection("/dir/").unwrap();
        names.sort();
        assert_eq!(names, vec!["a.json".to_string(), "b.json".to_string()]);
    }

    #[test]
    fn list_collection_normalises_trailing_slash_and_leading_slash() {
        // Catches "callers pass /x or /x/ or x/" inconsistencies. All
        // three must resolve to the same listing.
        let fs = FakeWebDav::new();
        fs.put("/dir/a.json", b"").unwrap();
        for variant in ["/dir/", "/dir", "dir/", "dir"] {
            let names = fs.list_collection(variant).unwrap();
            assert_eq!(names, vec!["a.json".to_string()],
                "variant `{variant}` should resolve identically");
        }
    }

    #[test]
    fn list_collection_empty_returns_empty_vec() {
        let fs = FakeWebDav::new();
        assert!(fs.list_collection("/empty/").unwrap().is_empty());
    }

    #[test]
    fn delete_removes_the_file() {
        let fs = FakeWebDav::new();
        fs.put("/x.json", b"").unwrap();
        fs.delete("/x.json").unwrap();
        assert!(matches!(fs.get("/x.json", u64::MAX).unwrap_err(), WebDavError::NotFound));
    }

    #[test]
    fn delete_missing_returns_not_found() {
        let fs = FakeWebDav::new();
        assert!(matches!(fs.delete("/x.json").unwrap_err(), WebDavError::NotFound));
    }

    #[test]
    fn move_to_renames_file_atomically() {
        let fs = FakeWebDav::new();
        fs.put("/a.tmp", b"payload").unwrap();
        fs.move_to("/a.tmp", "/a.json").unwrap();
        assert!(matches!(fs.get("/a.tmp", u64::MAX).unwrap_err(), WebDavError::NotFound));
        assert_eq!(fs.get("/a.json", u64::MAX).unwrap(), b"payload");
    }

    #[test]
    fn move_to_missing_source_returns_not_found() {
        let fs = FakeWebDav::new();
        assert!(matches!(
            fs.move_to("/nope", "/anywhere").unwrap_err(),
            WebDavError::NotFound,
        ));
    }

    #[test]
    fn move_to_overwrites_existing_target() {
        let fs = FakeWebDav::new();
        fs.put("/a.tmp", b"new").unwrap();
        fs.put("/a.json", b"old").unwrap();
        fs.move_to("/a.tmp", "/a.json").unwrap();
        assert_eq!(fs.get("/a.json", u64::MAX).unwrap(), b"new");
    }

    #[test]
    fn clones_share_the_same_underlying_store() {
        // The whole point of the Arc<Mutex<...>>: clones see each
        // other's writes. Two devices' Sync instances share one fake.
        let fs_a = FakeWebDav::new();
        let fs_b = fs_a.clone();
        fs_a.put("/x.json", b"from a").unwrap();
        assert_eq!(fs_b.get("/x.json", u64::MAX).unwrap(), b"from a");
    }
}
