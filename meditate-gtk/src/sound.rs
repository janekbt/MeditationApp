use std::cell::{Cell, RefCell};
use std::time::Duration;
use gtk::{glib, prelude::*};

use crate::application::MeditateApplication;
use crate::db::BellSound;
use meditate_core::bell_volume::BellVolume;
use crate::i18n::gettext;

thread_local! {
    /// Keeps the playing end bell's MediaFile alive.
    static CURRENT_MEDIA: RefCell<Option<gtk::MediaFile>> = const { RefCell::new(None) };
    /// Holds the active starting-bell MediaFile so the playback isn't
    /// dropped before the bell finishes; separate from CURRENT_MEDIA so
    /// the two never stop each other.
    static STARTING_MEDIA: RefCell<Option<gtk::MediaFile>> = const { RefCell::new(None) };
    /// Vec of in-flight interval-bell MediaFiles. Two bells whose
    /// boundaries land on the same second both play to completion —
    /// a single slot would clip the first, which would silently hide
    /// from the user that two cues collided. Each MediaFile removes
    /// itself from this vec via notify::ended once playback finishes.
    /// stop_all drains the vec on Save/Discard. Kept separate from
    /// CURRENT_MEDIA and STARTING_MEDIA so in-session bells don't
    /// cut the end or starting bell.
    static INTERVAL_MEDIA: RefCell<Vec<gtk::MediaFile>> = const { RefCell::new(Vec::new()) };
    /// The one preview slot: a sound or guided file's row, a Volume
    /// row. One preview at a time, a new one stops the previous. Kept separate from the
    /// in-session slots so a preview in Settings can't fight with a
    /// running session's audio.
    static PREVIEW_MEDIA: RefCell<Option<gtk::MediaFile>> = const { RefCell::new(None) };
    /// Once a session: after one audio error toast the next errors only
    /// reach the diagnostics log, so unplugging headphones doesn't
    /// spam. Each Start re-arms it, so a toast lost with a closing page
    /// comes back next session.
    static AUDIO_ERROR_TOASTED: Cell<bool> = const { Cell::new(false) };
    /// The Bluetooth wake-up lead-in playing now, with the bells waiting
    /// for its end.
    static LEAD: RefCell<Option<Lead<gtk::MediaFile>>> = const { RefCell::new(None) };
}

/// A lead-in noise and the bells that start when it has played out.
struct Lead<M> {
    noise: M,
    waiting: Vec<M>,
    /// When its bells are due (`glib::monotonic_time`, µs).
    until: i64,
}

impl<M: PartialEq> Lead<M> {
    /// `media` waits for this noise too; how long is left at `now`.
    fn join(&mut self, media: M, now: i64) -> Duration {
        self.waiting.push(media);
        Duration::from_micros(u64::try_from(self.until - now).unwrap_or(0))
    }

    /// `media` waits no more (its preview stopped); whether none is left.
    fn leave(&mut self, media: &M) -> bool {
        self.waiting.retain(|w| w != media);
        self.waiting.is_empty()
    }
}

/// The lead of `noise`, taken: a noise stopped or replaced meanwhile has none.
fn take_lead<M: PartialEq>(lead: &mut Option<Lead<M>>, noise: &M) -> Option<Lead<M>> {
    if lead.as_ref().is_some_and(|lead| &lead.noise == noise) { lead.take() } else { None }
}

/// Play the bell `uuid` once at `volume` in the preview slot — what a
/// bell's Volume row plays when its slider comes to rest. Returns the
/// player so the caller can show a Stop button while it rings.
pub fn play_bell_preview(
    app: &MeditateApplication,
    uuid: &str,
    volume: BellVolume,
) -> Option<gtk::MediaFile> {
    lookup_bell_sound_by_uuid(app, uuid).map(|sound| play_preview(&sound, volume))
}

/// Play `media` again from the top at `volume`, if it is still the
/// preview and can play. Returns whether it did.
pub fn restart_preview(media: &gtk::MediaFile, volume: BellVolume) -> bool {
    let current = PREVIEW_MEDIA.with(|cell| cell.borrow().as_ref() == Some(media));
    if !current || media.error().is_some() {
        return false;
    }
    media.set_volume(volume.relative_gain());
    media.seek(0);
    start(media);
    true
}

/// Change the volume of the bell previewing right now, if any — a
/// Volume row's slider being dragged.
pub fn set_preview_volume(volume: BellVolume) {
    PREVIEW_MEDIA.with(|cell| {
        if let Some(m) = cell.borrow().as_ref() {
            m.set_volume(volume.relative_gain());
        }
    });
}

