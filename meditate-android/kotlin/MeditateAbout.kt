// About + diagnostics helpers (parity: GTK's AdwAboutDialog with
// its Troubleshooting/debug-info view). Small platform verbs the
// Rust side can't reach directly: the real installed versionName,
// clipboard writes, the share sheet, and opening a URL in the
// browser. Called from Rust (src/about.rs).

package io.github.janekbt.Meditate

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.util.Log

object MeditateAbout {
    private const val TAG = "MeditateAbout"

    // Each getter returns null when it fails; Rust picks the fallback.

    /// The installed APK's versionName — the one source of truth
    /// (build.gradle), not a hardcoded mirror that can drift.
    @JvmStatic
    fun versionName(context: Context): String? = try {
        context.packageManager
            .getPackageInfo(context.packageName, 0)
            .versionName
    } catch (e: Exception) {
        Log.w(TAG, "versionName failed: $e")
        null
    }

    /// Full BCP-47 tag ("de-DE", "pt-BR", …) for bundled-
    /// translation selection (P8 i18n) — regional variants like
    /// pt-BR/zh-CN need the region to pick the right bundle.
    @JvmStatic
    fun localeTag(): String? =
        locale().toLanguageTag()

    /// "24" when the system uses 24-hour time, else
    /// "12|<AM>|<PM>|<pattern>" with the locale's day-period markers
    /// and its 12-hour pattern ("h:mm a", "ah:mm"), which says where
    /// the marker goes; the Rust side renders times accordingly.
    @JvmStatic
    fun timeFormat(context: Context): String? = try {
        if (android.text.format.DateFormat.is24HourFormat(context)) {
            "24"
        } else {
            val sym = java.text.DateFormatSymbols.getInstance(locale())
            val pattern = android.text.format.DateFormat.getBestDateTimePattern(locale(), "hma")
            "12|" + sym.amPmStrings[0] + "|" + sym.amPmStrings[1] + "|" + pattern
        }
    } catch (e: Exception) {
        Log.w(TAG, "timeFormat failed: $e")
        null
    }

    /// The locale's digit-grouping separator ("." for de,
    /// "\u202F" for fr, "," for en …) — Rust groups large
    /// stat numbers with it.
    @JvmStatic
    fun groupingSeparator(): String? = try {
        java.text.DecimalFormatSymbols.getInstance(locale())
            .groupingSeparator.toString()
    } catch (e: Exception) {
        Log.w(TAG, "groupingSeparator failed: $e")
        null
    }

    // One formatter per locale and skeleton: Stats and the Log format
    // dozens of dates per refresh.
    private val formats = HashMap<Pair<java.util.Locale, String>, java.text.SimpleDateFormat>()

    /// `year-month-day` written the locale's way for an ICU
    /// skeleton ("MMMd" → "Oct 9" / "9. Okt."); null on failure, so
    /// Rust falls back to English.
    @JvmStatic
    fun formatDate(skeleton: String, year: Int, month: Int, day: Int): String? = try {
        val locale = locale()
        val cal = java.util.Calendar.getInstance(locale).apply {
            clear()
            set(year, month - 1, day)
        }
        synchronized(formats) {
            val fmt = formats.getOrPut(locale to skeleton) {
                val pattern = android.text.format.DateFormat.getBestDateTimePattern(locale, skeleton)
                java.text.SimpleDateFormat(pattern, locale)
            }
            // The zone of now, as `cal`'s: the phone may have moved since.
            fmt.timeZone = cal.timeZone
            fmt.format(cal.time)
        }
    } catch (e: Exception) {
        Log.w(TAG, "formatDate failed: $e")
        null
    }

    /// The locale's first weekday, 1 = Sunday … 7 = Saturday.
    @JvmStatic
    fun firstDayOfWeek(): Int = try {
        java.util.Calendar.getInstance(locale()).firstDayOfWeek
    } catch (e: Exception) {
        Log.w(TAG, "firstDayOfWeek failed: $e")
        0
    }

    @JvmStatic
    fun copyText(context: Context, label: String, text: String) {
        try {
            val cm = context.getSystemService(Context.CLIPBOARD_SERVICE)
                as ClipboardManager
            cm.setPrimaryClip(ClipData.newPlainText(label, text))
        } catch (e: Exception) {
            Log.w(TAG, "copyText failed: $e")
        }
    }

    @JvmStatic
    fun shareText(context: Context, subject: String, text: String) {
        try {
            val send = Intent(Intent.ACTION_SEND).apply {
                type = "text/plain"
                putExtra(Intent.EXTRA_SUBJECT, subject)
                putExtra(Intent.EXTRA_TEXT, text)
            }
            context.startActivity(
                Intent.createChooser(send, subject)
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        } catch (e: Exception) {
            Log.w(TAG, "shareText failed: $e")
        }
    }

    /// The language picked in Preferences, kept here as well: Android
    /// resets the default locale on a configuration change (dark mode).
    @Volatile
    private var picked: java.util.Locale? = null

    private fun locale(): java.util.Locale = picked ?: java.util.Locale.getDefault()

    /// Format in `tag` from now on, for this process; null: the app's
    /// own locale again (the phone's, or a language Android set for it).
    @JvmStatic
    fun setLocale(context: Context, tag: String?) {
        val locale = tag?.let { java.util.Locale.forLanguageTag(it) }
        picked = locale
        java.util.Locale.setDefault(locale ?: context.resources.configuration.locales.get(0))
    }

    /// Start the app afresh, as for a new language: a new task from
    /// the launcher intent, then this process ends, so the Rust side
    /// starts clean.
    @JvmStatic
    fun restart(context: Context) {
        try {
            val launch = MeditateSessionService.appLaunch(context, Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
            if (launch == null) {
                Log.w(TAG, "restart: no launch intent")
                return
            }
            context.startActivity(launch)
            Runtime.getRuntime().exit(0)
        } catch (e: Exception) {
            Log.w(TAG, "restart failed: $e")
        }
    }

    @JvmStatic
    fun openUrl(context: Context, url: String) {
        try {
            context.startActivity(
                Intent(Intent.ACTION_VIEW, Uri.parse(url))
                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
            )
        } catch (e: Exception) {
            Log.w(TAG, "openUrl failed: $e")
        }
    }
}
