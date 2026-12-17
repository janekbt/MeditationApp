//! Every Kotlin method Rust calls: class, name and JNI signature, in
//! one table. `jni_call::call` takes one of these; a test checks each
//! against its `@JvmStatic fun` in `kotlin/`, since a renamed or
//! retyped method only shows on the phone as a logged NoSuchMethodError.

pub struct Method {
    pub class: &'static str,
    pub name: &'static str,
    /// For the test against Kotlin; the app uses `jni`.
    #[cfg(test)]
    pub sig: &'static str,
    /// `name` and `sig` as JNI wants them, checked when compiling.
    #[cfg(target_os = "android")]
    pub jni: (&'static jni::strings::JNIStr, jni::signature::MethodSignature<'static, 'static>),
}

const ABOUT: &str = "io.github.janekbt.Meditate.MeditateAbout";
const AUDIO: &str = "io.github.janekbt.Meditate.MeditateAudio";
const EVENTS: &str = "io.github.janekbt.Meditate.MeditateEvents";
const GUIDED: &str = "io.github.janekbt.Meditate.MeditateGuided";
const HAPTICS: &str = "io.github.janekbt.Meditate.MeditateHaptics";
const IMPORT: &str = "io.github.janekbt.Meditate.MeditateGuidedImport";
const INSETS: &str = "io.github.janekbt.Meditate.MeditateInsets";
const KEYCHAIN: &str = "io.github.janekbt.Meditate.MeditateKeychain";
const LOCAL: &str = "io.github.janekbt.Meditate.MeditateLocalFolder";
const PICKER: &str = "io.github.janekbt.Meditate.MeditateGuidedPicker";
const SCREEN: &str = "io.github.janekbt.Meditate.MeditateScreen";
const SERVICE: &str = "io.github.janekbt.Meditate.MeditateSessionService";
const WIDGET: &str = "io.github.janekbt.Meditate.MeditateWidget";

macro_rules! methods {
    ($($id:ident = $class:ident $name:literal $sig:literal $(=> $native:path)?;)*) => {
        $(pub const $id: Method = Method {
            class: $class,
            name: $name,
            #[cfg(test)]
            sig: $sig,
            #[cfg(target_os = "android")]
            jni: (jni::jni_str!($name), jni::jni_sig!($sig)),
        };)*
        #[cfg(test)]
        pub const ALL: &[Method] = &[$($id),*];
        /// The Rust functions behind Kotlin's `external fun`s, each with its method.
        #[cfg(target_os = "android")]
        pub fn natives() -> Vec<(&'static Method, *mut std::ffi::c_void)> {
            [$(native!($id $(, $native)?)),*].into_iter().flatten().collect()
        }
    };
}

#[cfg(target_os = "android")]
macro_rules! native {
    ($id:ident) => {
        None
    };
    ($id:ident, $native:path) => {
        Some((&$id, $native as *mut std::ffi::c_void))
    };
}

methods! {
    FORMAT_DATE = ABOUT "formatDate" "(Ljava/lang/String;III)Ljava/lang/String;";
    FIRST_DAY_OF_WEEK = ABOUT "firstDayOfWeek" "()I";
    LOCALE_TAG = ABOUT "localeTag" "()Ljava/lang/String;";
    SET_LOCALE = ABOUT "setLocale" "(Landroid/content/Context;Ljava/lang/String;)V";
    RESTART = ABOUT "restart" "(Landroid/content/Context;)V";
    GROUPING_SEPARATOR = ABOUT "groupingSeparator" "()Ljava/lang/String;";
    VERSION_NAME = ABOUT "versionName" "(Landroid/content/Context;)Ljava/lang/String;";
    TIME_FORMAT = ABOUT "timeFormat" "(Landroid/content/Context;)Ljava/lang/String;";
    OPEN_URL = ABOUT "openUrl" "(Landroid/content/Context;Ljava/lang/String;)V";
    COPY_TEXT = ABOUT "copyText" "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V";
    SHARE_TEXT = ABOUT "shareText" "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V";
    PLAY = AUDIO "play" "(Landroid/content/Context;Ljava/lang/String;ZI[FI[F[S)J";
    PLAY_BELL = AUDIO "playBell" "(Landroid/content/Context;ILjava/lang/String;ZI[FI[F[S)J";
    SET_VOLUME = AUDIO "setVolume" "(Landroid/content/Context;ZI[FI[F)V";
    ALARM_STEPS = AUDIO "alarmSteps" "(Landroid/content/Context;)[F";
    MEDIA_STEPS = AUDIO "mediaSteps" "(Landroid/content/Context;)[F";
    HEADPHONE_STEPS = AUDIO "headphoneSteps" "(Landroid/content/Context;)[F";
    RECOVER_ALARM_VOLUME = AUDIO "recoverAlarmVolume" "(Landroid/content/Context;)V";
    AUDIO_STOP = AUDIO "stop" "(Landroid/content/Context;)V";
    PREVIEW_PLAYING = AUDIO "previewPlaying" "()Z";
    OPEN_EXPORT = PICKER "openExport" "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)V";
    OPEN_FOR = PICKER "openFor" "(Landroid/content/Context;Ljava/lang/String;[Ljava/lang/String;)V";
    START_AUDIO = GUIDED "startAudio" "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;JZ)Z";
    PAUSE_AUDIO = GUIDED "pauseAudio" "()V";
    RESUME_AUDIO = GUIDED "resumeAudio" "(Landroid/content/Context;)V";
    STOP_AUDIO = GUIDED "stopAudio" "(Landroid/content/Context;)V";
    TAKE_EVENTS = EVENTS "take" "()Ljava/lang/String;";
    IMPORT_PROGRESS = EVENTS "progress" "(Ljava/lang/String;)I";
    IMPORT_CANCEL = EVENTS "cancel" "(Ljava/lang/String;)V";
    START_IMPORT = IMPORT "startImport" "(Ljava/lang/String;Ljava/lang/String;J)V";
    SCAN = LOCAL "scan" "(Landroid/content/Context;Ljava/lang/String;)V";
    READ_LENGTHS = LOCAL "readLengths" "(Landroid/content/Context;Ljava/lang/String;[J[Ljava/lang/String;)V";
    HAS_AMPLITUDE_CONTROL = HAPTICS "hasAmplitudeControl" "(Landroid/content/Context;)Z";
    VIBRATE_WAVEFORM = HAPTICS "vibrateWaveform" "(Landroid/content/Context;[J[IZ)Z";
    HAPTICS_CANCEL = HAPTICS "cancel" "(Landroid/content/Context;)V";
    GET_INSETS = INSETS "getInsets" "(Landroid/app/Activity;)[F";
    STORE_PASSWORD = KEYCHAIN "storePassword" "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)Z";
    READ_PASSWORD = KEYCHAIN "readPassword" "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;";
    SET_KEEP_AWAKE = SCREEN "setKeepAwake" "(Landroid/app/Activity;Z)V";
    SYSTEM_COLORS = SCREEN "systemColors" "(Landroid/content/Context;[Ljava/lang/String;)[I";
    WIDGET_REFRESH = WIDGET "refresh" "(Landroid/content/Context;)V";
    SERVICE_START = SERVICE "start" "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V";
    SET_DND = SERVICE "setDnd" "(Landroid/content/Context;Z)V";
    DND_ACCESS = SERVICE "dndAccess" "(Landroid/content/Context;)Z";
    ASK_DND_ACCESS = SERVICE "askDndAccess" "(Landroid/content/Context;)Z";
    SERVICE_STOP = SERVICE "stop" "(Landroid/content/Context;)V";
    SERVICE_STOP_LEFTOVER = SERVICE "stopLeftover" "(Landroid/content/Context;)V";
    SERVICE_PAUSE = SERVICE "pause" "(Landroid/content/Context;)V";
    SERVICE_RESUME = SERVICE "resume" "(Landroid/content/Context;)V";
    NOTIFY_COMPLETE = SERVICE "notifyComplete" "(Landroid/content/Context;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V";
    SHOW_BUTTONS = SERVICE "showButtons" "(Landroid/content/Context;Ljava/lang/String;)V";
    VOID_CONTROLS = SERVICE "voidControls" "(Landroid/content/Context;Z)V";
    CLEAR_COMPLETE = SERVICE "clearComplete" "(Landroid/content/Context;)V";
    // Rust functions Kotlin calls (`external fun`), see `jni_call::register_natives`.
    RAISE = AUDIO "raise" "([I)[I" => crate::alarm_volume::native::raise;
    RESTORE_STEP = AUDIO "restoreStep" "(IIII)I" => crate::alarm_volume::native::restore_step;
    LEAD_RATE = AUDIO "leadRate" "()I" => crate::alarm_volume::native::lead_rate;
    LATE_MS = AUDIO "lateMs" "()J" => crate::alarm_volume::native::late_ms;
    VOID_FEED = SERVICE "voidFeed" "(JFFFZ)I" => crate::void_controls::native::feed;
    VOID_RESET = SERVICE "voidReset" "(Z)V" => crate::void_controls::native::reset;
}