/// Stop every session-related sound — the end-sound slot
/// (CURRENT_MEDIA), the starting-bell slot (STARTING_MEDIA), the
/// interval-bell vec (INTERVAL_MEDIA), and the chooser preview
/// (PREVIEW_MEDIA). Called from Save / Discard on the Done page so
/// a bell still playing through doesn't outlast the user's choice
/// to leave.
pub fn stop_all() {
    CURRENT_MEDIA.with(|cell| {
        if let Some(m) = cell.replace(None) {
            m.set_playing(false);
        }
    });
    STARTING_MEDIA.with(|cell| {
        if let Some(m) = cell.replace(None) {
            m.set_playing(false);
        }
    });
    INTERVAL_MEDIA.with(|cell| {
        for m in cell.borrow_mut().drain(..) {
            m.set_playing(false);
        }
    });
    LEAD.with(|cell| {
        if let Some(lead) = cell.take() {
            lead.noise.set_playing(false);
        }
    });
    stop_preview();
}

/// Play a bell sound at `volume` as the preview: a chooser row's Play.
/// Custom rows resolve to the local path from uuid and mime, never the
/// stored `file_path` (the importing device's path). The caller watches
/// the returned player to turn its button back.
pub fn play_preview(sound: &BellSound, volume: BellVolume) -> gtk::MediaFile {
    let media = media_for_bell_sound(sound, volume);
    play_in_preview_slot(&media);
    media
}

/// Play a guided file's local audio as the preview.
pub fn play_guided_preview(file: &crate::db::GuidedFile) -> gtk::MediaFile {
    let path = meditate_core::audio_files::guided_file_path(&crate::sync_runner::local_guided_dir(), file.uuid.as_str());
    let media = gtk::MediaFile::for_file(&gtk::gio::File::for_path(&path));
    wire_audio_error_handler(&media, &file.name);
    play_in_preview_slot(&media);
    media
}

/// One preview at a time: `media` replaces the previous one and starts.
fn play_in_preview_slot(media: &gtk::MediaFile) {
    // Each preview is one tap: it may tell of its own failure.
    rearm_audio_error_toast();
    PREVIEW_MEDIA.with(|cell| {
        if let Some(old) = cell.replace(Some(media.clone())) {
            old.set_playing(false);
            // One still waiting for its lead-in never played; its row hears it.
            old.notify("playing");
        }
    });
    start(media);
}

/// What the user reads when importing an audio file failed.
pub fn audio_error_text(e: &meditate_core::sound::AudioFileError) -> String {
    use meditate_core::sound::AudioFileError;
    match e {
        AudioFileError::NoAudioTrack => gettext("This file has no audio track. Pick an audio file."),
        AudioFileError::TooLargeToSync => crate::guided::too_large_to_sync(),
        AudioFileError::TooSlow => gettext("This file took too long to open. Copy it to this device and try again."),
        AudioFileError::Cancelled => gettext("Couldn't import this file. Try another audio file."),
        AudioFileError::Other(e) => {
            meditate_core::log("audio.import", e);
            gettext("Couldn't import this file. Try another audio file.")
        }
    }
}

/// Stop the active preview, if any. Called by the chooser page
/// when it pops so a preview doesn't outlast the user's choice.
pub fn stop_preview() {
    let Some(m) = PREVIEW_MEDIA.with(|cell| cell.replace(None)) else { return };
    m.set_playing(false);
    // A preview stopped while it waits never played; its button still hears it.
    m.notify("playing");
    // A session bell waiting on the same noise keeps it.
    LEAD.with(|cell| {
        let mut cell = cell.borrow_mut();
        let idle = cell.as_mut().is_some_and(|lead| lead.leave(&m));
        if let Some(lead) = idle.then(|| cell.take()).flatten() {
            lead.noise.set_playing(false);
        }
    });
}

/// The bell sound with `uuid`, or `None` when no row has it (a stale
/// uuid after a wipe plays nothing; the user picks again).
fn lookup_bell_sound_by_uuid(app: &MeditateApplication, uuid: &str) -> Option<BellSound> {
    app.with_db(|db| db.find_bell_sound(uuid)).and_then(|r| r.ok().flatten())
}

/// Build a MediaFile from a BellSound row.
///
/// The file comes from `meditate_core::audio_files::bell_sound_file`,
/// never the row's stored `file_path`: that is the creating device's
/// path, and sync can leave another platform's path even on a bundled
/// row. Bundled bells play from this build's GResource; custom bells
/// from the local sounds folder by uuid, where import and the sync
/// pull (B.6) both write them.
///
/// `volume` is the bell's own level, relative to the system volume
/// (`BellVolume::relative_gain`).
fn media_for_bell_sound(sound: &BellSound, volume: BellVolume) -> gtk::MediaFile {
    use meditate_core::audio_files::{bell_sound_file, BellSoundFile};
    let media = match bell_sound_file(
        sound,
        &crate::sync_runner::local_sounds_dir(),
        crate::db::bundled_bell_resource,
    ) {
        Some(BellSoundFile::Bundled(resource)) => gtk::MediaFile::for_resource(&resource),
        Some(BellSoundFile::Local(path)) => {
            gtk::MediaFile::for_file(&gtk::gio::File::for_path(&path))
        }
        // A bundled bell this build doesn't ship: nothing to play.
        None => gtk::MediaFile::new(),
    };
    media.set_volume(volume.relative_gain());
    wire_audio_error_handler(&media, &sound.name);
    media
}

