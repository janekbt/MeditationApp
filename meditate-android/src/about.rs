//! About and locale bridge over `MeditateAbout`: the installed
//! version, the phone's locale conventions, the clipboard, the share
//! sheet and links. Each falls back to a fixed value when Kotlin
//! fails (logged by `jni_call::call`).

#![cfg(target_os = "android")]

use android_activity::AndroidApp;

use crate::jni_call::{call, call_str, Arg};
use crate::kotlin;

/// The installed APK's versionName; "?" on failure.
pub fn version_name(app: &AndroidApp) -> String {
    call_str(app, &kotlin::VERSION_NAME, &[Arg::Ctx]).unwrap_or_else(|| "?".into())
}

/// The locale tag in use ("de-DE", "pt-BR", …): the language picked in
/// Preferences once `set_locale` has run, else the phone's; "en" on failure.
pub fn locale_tag(app: &AndroidApp) -> String {
    call_str(app, &kotlin::LOCALE_TAG, &[]).unwrap_or_else(|| "en".into())
}

/// System clock convention: "24", or "12|<AM>|<PM>|<pattern>"; "24"
/// on failure.
pub fn time_format(app: &AndroidApp) -> String {
    call_str(app, &kotlin::TIME_FORMAT, &[Arg::Ctx]).unwrap_or_else(|| "24".into())
}

/// Locale digit-grouping separator; "" (no grouping) on failure.
pub fn grouping_separator(app: &AndroidApp) -> String {
    call_str(app, &kotlin::GROUPING_SEPARATOR, &[]).unwrap_or_default()
}

/// `date` written the locale's way for an ICU skeleton ("MMMd" →
/// "Oct 9" / "9. Okt."); None on failure.
pub fn format_date(app: &AndroidApp, skeleton: &str, date: chrono::NaiveDate) -> Option<String> {
    use chrono::Datelike;
    let args = [Arg::Str(skeleton), Arg::Int(date.year()), Arg::Int(date.month() as i32), Arg::Int(date.day() as i32)];
    call_str(app, &kotlin::FORMAT_DATE, &args).filter(|s| !s.is_empty())
}

/// The locale's first weekday as java.util.Calendar numbers it
/// (1 = Sunday); 0 on failure.
pub fn first_day_of_week(app: &AndroidApp) -> i32 {
    call(app, &kotlin::FIRST_DAY_OF_WEEK, &[]).unwrap_or(0)
}

/// Copy `text` to the system clipboard under `label`.
pub fn copy_text(app: &AndroidApp, label: &str, text: &str) {
    call::<()>(app, &kotlin::COPY_TEXT, &[Arg::Ctx, Arg::Str(label), Arg::Str(text)]);
}

/// Open the system share sheet with `text` (subject `subject`).
pub fn share_text(app: &AndroidApp, subject: &str, text: &str) {
    call::<()>(app, &kotlin::SHARE_TEXT, &[Arg::Ctx, Arg::Str(subject), Arg::Str(text)]);
}

/// Format in `tag` from now on (the language picked in Preferences);
/// `None`: the phone's own again.
pub fn set_locale(app: &AndroidApp, tag: Option<&str>) {
    call::<()>(app, &kotlin::SET_LOCALE, &[Arg::Ctx, Arg::OptStr(tag)]);
}

/// Start the app afresh; this process ends.
pub fn restart(app: &AndroidApp) {
    call::<()>(app, &kotlin::RESTART, &[Arg::Ctx]);
}

/// Open `url` in the default browser.
pub fn open_url(app: &AndroidApp, url: &str) {
    call::<()>(app, &kotlin::OPEN_URL, &[Arg::Ctx, Arg::Str(url)]);
}
