//! Bell and preview sound through `MeditateAudio`: `play` plays a
//! sound by absolute file path (the path `sounds::extract` wrote into
//! `bell_sounds`); `stop` halts any in-flight playback (preview Stop
//! / supersede).

#![cfg(target_os = "android")]

use android_activity::AndroidApp;
use crate::alarm_volume::Levels;
use crate::jni_call::{call, Arg};
use crate::kotlin;

/// Play the OGG at `path` (an absolute file path from
/// `bell_sounds.file_path`). Supersedes any sound already
/// playing — preview and the session-end cue share one slot, so
/// a new tap stops the previous like the GTK preview slot does.
/// Failures are logged, never propagated (a missing file or a
/// JNI hiccup must not break the session flow). `lead` is the
/// wake-up lead-in's samples, empty while it is off; the player plays
/// them only before a Bluetooth output. Returns the clip duration plus
/// its lead-in wait in ms (0 if unknown / on failure) so the preview
/// can bound its pill auto-revert.
pub fn play(app: &AndroidApp, path: &str, level: &Levels, lead: &[i16]) -> i64 {
    if path.is_empty() {
        return 0;
    }
    let (main, head) = (&level.main.gains, &level.headphones.gains);
    let args = [
        Arg::Ctx, Arg::Str(path), Arg::Bool(level.as_media), Arg::Int(level.main.step), Arg::Floats(main),
        Arg::Int(level.headphones.step), Arg::Floats(head), Arg::Shorts(lead),
    ];
    call(app, &kotlin::PLAY, &args).unwrap_or(0)
}

/// Ring a session bell on its player slot (`app::bell_channel_slot`
/// of core's `FireChannel`): it replaces only the previous bell on
/// the same Starting / End slot, and interval bells stack, so bells
/// no longer cut each other off. Failures are logged, never
/// propagated. Returns the ms the bell waits for its lead-in (`lead`
/// as for `play`), so its vibration can wait too.
pub fn play_bell(app: &AndroidApp, slot: i32, path: &str, level: &Levels, lead: &[i16]) -> i64 {
    if path.is_empty() {
        return 0;
    }
    let (main, head) = (&level.main.gains, &level.headphones.gains);
    let args = [
        Arg::Ctx, Arg::Int(slot), Arg::Str(path), Arg::Bool(level.as_media), Arg::Int(level.main.step),
        Arg::Floats(main), Arg::Int(level.headphones.step), Arg::Floats(head), Arg::Shorts(lead),
    ];
    call(app, &kotlin::PLAY_BELL, &args).unwrap_or(0)
}

/// Apply a new bell level to the preview ringing right now, if any.
pub fn set_volume(app: &AndroidApp, level: &Levels) {
    let args = [
        Arg::Ctx, Arg::Bool(level.as_media), Arg::Int(level.main.step), Arg::Floats(&level.main.gains),
        Arg::Int(level.headphones.step), Arg::Floats(&level.headphones.gains),
    ];
    call::<()>(app, &kotlin::SET_VOLUME, &args);
}

/// The alarm stream's steps and their loudness on the speaker:
/// `[min, max, dB of each step...]` (no dB before Android 9); `None`
/// on failure.
pub fn alarm_steps(app: &AndroidApp) -> Option<Vec<f32>> {
    report_steps(app, &kotlin::ALARM_STEPS)
}

/// The media stream's steps and their loudness on the speaker, as
/// `alarm_steps` does for the alarm.
pub fn media_steps(app: &AndroidApp) -> Option<Vec<f32>> {
    report_steps(app, &kotlin::MEDIA_STEPS)
}

/// The media stream's steps and their loudness in wired headphones,
/// which stand for every kind of headphones.
pub fn headphone_steps(app: &AndroidApp) -> Option<Vec<f32>> {
    report_steps(app, &kotlin::HEADPHONE_STEPS)
}

fn report_steps(app: &AndroidApp, m: &kotlin::Method) -> Option<Vec<f32>> {
    let steps = call(app, m, &[Arg::Ctx])?;
    meditate_core::log("audio.steps", &format!("{} {steps:?}", m.name));
    Some(steps)
}

/// Put the user's alarm and media volume back if the app died while a
/// bell had it raised.
pub fn recover_alarm_volume(app: &AndroidApp) {
    call::<()>(app, &kotlin::RECOVER_ALARM_VOLUME, &[Arg::Ctx]);
}

/// Stop + release everything playing: the preview and every session
/// bell.
pub fn stop(app: &AndroidApp) {
    call::<()>(app, &kotlin::AUDIO_STOP, &[Arg::Ctx]);
}

/// Whether the preview still plays (it ends on its own, or the player
/// stops it when headphones are plugged in or pulled); `None` when the
/// player can't be asked.
pub fn preview_playing(app: &AndroidApp) -> Option<bool> {
    call(app, &kotlin::PREVIEW_PLAYING, &[])
}