/// Hook a notify::error listener on the MediaFile so a broken audio
/// pipeline (output device disappeared mid-session, file format the
/// pipeline can't decode, etc.) reaches the diagnostics log and —
/// once per session or preview, surfaces a toast to the user. Without this,
/// gtk::MediaFile errors are completely silent: the bell just doesn't
/// ring and the session continues as if nothing happened.
fn wire_audio_error_handler(media: &gtk::MediaFile, sound_name: &str) {
    let sound_name = sound_name.to_owned();
    media.connect_error_notify(move |m| {
        let Some(err) = m.error() else { return; };
        meditate_core::log(
            "sound.playback",
            &format!("error for '{sound_name}': {err}"),
        );
        tell_bell_failed();
    });
}

/// "Couldn't play bell sound", once per session or preview; used up
/// only once it was posted.
fn tell_bell_failed() {
    if AUDIO_ERROR_TOASTED.get() {
        return;
    }
    AUDIO_ERROR_TOASTED.set(crate::db::show_failure_in_view(gettext("Couldn't play the bell sound. Check the sound output, or pick another sound.")));
}

/// A new session may tell of a failing bell again.
pub fn rearm_audio_error_toast() {
    AUDIO_ERROR_TOASTED.with(|c| c.set(false));
}


/// Play the end bell `uuid` at `volume`, in the end-bell slot.
pub fn play_end_bell_uuid(uuid: &str, volume: BellVolume, app: &MeditateApplication) -> Duration {
    let Some(sound) = lookup_bell_sound_by_uuid(app, uuid) else {
        return Duration::ZERO;
    };
    let media = media_for_bell_sound(&sound, volume);
    swap_and_play(media)
}

/// Play the starting bell `uuid` at `volume`, in its own slot so the
/// end bell in `CURRENT_MEDIA` isn't stopped.
pub fn play_starting_uuid(uuid: &str, volume: BellVolume, app: &MeditateApplication) -> Duration {
    let Some(sound) = lookup_bell_sound_by_uuid(app, uuid) else {
        return Duration::ZERO;
    };
    let media = media_for_bell_sound(&sound, volume);
    STARTING_MEDIA.with(|cell| {
        if let Some(old) = cell.replace(Some(media.clone())) {
            old.set_playing(false);
        }
    });
    start(&media)
}

/// Play a bell during the running session — interval/fixed bells
/// fired by the tick. Each call appends to INTERVAL_MEDIA so two
/// bells whose boundaries coincide both ring through (clipping one
/// would silently hide the collision). The MediaFile removes itself
/// via notify::ended once playback finishes. No-op if the uuid
/// doesn't resolve (e.g., a deleted custom that's still referenced
/// by a stale active_bells snapshot).
pub fn play_interval_sound(uuid: &str, volume: BellVolume, app: &MeditateApplication) -> Duration {
    let Some(sound) = lookup_bell_sound_by_uuid(app, uuid) else {
        return Duration::ZERO;
    };
    let media = media_for_bell_sound(&sound, volume);

    media.connect_ended_notify(|m| {
        if m.is_ended() {
            INTERVAL_MEDIA.with(|cell| {
                cell.borrow_mut().retain(|x| x != m);
            });
        }
    });
    INTERVAL_MEDIA.with(|cell| cell.borrow_mut().push(media.clone()));
    start(&media)
}

// ── Internal ──────────────────────────────────────────────────────────────────

fn swap_and_play(media: gtk::MediaFile) -> Duration {
    CURRENT_MEDIA.with(|cell| {
        let old = cell.replace(Some(media.clone()));
        if let Some(m) = old {
            m.set_playing(false);
        }
    });
    start(&media)
}

/// Start `media`, after the wake-up lead-in when one is due. Returns
/// how long it waits, for its vibration.
fn start(media: &gtk::MediaFile) -> Duration {
    // A preview still ringing (restarted by its slider) waits silent too.
    media.set_playing(false);
    // A test run plays nothing on the speakers.
    #[cfg(test)]
    media.set_muted(true);
    lead_in(media).unwrap_or_else(|| {
        media.set_playing(true);
        Duration::ZERO
    })
}

