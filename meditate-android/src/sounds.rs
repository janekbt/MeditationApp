//! Bundled bell-sound audio. Android has no GResource, so the OGGs
//! (1.2 MB) are compiled in and extracted to `<data_dir>/sounds/` on
//! startup; core's `seeds::BUNDLED_BELL_SOUNDS` names them, and the
//! seeded rows carry the extracted paths.

#![cfg(target_os = "android")]

use std::path::{Path, PathBuf};

/// Where this build keeps a bundled bell, by uuid: the file
/// `extract` writes into `sounds_dir`. `None` for a uuid
/// this build doesn't ship. Playback finds bundled bells here,
/// never through the row's stored `file_path` (sync can leave the
/// desktop's GResource path there).
pub fn bundled_file(sounds_dir: &Path, uuid: &str) -> Option<PathBuf> {
    meditate_core::seeds::bundled_bell_file(uuid).map(|file| sounds_dir.join(file))
}

/// Each bundled bell's audio, by its file name in core's list.
const BYTES: &[(&str, &[u8])] = &[
    ("bowl.ogg", include_bytes!("../assets/sounds/bowl.ogg")),
    ("bell.ogg", include_bytes!("../assets/sounds/bell.ogg")),
    ("gong.ogg", include_bytes!("../assets/sounds/gong.ogg")),
    ("tibetan-bowl-medium.ogg", include_bytes!("../assets/sounds/tibetan-bowl-medium.ogg")),
    ("inkin.ogg", include_bytes!("../assets/sounds/inkin.ogg")),
    ("tingsha.ogg", include_bytes!("../assets/sounds/tingsha.ogg")),
    ("kansho.ogg", include_bytes!("../assets/sounds/kansho.ogg")),
    ("burmese-brass.ogg", include_bytes!("../assets/sounds/burmese-brass.ogg")),
    ("chau-gong.ogg", include_bytes!("../assets/sounds/chau-gong.ogg")),
    ("crystal-bowl.ogg", include_bytes!("../assets/sounds/crystal-bowl.ogg")),
    ("woodblock.ogg", include_bytes!("../assets/sounds/woodblock.ogg")),
];

/// Extract every bundled OGG to `<data_dir>/sounds/`, before core's
/// startup seeds the bells with these paths. Runs on every start (a
/// file is rewritten only when missing or its size differs), so the
/// audio exists even though the seed is one-shot. `false` when a
/// write failed (startup then says a default is missing; the next
/// start tries again).
pub fn extract(data_dir: &Path) -> bool {
    let dir = data_dir.join("sounds");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        meditate_core::log("sounds.extract", &format!("create_dir_all {dir:?} FAILED: {e:?}"));
        return false;
    }
    let mut all = true;
    for (file, bytes) in BYTES {
        let p = dir.join(file);
        let up_to_date = std::fs::metadata(&p).is_ok_and(|m| m.len() == bytes.len() as u64);
        if !up_to_date {
            if let Err(e) = std::fs::write(&p, bytes) {
                meditate_core::log("sounds.extract", &format!("write {p:?} FAILED: {e:?}"));
                all = false;
            }
        }
    }
    all
}