/// Hold `media` back for the lead-in when it is on and the default
/// output is Bluetooth: join the one running, or play core's noise.
/// The wait; none when it starts at once (off, another output, or the
/// noise can't play: only logged, the bell rings without it).
fn lead_in(media: &gtk::MediaFile) -> Option<Duration> {
    let app = MeditateApplication::get()?;
    let ms = app.with_db(meditate_core::settings_keys::bluetooth_wake_lead_in).and_then(Result::ok).flatten()?;
    if !bluetooth_answer(default_output_is_bluetooth) {
        return None;
    }
    let now = glib::monotonic_time();
    let joined = LEAD.with(|cell| cell.borrow_mut().as_mut().map(|lead| lead.join(media.clone(), now)));
    if joined.is_some() {
        return joined;
    }
    // GTK's player takes files, not memory: one file per length; the
    // version changes with `lead_in::samples`.
    let path = glib::user_cache_dir().join("meditate").join(format!("lead-in-v4-{ms}.wav"));
    if !path.exists() {
        // Written aside and moved in, so a cut-off write is never reused.
        let part = path.with_extension("part");
        let written = std::fs::create_dir_all(path.parent().unwrap_or(&path))
            .and_then(|()| std::fs::write(&part, meditate_core::lead_in::wav(&meditate_core::lead_in::samples(ms, meditate_core::lead_in::RATE), meditate_core::lead_in::RATE)))
            .and_then(|()| std::fs::rename(&part, &path));
        if let Err(e) = written {
            meditate_core::log("sound.lead_in", &format!("writing {} failed: {e}", path.display()));
            return None;
        }
        forget_other_lead_ins(&path);
    }
    let noise = gtk::MediaFile::for_file(&gtk::gio::File::for_path(&path));
    noise.connect_error_notify(|m| {
        if let Some(err) = m.error() {
            meditate_core::log("sound.lead_in", &format!("noise failed: {err}"));
            wake(m);
        }
    });
    // The bell starts where the noise and its silence ended, or late.
    noise.connect_ended_notify(|m| if m.is_ended() { wake(m); });
    let wait = Duration::from_millis(u64::from(ms + meditate_core::lead_in::GAP_MS));
    let late = noise.clone();
    glib::timeout_add_local_once(wait + Duration::from_millis(u64::from(meditate_core::lead_in::LATE_MS)), move || wake(&late));
    noise.set_playing(true);
    let until = now + i64::try_from(wait.as_micros()).unwrap_or(i64::MAX);
    LEAD.with(|cell| cell.replace(Some(Lead { noise, waiting: vec![media.clone()], until })));
    Some(wait)
}

/// Delete the cached noise files of other lengths and older versions:
/// each length tried while tuning would otherwise stay, up to 1 MB each.
fn forget_other_lead_ins(keep: &std::path::Path) {
    let Some(dir) = keep.parent().and_then(|d| std::fs::read_dir(d).ok()) else { return };
    for entry in dir.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        if path != keep && name.to_string_lossy().starts_with("lead-in-") {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The lead-in `noise` played out (or ran late, or failed): its bells
/// start. A noise stopped or replaced meanwhile wakes nothing.
fn wake(noise: &gtk::MediaFile) {
    let Some(lead) = LEAD.with(|cell| take_lead(&mut cell.borrow_mut(), noise)) else {
        return;
    };
    lead.noise.set_playing(false);
    for m in &lead.waiting {
        // Stopped or replaced meanwhile: stays silent.
        if held(m) {
            m.set_playing(true);
        }
    }
}

/// Whether a preview plays.
#[cfg(test)]
pub fn previewing() -> bool {
    PREVIEW_MEDIA.with(|cell| cell.borrow().is_some())
}

/// The players in the session slots and the preview slot.
#[cfg(test)]
pub struct Slots {
    pub starting: Option<gtk::MediaFile>,
    pub end: Option<gtk::MediaFile>,
    pub interval: Vec<gtk::MediaFile>,
    pub preview: Option<gtk::MediaFile>,
}

#[cfg(test)]
pub fn slots() -> Slots {
    Slots {
        starting: STARTING_MEDIA.with(|c| c.borrow().clone()),
        end: CURRENT_MEDIA.with(|c| c.borrow().clone()),
        interval: INTERVAL_MEDIA.with(|c| c.borrow().clone()),
        preview: PREVIEW_MEDIA.with(|c| c.borrow().clone()),
    }
}

/// Whether `media` is still in one of the slots.
fn held(media: &gtk::MediaFile) -> bool {
    let is = |cell: &RefCell<Option<gtk::MediaFile>>| cell.borrow().as_ref() == Some(media);
    PREVIEW_MEDIA.with(is)
        || CURRENT_MEDIA.with(is)
        || STARTING_MEDIA.with(is)
        || INTERVAL_MEDIA.with(|cell| cell.borrow().contains(media))
}

thread_local! {
    /// The last answer to "is the output Bluetooth", and whether a
    /// fresh one is being asked for.
    static BLUETOOTH: Cell<Option<bool>> = const { Cell::new(None) };
    static ASKING: Cell<bool> = const { Cell::new(false) };
}

/// Whether the output is Bluetooth: the last answer, with a fresh one
/// asked for off the main thread (the device query can take seconds).
/// Only with no answer yet is it asked on the spot.
fn bluetooth_answer(ask: fn() -> bool) -> bool {
    if let Some(known) = BLUETOOTH.get() {
        refresh_bluetooth_with(ask);
        return known;
    }
    let now = ask();
    BLUETOOTH.set(Some(now));
    now
}

/// The app starts, Preferences open or a session starts: with the
/// lead-in on, ask again whether the output is Bluetooth, off the
/// main thread.
pub fn refresh_bluetooth(app: &MeditateApplication) {
    if app.with_db(meditate_core::settings_keys::bluetooth_wake_lead_in).and_then(Result::ok).flatten().is_some() {
        refresh_bluetooth_with(default_output_is_bluetooth);
    }
}

fn refresh_bluetooth_with(ask: fn() -> bool) {
    if ASKING.replace(true) {
        return;
    }
    glib::MainContext::default().spawn_local(async move {
        if let Ok(now) = gtk::gio::spawn_blocking(ask).await {
            BLUETOOTH.set(Some(now));
        }
        ASKING.set(false);
    });
}

/// Whether the default sound output is Bluetooth, asked from GStreamer
/// (a worker thread's job: it can take seconds).
fn default_output_is_bluetooth() -> bool {
    use gstreamer::prelude::{DeviceExt, DeviceProviderExt, DeviceProviderExtManual};
    if let Err(e) = gstreamer::init() {
        meditate_core::log("sound.lead_in", &format!("gstreamer init failed: {e}"));
        return false;
    }
    // The sound server only: the full monitor also opens every ALSA card
    // when PipeWire is out of reach (the Flatpak), 2 s for a sleeping one.
    let devices = match gstreamer::DeviceProviderFactory::by_name("pulsedeviceprovider") {
        Some(server) => match server.start() {
            Ok(()) => {
                let devices = DeviceProviderExtManual::devices(&server);
                server.stop();
                Some(devices)
            }
            Err(e) => {
                meditate_core::log("sound.lead_in", &format!("sound server query failed ({e}), using the device monitor"));
                monitor_devices()
            }
        },
        None => {
            meditate_core::log("sound.lead_in", "pulse device provider missing, using the device monitor");
            monitor_devices()
        }
    };
    let Some(devices) = devices else { return false };
    let listed: Vec<_> = devices.iter().map(|d| (d.device_class(), d.properties())).collect();
    let found = meditate_core::lead_in::default_sink_is_bluetooth(listed.iter().map(|(class, p)| {
        let p = p.as_ref();
        (
            class.as_str(),
            p.and_then(|p| p.get::<bool>("is-default").ok()).unwrap_or(false),
            p.and_then(|p| p.get::<&str>("device.api").ok()),
            p.and_then(|p| p.get::<&str>("node.name").ok()),
        )
    }));
    found.unwrap_or_else(|| {
        meditate_core::log("sound.lead_in", "no default sink found");
        false
    })
}

/// Every sink from every provider: the old, slow way (it opens each ALSA
/// card when PipeWire is out of reach), only for when the server can't answer.
fn monitor_devices() -> Option<gstreamer::glib::List<gstreamer::Device>> {
    use gstreamer::prelude::{DeviceMonitorExt, DeviceMonitorExtManual};
    let monitor = gstreamer::DeviceMonitor::new();
    monitor.add_filter(Some("Audio/Sink"), None);
    if let Err(e) = monitor.start() {
        meditate_core::log("sound.lead_in", &format!("device monitor failed: {e}"));
        return None;
    }
    let devices = monitor.devices();
    monitor.stop();
    Some(devices)
}

#[cfg(test)]
mod tests {
    use super::*;

    static ASKED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn ask_says_no() -> bool {
        ASKED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        false
    }

    #[test]
    fn a_bell_uses_the_last_bluetooth_answer() {
        use std::sync::atomic::Ordering::SeqCst;
        crate::gtk_test::run(|| {
            BLUETOOTH.set(None);
            ASKED.store(0, SeqCst);
            assert!(!bluetooth_answer(ask_says_no), "none yet: asked on the spot");
            assert_eq!(ASKED.load(SeqCst), 1);
            // A known answer: used at once, a fresh one asked off the main thread.
            BLUETOOTH.set(Some(true));
            assert!(bluetooth_answer(ask_says_no));
            crate::gtk_test::pump_until(|| BLUETOOTH.get() == Some(false));
            assert_eq!(BLUETOOTH.get(), Some(false), "the next bell gets the fresh answer");
            assert_eq!(ASKED.load(SeqCst), 2);
            crate::gtk_test::pump_until(|| !ASKING.get());
            BLUETOOTH.set(None);
        });
    }

    #[test]
    fn the_bell_error_notice_counts_only_when_posted() {
        crate::gtk_test::run(|| {
            rearm_audio_error_toast();
            // No main window (as in the tests): nothing posted, nothing used up.
            tell_bell_failed();
            assert!(!AUDIO_ERROR_TOASTED.get());
        });
    }
    use crate::test_src::{fn_body, method, source};

    /// An app and one of its bundled bells.
    fn bell_host() -> (MeditateApplication, BellSound) {
        let app = crate::gtk_test::seeded_app();
        let sound = crate::gtk_test::bell_sound(&app, None);
        (app, sound)
    }

    /// A player in the error state never plays again, so restarting it
    /// would leave the bell silent; one another preview took over is
    /// no longer this row's to restart.
    #[test]
    fn only_a_healthy_player_still_in_the_preview_slot_restarts() {
        crate::gtk_test::run(|| {
            let (_app, sound) = bell_host();
            let first = play_preview(&sound, BellVolume::default());
            assert!(restart_preview(&first, BellVolume::from_percent(30.0)), "still the preview");
            assert!(first.is_playing() && crate::gtk_test::plays_at(&first, 30.0), "playing at the new level");
            let second = play_preview(&sound, BellVolume::default());
            assert!(!restart_preview(&first, BellVolume::default()), "another preview took over");
            assert!(!first.is_playing());
            gtk::prelude::MediaStreamExtManual::set_error(&second, gtk::glib::Error::new(gtk::gio::IOErrorEnum::Failed, "broken"));
            assert!(!restart_preview(&second, BellVolume::default()), "a failed player is rebuilt");
        });
    }

    /// With the wake-up lead-in on and a Bluetooth default output, a
    /// bell waits for core's noise to reach its end of stream (its
    /// silence included); a bell due meanwhile joins it; Stop ends both;
    /// the vibration waits as long as the sound.
    #[test]
    fn the_lead_in_plays_before_a_bluetooth_bell() {
        // A bell joining a running noise waits for what is left of it.
        let mut lead = Some(super::Lead { noise: "noise", waiting: vec!["end"], until: 3_000_000 });
        assert_eq!(lead.as_mut().unwrap().join("preview", 1_000_000), Duration::from_secs(2));
        assert_eq!(lead.as_mut().unwrap().join("late", 4_000_000), Duration::ZERO, "past due: at once");
        // A stopped preview leaves; the noise stays while a bell waits.
        assert!(!lead.as_mut().unwrap().leave(&"preview"));
        assert!(!lead.as_mut().unwrap().leave(&"late"));
        // A late timer of an old noise never wakes a newer one.
        assert!(super::take_lead(&mut lead, &"old noise").is_none() && lead.is_some());
        let woken = super::take_lead(&mut lead, &"noise").expect("its own noise wakes it");
        assert_eq!(woken.waiting, ["end"]);
        assert!(lead.is_none() && super::take_lead(&mut lead, &"noise").is_none(), "once");
        assert!(super::Lead { noise: 1, waiting: vec![2], until: 0 }.leave(&2), "the last one leaves: idle");

        let src = source("src/sound.rs");
        let start = fn_body(&src, "fn start(");
        assert!(start.contains("lead_in(media).unwrap_or_else(|| {\n        media.set_playing(true);"));
        // A preview still ringing (restarted by its slider) waits silent too.
        assert!(start.find("media.set_playing(false);").unwrap() < start.find("lead_in(media)").unwrap());
        let lead = fn_body(&src, "fn lead_in(");
        assert!(lead.contains("let ms = app.with_db(meditate_core::settings_keys::bluetooth_wake_lead_in).and_then(Result::ok).flatten()?;"));
        assert!(lead.contains("if !bluetooth_answer(default_output_is_bluetooth) {"));
        // Only the current length's file stays in the cache.
        assert!(lead.contains("forget_other_lead_ins(&path);"));
        assert!(lead.contains("meditate_core::lead_in::wav(&meditate_core::lead_in::samples(ms, meditate_core::lead_in::RATE), meditate_core::lead_in::RATE)"));
        assert!(lead.contains("format!(\"lead-in-v4-{ms}.wav\")"));
        // The bell starts where the noise and its silence ended, or late.
        assert!(lead.contains("noise.connect_ended_notify(|m| if m.is_ended() { wake(m); });"));
        assert!(lead.contains("glib::timeout_add_local_once(wait + Duration::from_millis(u64::from(meditate_core::lead_in::LATE_MS)), move || wake(&late));"));
        // The shell keeps its waiting bells through `Lead`.
        assert!(lead.contains("lead.join(media.clone(), now)"), "a running lead-in is joined");
        assert!(fn_body(&src, "fn wake(").contains("take_lead(&mut cell.borrow_mut(), noise)"), "only its own noise wakes it");
        assert!(fn_body(&src, "fn stop_preview(").contains("lead.leave(&m)"), "a stopped preview leaves");
        assert!(fn_body(&src, "fn wake(").contains("if held(m) {\n            m.set_playing(true);"));
        // Stop ends the noise; closing a chooser drops only its preview.
        assert!(fn_body(&src, "fn stop_all(").contains("if let Some(lead) = cell.take() {"));
        let stop = fn_body(&src, "fn stop_preview(");
        // A preview stopped while it waits never played; its button still hears it.
        assert!(stop.contains("m.notify(\"playing\");"));
        assert!(fn_body(&src, "fn play_in_preview_slot(").contains("old.notify(\"playing\");"), "a replaced waiting preview too");
        let bt = fn_body(&src, "fn default_output_is_bluetooth(");
        // The sound server only: the full monitor opens every ALSA card in the sandbox (2 s for a sleeping HDMI one).
        assert!(bt.contains("gstreamer::DeviceProviderFactory::by_name(\"pulsedeviceprovider\")"));
        assert!(bt.contains("meditate_core::lead_in::default_sink_is_bluetooth("));
        // A missing plugin or a server that doesn't answer falls back to the full monitor.
        assert!(bt.contains("sound server query failed ({e}), using the device monitor"));
        assert!(bt.contains("pulse device provider missing, using the device monitor"));
        assert_eq!(bt.matches("monitor_devices()").count(), 2, "both fall back");
        // Not finding the output is logged, never silent.
        assert!(bt.contains("meditate_core::log(\"sound.lead_in\", \"no default sink found\");"));
        // The vibration waits for the bell's lead-in.
        let fire = source("src/timer/imp.rs");
        let fire = method(&fire, "fn dispatch_fire(");
        assert!(fire.contains("let wait = if cue.signal_mode.includes_sound() {"));
        assert!(fire.contains("glib::timeout_add_local_once(wait, move || {"));
        // A Stop meanwhile drops the waiting buzz.
        assert!(fire.contains("if this.imp().signal_gen.get() != generation {"));
        let stop = source("src/timer/imp.rs");
        assert!(method(&stop, "fn stop_active_signals(&self) {").contains("self.signal_gen.set(self.signal_gen.get().wrapping_add(1));"));
    }

    /// Every bundled bell this build seeds has a built-in file, found by
    /// uuid; anything else has none.
    #[test]
    fn every_bundled_bell_has_a_built_in_resource() {
        let dir = tempfile::tempdir().unwrap();
        let db = meditate_core::startup::open_for_app(&dir.path().join("t.db"), crate::db::resource_path, true, dir.path(), dir.path())
            .unwrap_or_else(|_| panic!("open"))
            .db;
        let bundled: Vec<_> = db
            .list_bell_sounds()
            .unwrap()
            .into_iter()
            .filter(|b| b.is_bundled)
            .collect();
        assert_eq!(bundled.len(), 11);
        for bell in bundled {
            let resource = crate::db::bundled_bell_resource(bell.uuid.as_str())
                .unwrap_or_else(|| panic!("{} has no resource", bell.name));
            assert!(resource.starts_with("/io/github/janekbt/Meditate/sounds/"), "{resource}");
        }
        assert_eq!(crate::db::bundled_bell_resource("not-a-bundled-uuid"), None);
    }

    /// A row's stored `file_path` is the path on the device that created
    /// it; sync copies it everywhere, so outside the database layer no
    /// code may read it. Files are found through
    /// `meditate_core::audio_files` instead.
    #[test]
    fn no_shell_code_reads_the_stored_file_path() {
        let files: Vec<_> = crate::test_src::rust_sources().iter().filter(|(p, _)| !p.starts_with("src/db/")).collect();
        assert!(files.len() > 10, "walked the shell sources");
        for (file, src) in files {
            let code = src.split("#[cfg(test)]\nmod tests").next().unwrap();
            for line in code.lines().filter(|l| !l.trim_start().starts_with("//")) {
                assert!(
                    !line.contains(".file_path"),
                    "{file} reads the stored file_path: {}",
                    line.trim(),
                );
            }
        }
    }

    /// An unexpected import error says "Import failed" and leaves its
    /// technical text to Diagnostics (the log is process-wide, so its
    /// call is checked in the source).
    #[test]
    fn an_unexpected_audio_error_says_import_failed() {
        use meditate_core::sound::AudioFileError;
        assert_eq!(super::audio_error_text(&AudioFileError::Other("qtdemux: bad atom".into())), "Couldn't import this file. Try another audio file.");
        assert_eq!(super::audio_error_text(&AudioFileError::NoAudioTrack), "This file has no audio track. Pick an audio file.");
        assert_eq!(super::audio_error_text(&AudioFileError::TooLargeToSync), "Over 100 MB, too large to sync. Pick a smaller file.");
        let src = source("src/sound.rs");
        assert!(fn_body(&src, "fn audio_error_text(").contains("meditate_core::log(\"audio.import\", e);"));
    }

    /// A guided preview takes the preview slot the way a bell preview
    /// does: the replaced one hears it stopped, and it starts through
    /// `start`, so a Bluetooth output gets its lead-in first (#390).
    #[test]
    fn every_preview_plays_through_one_slot() {
        crate::gtk_test::run(|| {
            let (app, sound) = bell_host();
            let bell = play_preview(&sound, BellVolume::default());
            let heard = std::rc::Rc::new(std::cell::Cell::new(false));
            let told = heard.clone();
            bell.connect_notify_local(Some("playing"), move |_, _| told.set(true));
            let file = app.with_db(|db| meditate_core::db::list_guided_files_from_db(db).unwrap()).unwrap().remove(0);
            let guided = play_guided_preview(&file);
            assert!(!bell.is_playing() && heard.get(), "the replaced one stopped, and its row heard it");
            assert_eq!(slots().preview.as_ref(), Some(&guided), "one slot");
            assert!(guided.is_muted(), "started through `start`, as every player");
            // Its row in the guided chooser plays through here.
            assert!(source("src/guided.rs").contains("crate::sound::play_guided_preview(&playing)"));
        });
    }

    /// Every bell player comes from `media_for_bell_sound`, which applies
    /// the bell volume, so no bell path can skip it. The only other
    /// player is the guided-file preview: voice audio, not a bell.
    #[test]
    fn every_bell_player_gets_the_bell_volume() {
        let src = source("src/sound.rs");
        let code = &src[..src.find("#[cfg(test)]\nmod tests").unwrap()];
        let creators: Vec<&str> = code
            .match_indices("MediaFile::for_")
            .map(|(at, _)| {
                let head = &code[..at];
                let fn_at = head.rfind("\nfn ").max(head.rfind("\npub fn ")).unwrap();
                let name = &code[fn_at..].split_once("fn ").unwrap().1;
                &name[..name.find('(').unwrap()]
            })
            .collect();
        assert!(
            // The lead-in noise plays at its own fixed level, not a bell's.
            creators.iter().all(|f| ["media_for_bell_sound", "play_guided_preview", "lead_in"].contains(f)),
            "MediaFile created outside media_for_bell_sound: {creators:?}",
        );
        crate::gtk_test::run(|| {
            let (_app, sound) = bell_host();
            let media = play_preview(&sound, BellVolume::from_percent(40.0));
            assert!(crate::gtk_test::plays_at(&media, 40.0), "the bell's own volume");
        });
    }

    /// Each session bell plays at the volume its effect carries.
    #[test]
    fn every_session_bell_plays_at_its_own_volume() {
        crate::gtk_test::run(|| {
            use gtk::subclass::prelude::ObjectSubclassIsExt;
            use meditate_core::bell_volume::BellSlot;
            use meditate_core::bells::{edit_slot_bell, SlotEdit};
            let (_app, _window, view) = crate::gtk_test::timer_host_with(|db| {
                crate::gtk_test::starting_bell(db, 30.0);
                let end = SlotEdit { on: Some(true), volume: Some(BellVolume::from_percent(90.0)), ..Default::default() };
                edit_slot_bell(db, BellSlot::End(meditate_core::SessionMode::Timer), &end).unwrap();
                db.set_setting(meditate_core::settings_keys::INTERVAL_BELLS_ACTIVE_KEY, "true").unwrap();
                let mut every_5_min = db.list_interval_bells().unwrap().remove(0);
                every_5_min.volume = BellVolume::from_percent(60.0);
                db.update_interval_bell(&every_5_min).unwrap();
            });
            let imp = view.imp();
            imp.on_start();
            let at = |m: Option<gtk::MediaFile>, p| m.is_some_and(|m| crate::gtk_test::plays_at(&m, p));
            assert!(at(slots().starting, 30.0), "the starting bell");
            imp.advance(std::time::Duration::from_secs(300));
            assert!(at(slots().interval.pop(), 60.0), "the interval bell");
            imp.advance(std::time::Duration::from_secs(1200));
            assert!(at(slots().end, 90.0), "the end bell");
        });
    }

    #[test]
    fn no_other_module_creates_a_media_player() {
        let offenders: Vec<_> = crate::test_src::rust_sources().iter()
            .filter(|(p, src)| p != "src/sound.rs" && src.contains("MediaFile::for_"))
            .map(|(p, _)| p)
            .collect();
        assert!(offenders.is_empty(), "play bells through crate::sound: {offenders:?}");
    }
}
