// Foreground service that keeps a meditation session alive across
// screen-off and app-switch. Without it, locking the screen during a
// session lets the OS background-throttle the app: Slint stops
// ticking, end-bells wouldn't fire on time, and the OS would
// eventually kill the process. Its type is `mediaPlayback`: the
// session plays bells and guided tracks.
//
// Lifecycle: the Slint side (Rust) drives this — `start(context)`
// is called when AppState transitions Idle → Active, `stop(context)`
// when Active → Idle / Finished. The service itself doesn't drive
// the timer; the Rust tick loop continues to do that whenever the
// app's process is alive, and the foreground service is what keeps
// the process alive.

package io.github.janekbt.Meditate

import android.Manifest
import android.app.Activity
import android.app.AutomaticZenRule
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.drawable.Icon
import android.hardware.Sensor
import android.hardware.SensorEvent
import android.hardware.SensorEventListener
import android.hardware.SensorManager
import android.media.AudioDeviceCallback
import android.media.AudioDeviceInfo
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.provider.Settings
import android.service.notification.Condition
import android.service.notification.ZenPolicy
import android.util.Log
import android.view.KeyEvent

class MeditateSessionService : Service() {
    companion object {
        // Distinct constants for the two intent actions so a future
        // mid-session-update intent can be added without colliding.
        const val ACTION_START_SESSION = "io.github.janekbt.Meditate.START_SESSION"
        const val ACTION_STOP_SESSION = "io.github.janekbt.Meditate.STOP_SESSION"
        const val ACTION_PAUSE_SESSION = "io.github.janekbt.Meditate.PAUSE_SESSION"
        const val ACTION_RESUME_SESSION = "io.github.janekbt.Meditate.RESUME_SESSION"
        const val ACTION_SHOW_BUTTONS = "io.github.janekbt.Meditate.SHOW_BUTTONS"
        const val ACTION_TAP = "io.github.janekbt.Meditate.TAP"
        const val ACTION_VOID_CONTROLS = "io.github.janekbt.Meditate.VOID_CONTROLS"
        const val EXTRA_PAYLOAD = "payload"
        const val EXTRA_CODE = "code"

        // Button codes, as in src/app.rs (RunButton::code, SessionTap::from_code).
        const val MEDIA_PAUSE = 0
        const val MEDIA_RESUME = 1
        const val MEDIA_SAVE = 2
        const val MEDIA_ADD = 3
        const val MEDIA_DISCARD = 4
        const val TAG = "MeditateSession"
        const val MEDIA_HEADPHONES = 5
        // After the gestures' 6 to 8 (Rust's detector): the audio left
        // the headphones, and media plays on headphones again (#33).
        const val MEDIA_HEADPHONES_GONE = 9
        const val MEDIA_HEADPHONES_BACK = 10
        // A tap wakes the phone this long, so a paused session (no
        // session wake lock) still reaches the next Rust tick.
        const val TAP_WAKE_MS = 10_000L

        // Persistent notification slot. Stable across start/stop so
        // a stop-then-start within the same process re-uses the
        // same notification ID without leaving an orphan in the
        // shade.
        const val NOTIFICATION_ID = 1
        const val CHANNEL_ID = "meditate_session"

        // Wake-lock window and its renewal period (see wakeLock).
        const val WAKE_LOCK_WINDOW_MS = 60 * 60 * 1000L
        const val WAKE_LOCK_RENEW_MS = 30 * 60 * 1000L

        // "Meditation complete": its own slot and channel. The session
        // notification is silent/low and is removed with the service,
        // while this one has to outlive the session and show in the
        // status bar. Silent too, because the end bell already rang.
        const val COMPLETE_NOTIFICATION_ID = 2
        const val COMPLETE_CHANNEL_ID = "meditate_complete"

        // The session's texts on the start intent, translated by Rust.
        const val EXTRA_RUNNING = "running"
        const val EXTRA_CHANNEL = "channel"
        const val EXTRA_CHANNEL_ABOUT = "channel_about"

        // Meditate's own Do Not Disturb rule (#35), found by its condition.
        val DND_CONDITION: Uri = Uri.parse("condition://io.github.janekbt.Meditate/session")

        // requestPermissions request code. Value is arbitrary — we
        // never read the callback (no override of
        // onRequestPermissionsResult on the NativeActivity), the
        // grant just lands in the package's permission state and the
        // *next* start() call picks it up. 4242 is just a number.
        const val PERMISSION_REQUEST_CODE = 4242

        /// Kicks the foreground service from Rust via JNI. Called
        /// from `meditate-android/src/service.rs::start`. The
        /// `Context` argument is the host activity (NativeActivity);
        /// `startForegroundService` requires a Context with
        /// FOREGROUND_SERVICE permission, which the manifest grants
        /// app-wide.
        ///
        /// Also opportunistically requests POST_NOTIFICATIONS on
        /// Android 13+ if it hasn't been granted yet. The dialog is
        /// async; the service still starts in the background, just
        /// without a visible notification until the user grants. We
        /// don't gate service start on the result — silent operation
        /// is the documented degraded mode.
        @JvmStatic
        fun start(context: Context, running: String, channel: String, channelAbout: String) {
            ensureNotificationPermission(context)
            val intent = Intent(context, MeditateSessionService::class.java).apply {
                action = ACTION_START_SESSION
                putExtra(EXTRA_RUNNING, running)
                putExtra(EXTRA_CHANNEL, channel)
                putExtra(EXTRA_CHANNEL_ABOUT, channelAbout)
            }
            context.startForegroundService(intent)
        }

        private fun ensureNotificationPermission(context: Context) {
            // POST_NOTIFICATIONS only became a runtime permission in
            // Android 13 (TIRAMISU, API 33). On 26..=32 the manifest
            // entry is enough; the system grants it at install time.
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return
            val granted = context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
            if (granted) return
            // requestPermissions needs an Activity host — only the
            // Activity can route the result back through Android's
            // permission UI. Rust always passes the NativeActivity
            // here, but the cast is defensive in case some future
            // entry point passes a service / application Context.
            val activity = context as? Activity ?: return
            activity.requestPermissions(
                arrayOf(Manifest.permission.POST_NOTIFICATIONS),
                PERMISSION_REQUEST_CODE,
            )
        }

        /// Posted from Rust when a session reaches its planned end
        /// while the app is in the background (GTK sends the same
        /// notification when its window isn't focused); the texts come
        /// translated. Tapping opens the app and dismisses it.
        @JvmStatic
        fun notifyComplete(context: Context, channelName: String, title: String, body: String) {
            val mgr = context.getSystemService(NotificationManager::class.java)
            val channel = NotificationChannel(
                COMPLETE_CHANNEL_ID,
                channelName,
                NotificationManager.IMPORTANCE_DEFAULT,
            ).apply {
                setSound(null, null)
                enableVibration(false)
            }
            mgr.createNotificationChannel(channel)
            val notification = Notification.Builder(context, COMPLETE_CHANNEL_ID)
                .setContentTitle(title)
                .setContentText(body)
                .setSmallIcon(R.drawable.ic_launcher_foreground)
                .setAutoCancel(true)
                .setContentIntent(launchIntent(context))
                .build()
            mgr.notify(COMPLETE_NOTIFICATION_ID, notification)
        }

        /// Withdraws a stale "Meditation complete" once the app is back
        /// in front or the next session starts.
        @JvmStatic
        fun clearComplete(context: Context) {
            context.getSystemService(NotificationManager::class.java)
                .cancel(COMPLETE_NOTIFICATION_ID)
        }

        /// The app's launcher activity with `flags`; null without one.
        fun appLaunch(context: Context, flags: Int): Intent? =
            context.packageManager.getLaunchIntentForPackage(context.packageName)?.addFlags(flags)

        /// Launcher activity brought to front (SINGLE_TOP + CLEAR_TOP
        /// so the in-flight Slint UI isn't replaced by a duplicate).
        fun launchIntent(context: Context): PendingIntent {
            val launch = appLaunch(context, Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP) ?: Intent()
            // FLAG_IMMUTABLE is mandatory on Android 12+ (API 31) for any
            // PendingIntent we don't need to mutate post-construction. We
            // never read extras out of this intent, so immutable is fine.
            return PendingIntent.getActivity(
                context,
                0,
                launch,
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
        }

        // Send `action` (with `extras`) to the running service.
        private fun send(context: Context, action: String, extras: Intent.() -> Unit = {}) {
            context.startService(Intent(context, MeditateSessionService::class.java).setAction(action).apply(extras))
        }

        @JvmStatic
        fun stop(context: Context) = send(context, ACTION_STOP_SESSION)

        @JvmStatic
        fun dndAccess(context: Context): Boolean =
            context.getSystemService(NotificationManager::class.java).isNotificationPolicyAccessGranted

        @JvmStatic
        fun askDndAccess(context: Context): Boolean =
            runCatching { context.startActivity(Intent(Settings.ACTION_NOTIFICATION_POLICY_ACCESS_SETTINGS)) }.isSuccess

        /// Meditate's own Do Not Disturb rule on or off: the user's own
        /// Do Not Disturb and schedules stay as they are. Created on first
        /// use, again when the user or Android removed it. Rust turns it
        /// on and off in order on its own thread; a swipe and the next app
        /// start (after a kill) turn it off here.
        @JvmStatic
        fun setDnd(context: Context, on: Boolean) {
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q || !dndAccess(context)) return
            val nm = context.getSystemService(NotificationManager::class.java)
            runCatching {
                var id = nm.automaticZenRules.entries.firstOrNull { it.value.conditionId == DND_CONDITION }?.key
                if (id == null) {
                    if (!on) return
                    id = nm.addAutomaticZenRule(AutomaticZenRule(
                        "Meditate", null, ComponentName(context, MeditateDndRuleActivity::class.java), DND_CONDITION,
                        // The session's own bells and recordings sound whatever the user's policy mutes.
                        ZenPolicy.Builder().allowMedia(true).allowAlarms(true).build(),
                        NotificationManager.INTERRUPTION_FILTER_PRIORITY, true,
                    ))
                }
                nm.setAutomaticZenRuleState(id, Condition(DND_CONDITION, "Meditate", if (on) Condition.STATE_TRUE else Condition.STATE_FALSE))
            }.onFailure { Log.w(TAG, "Do Not Disturb rule: $it") }
        }

        /// Stop a service an earlier screen left running. stopService
        /// never creates one, so a cold start shows no media control.
        @JvmStatic
        fun stopLeftover(context: Context) {
            setDnd(context, false)
            context.stopService(Intent(context, MeditateSessionService::class.java))
        }

        /// A paused session lets the phone sleep; the service and its
        /// notification stay.
        @JvmStatic
        fun pause(context: Context) = send(context, ACTION_PAUSE_SESSION)

        /// The media control's buttons from Rust (service.rs
        /// show_buttons): the accent's ARGB, then "code<TAB>label" lines.
        @JvmStatic
        fun showButtons(context: Context, payload: String) =
            send(context, ACTION_SHOW_BUTTONS) { putExtra(EXTRA_PAYLOAD, payload) }

        // Rust (src/void_controls.rs), registered at startup by jni_call.rs:
        // a reading's gesture as a tap code, or -1; a fresh start.
        @JvmStatic
        external fun voidFeed(tMs: Long, x: Float, y: Float, z: Float, linear: Boolean): Int

        @JvmStatic
        external fun voidReset(linear: Boolean)

        /// The Void-Controls switch from Rust (service.rs
        /// set_void_controls).
        @JvmStatic
        fun voidControls(context: Context, on: Boolean) =
            send(context, ACTION_VOID_CONTROLS) { putExtra(EXTRA_PAYLOAD, on) }

        @JvmStatic
        fun resume(context: Context) = send(context, ACTION_RESUME_SESSION)
    }

    // MediaSession is the lever that pins our notification in the
    // Media-controls section of the notification shade (the slot
    // music players live in). Without it, the FGS notification lands
    // in the regular swipeable section — Android 14+ relaxed the
    // setOngoing-blocks-swipe rule, so Media is the only reliable
    // pin path. The session itself plays nothing; bells and the
    // guided track have their own players.
    private var mediaSession: MediaSession? = null

    // Set by START, so a SHOW_BUTTONS racing a stop can't post a
    // notification for a session that is over.
    private var started = false
    // The line shown before Rust sends one, from the start intent.
    private var running = ""
    private var buttons: List<Pair<Int, String>> = emptyList()
    private var accent: Int? = null
    // The header's title and line (the session's time), its bar, and
    // the lotus art drawn once per accent.
    private var title: String? = null
    private var line: String? = null
    private var total = 0L
    private var art: Bitmap? = null
    // Held in a field: a collected lock is released early.
    private var tapWakeLock: PowerManager.WakeLock? = null
    // Headphones going pause the session, coming back resume that pause
    // (Rust decides). "Noisy" comes first but only while media plays or an
    // app holds the audio; the device list also catches a silent Timer.
    private val noisy = object : BroadcastReceiver() {
        override fun onReceive(c: Context, i: Intent) = writeTap(MEDIA_HEADPHONES_GONE)
    }
    private val devices = object : AudioDeviceCallback() {
        override fun onAudioDevicesRemoved(removed: Array<out AudioDeviceInfo>) {
            if (removed.any(MeditateAudio::isHeadphones) && !MeditateAudio.anyHeadphones(this@MeditateSessionService)) writeTap(MEDIA_HEADPHONES_GONE)
        }
        override fun onAudioDevicesAdded(added: Array<out AudioDeviceInfo>) {
            if (added.any(MeditateAudio::isHeadphones)) writeTap(MEDIA_HEADPHONES_BACK)
        }
    }

    // Void-Controls: listening only while on during a session. A paused
    // session keeps the CPU awake while on, so turning face up still
    // reaches the listener.
    private var voidOn = false
    private var paused = false
    private val detector = VoidDetector()

    // The FGS keeps the *process* alive, but not the CPU: in Doze /
    // deep suspend the 200 ms Slint tick stops being scheduled and
    // interval/end bells fire late (CLOCK_BOOTTIME keeps elapsed
    // correct, so nothing is lost — just delayed). A partial wake
    // lock for the session's duration is the alarm-clock-grade
    // guarantee that the bell rings on time; battery cost over a
    // meditation-length window is negligible. The lock is taken
    // for an hour at a time and renewed every half hour while the
    // session runs, so a session of any length (up to 23 h, or an
    // open stopwatch / overtime) keeps it, and a leaked lock still
    // lapses within the hour.
    private var wakeLock: PowerManager.WakeLock? = null
    private val wakeLockHandler = Handler(Looper.getMainLooper())
    private val renewWakeLock = object : Runnable {
        override fun run() {
            val lock = wakeLock ?: return
            // Not reference-counted: acquiring again just restarts
            // the timeout window.
            runCatching { lock.acquire(WAKE_LOCK_WINDOW_MS) }
            wakeLockHandler.postDelayed(this, WAKE_LOCK_RENEW_MS)
        }
    }

    override fun onCreate() {
        super.onCreate()
        mediaSession = MediaSession(this, "Meditate").apply {
            setPlaybackState(
                PlaybackState.Builder()
                    // STATE_PLAYING + isActive=true is the combination
                    // Android uses to decide "this is active media,
                    // pin the notification". The position is
                    // unknown: the session itself streams nothing.
                    .setState(
                        PlaybackState.STATE_PLAYING,
                        PlaybackState.PLAYBACK_POSITION_UNKNOWN,
                        1.0f,
                    )
                    .build(),
            )
            setCallback(object : MediaSession.Callback() {
                override fun onCustomAction(action: String, extras: android.os.Bundle?) {
                    action.toIntOrNull()?.let { writeTap(it) }
                }

                override fun onMediaButtonEvent(mediaButtonIntent: Intent): Boolean {
                    val key = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        mediaButtonIntent.getParcelableExtra(Intent.EXTRA_KEY_EVENT, KeyEvent::class.java)
                    } else {
                        @Suppress("DEPRECATION")
                        mediaButtonIntent.getParcelableExtra(Intent.EXTRA_KEY_EVENT)
                    } ?: return false
                    val toggle = key.keyCode in listOf(
                        KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE,
                        KeyEvent.KEYCODE_HEADSETHOOK,
                        KeyEvent.KEYCODE_MEDIA_PLAY,
                        KeyEvent.KEYCODE_MEDIA_PAUSE,
                    )
                    if (!toggle) return false
                    if (key.action == KeyEvent.ACTION_DOWN && key.repeatCount == 0) {
                        writeTap(MEDIA_HEADPHONES)
                    }
                    return true
                }
            })
            isActive = true
        }
        runCatching {
            registerReceiver(noisy, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
            getSystemService(AudioManager::class.java).registerAudioDeviceCallback(devices, wakeLockHandler)
        }.onFailure { Log.w(TAG, "headphone watch failed: $it") }
    }

    // Hands the tap to the Rust tick (an event), which
    // checks it against the buttons the session offers right now.
    private fun writeTap(code: Int) {
        runCatching {
            val lock = tapWakeLock ?: getSystemService(PowerManager::class.java)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "Meditate:tap")
                .apply { setReferenceCounted(false) }
                .also { tapWakeLock = it }
            lock.acquire(TAP_WAKE_MS)
            MeditateEvents.post("tap", code.toString())
        }
    }

    // Android 13+ draws the media control from the playback state's
    // custom actions, the metadata (title, line, length, art) and the
    // playback position; older versions use the notification's text
    // and actions (buildNotification). The payload is the accent's
    // ARGB, the header (app.rs media_header), then the buttons.
    private fun showButtons(payload: String) {
        val lines = payload.split("\n")
        val newAccent = lines.first().toLongOrNull()?.toInt()
        val header = lines.getOrNull(1)?.split("\t")
        val newButtons = lines.drop(2).mapNotNull { line ->
            val (code, label) = line.split("\t", limit = 2).takeIf { it.size == 2 } ?: return@mapNotNull null
            code.toIntOrNull()?.let { it to label }
        }
        val session = mediaSession ?: return
        val newBar = header?.getOrNull(3).orEmpty()
        // Rust sends only a changed payload, and the bar's start is
        // exact (app.rs media_header), so a resent bar doesn't jump.
        buttons = newButtons
        session.setPlaybackState(playbackState(newBar))
        if (newAccent != null && newAccent != accent) {
            accent = newAccent
            art = lotusArt(newAccent)
        }
        if (header != null) {
            title = header.getOrNull(0)
            line = header.getOrNull(1)
            total = header.getOrNull(2)?.toLongOrNull() ?: 0L
        }
        session.setMetadata(
            MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, title ?: getString(R.string.app_name))
                .putString(MediaMetadata.METADATA_KEY_ARTIST, line ?: running)
                // No length, no bar: a session without an end.
                .apply { if (total > 0) putLong(MediaMetadata.METADATA_KEY_DURATION, total * 1000) }
                .apply { art?.let { putBitmap(MediaMetadata.METADATA_KEY_ART, it) } }
                .build(),
        )
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, buildNotification())
    }

    // A moving bar plays from its start on the boot clock, which is
    // elapsedRealtime's clock; a standing one plays at speed 0 where it
    // stands. Always PLAYING: SystemUI drops a paused session's control
    // after 10 minutes, and a long pause or overtime still needs it.
    // No seek action: the bar can't be dragged.
    private fun playbackState(bar: String): PlaybackState {
        val now = android.os.SystemClock.elapsedRealtime()
        val start = bar.toLongOrNull()
        val stand = bar.removePrefix("p").takeIf { bar.startsWith("p") }?.toLongOrNull()
        val state = PlaybackState.Builder().setState(
            PlaybackState.STATE_PLAYING,
            when {
                start != null -> (now - start).coerceAtLeast(0)
                stand != null -> stand
                else -> PlaybackState.PLAYBACK_POSITION_UNKNOWN
            },
            if (start != null) 1.0f else 0.0f,
            now,
        )
        for ((code, label) in buttons) {
            state.addCustomAction(
                PlaybackState.CustomAction.Builder(code.toString(), label, buttonIcon(code)).build(),
            )
        }
        return state.build()
    }

    private fun buttonIcon(code: Int): Int = when (code) {
        MEDIA_PAUSE -> R.drawable.ic_pause
        MEDIA_RESUME -> R.drawable.ic_play
        MEDIA_SAVE -> R.drawable.ic_check
        MEDIA_ADD -> R.drawable.ic_add
        MEDIA_DISCARD -> R.drawable.ic_close
        else -> R.drawable.ic_close // every code is one of the above (media_buttons)
    }

    // The app icon's white lotus on the accent colour. Large on
    // purpose: MediaSession scales it down to what the system shows.
    // Drawn once per accent, since the metadata is resent with every line.
    private fun lotusArt(color: Int): Bitmap {
        val size = 1024
        val art = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(art)
        canvas.drawColor(color)
        // A little smaller and paler than the icon, still in the middle,
        // so the title and line over it stay readable.
        getDrawable(R.drawable.ic_launcher_foreground)?.mutate()?.apply {
            val inset = size / 8
            setBounds(inset, inset, size - inset, size - inset)
            alpha = 150
            draw(canvas)
        }
        return art
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action
        // Any other action reaching a stopped service would leave a fresh
        // instance with an active MediaSession behind (#449).
        if (!started && action != ACTION_START_SESSION && action != ACTION_STOP_SESSION) {
            stopSelf()
            return START_NOT_STICKY
        }
        when (action) {
            ACTION_START_SESSION -> {
                started = true
                paused = false
                running = intent.getStringExtra(EXTRA_RUNNING).orEmpty()
                createChannel(intent.getStringExtra(EXTRA_CHANNEL).orEmpty(), intent.getStringExtra(EXTRA_CHANNEL_ABOUT).orEmpty())
                startForeground(NOTIFICATION_ID, buildNotification())
                acquireWakeLock()
            }
            ACTION_PAUSE_SESSION, ACTION_RESUME_SESSION -> {
                paused = action == ACTION_PAUSE_SESSION
                updateWakeLock()
            }
            ACTION_VOID_CONTROLS -> setVoidControls(intent.getBooleanExtra(EXTRA_PAYLOAD, false))
            ACTION_TAP -> writeTap(intent.getIntExtra(EXTRA_CODE, -1))
            ACTION_SHOW_BUTTONS -> intent.getStringExtra(EXTRA_PAYLOAD)?.let { showButtons(it) }
            ACTION_STOP_SESSION -> {
                setVoidControls(false)
                started = false
                paused = false
                buttons = emptyList()
                releaseWakeLock()
                // STOP_FOREGROUND_REMOVE = clear the notification
                // even though the user might still be on the Done
                // screen — the timer's done, the notification's
                // role is over.
                stopForeground(STOP_FOREGROUND_REMOVE)
                stopSelf()
            }
        }
        // NOT_STICKY: if the OS kills us mid-session for memory
        // pressure, do NOT auto-restart. The Phase 3 crash-recovery
        // snapshot in meditate-core will resurface the in-flight
        // session on the next launch; we don't want a zombie
        // service running with no UI counterpart.
        return START_NOT_STICKY
    }

    // Task swiped away mid-session: the activity (and with it the
    // Slint tick loop driving the timer) is gone, but a started
    // FGS survives — leaving a wake lock + "session in progress"
    // notification pinned for a session nothing is advancing.
    // Stop instead; the core crash-recovery snapshot resurfaces
    // the in-flight session on next launch (same contract as
    // START_NOT_STICKY after an OOM kill). The guided track and
    // bells live in process-wide players that outlast the task, so
    // silence them too.
    override fun onTaskRemoved(rootIntent: Intent?) {
        setVoidControls(false)
        MeditateGuided.stopAudio(this)
        MeditateAudio.stop(this)
        setDnd(this, false)
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
        super.onTaskRemoved(rootIntent)
    }

    override fun onDestroy() {
        setVoidControls(false)
        runCatching { unregisterReceiver(noisy) }
        runCatching { getSystemService(AudioManager::class.java).unregisterAudioDeviceCallback(devices) }
        releaseWakeLock()
        // MediaSession holds a system-side binder; leaking it shows
        // up as a ghost media control until the next reboot. release()
        // also clears isActive/playback state so a stray scan can't
        // resurrect our pin slot.
        mediaSession?.release()
        mediaSession = null
        super.onDestroy()
    }

    private fun setVoidControls(on: Boolean) {
        val sensors = getSystemService(SensorManager::class.java)
        sensors.unregisterListener(detector)
        voidOn = on
        if (voidOn) {
            // Shakes from the linear sensor where the phone has one: it takes
            // gravity out with the gyroscope, so a turn is no movement (#31).
            // Without a gyroscope it is a slow filter that makes turns movement.
            val linear = sensors.getDefaultSensor(Sensor.TYPE_GYROSCOPE)
                ?.let { sensors.getDefaultSensor(Sensor.TYPE_LINEAR_ACCELERATION) }
            runCatching { voidReset(linear != null) }
            for (sensor in listOfNotNull(sensors.getDefaultSensor(Sensor.TYPE_ACCELEROMETER), linear)) {
                sensors.registerListener(detector, sensor, SensorManager.SENSOR_DELAY_GAME)
            }
        }
        updateWakeLock()
    }

    // Awake while a session runs, and in a pause while Void-Controls
    // listen for the turn back.
    private fun updateWakeLock() {
        if (started && (!paused || voidOn)) acquireWakeLock() else releaseWakeLock()
    }

    // Turns from the accelerometer, shakes from the linear sensor where
    // registered (else the accelerometer): each reading goes to Rust
    // (src/void_controls.rs), and a gesture it reports is written like a
    // media tap for the Rust tick, which checks it against the buttons.
    private inner class VoidDetector : SensorEventListener {
        override fun onSensorChanged(event: SensorEvent) {
            val (x, y, z) = event.values
            // A detector Rust failed to register is no gesture, not a crash:
            // stop listening rather than fail at every reading.
            val code = runCatching { voidFeed(event.timestamp / 1_000_000, x, y, z, event.sensor.type == Sensor.TYPE_LINEAR_ACCELERATION) }
                .getOrElse { setVoidControls(false); -1 }
            if (code >= 0) writeTap(code)
        }

        override fun onAccuracyChanged(sensor: Sensor?, accuracy: Int) {}
    }

    private fun acquireWakeLock() {
        if (wakeLock != null) return
        val pm = getSystemService(PowerManager::class.java)
        wakeLock = pm.newWakeLock(
            PowerManager.PARTIAL_WAKE_LOCK,
            "Meditate:session",
        ).apply {
            setReferenceCounted(false)
            acquire(WAKE_LOCK_WINDOW_MS)
        }
        wakeLockHandler.postDelayed(renewWakeLock, WAKE_LOCK_RENEW_MS)
    }

    private fun releaseWakeLock() {
        wakeLockHandler.removeCallbacks(renewWakeLock)
        wakeLock?.let { runCatching { if (it.isHeld) it.release() } }
        wakeLock = null
    }

    // No client binding — this is a started-service, not a bound-
    // service. Returning null is the documented signal.
    override fun onBind(intent: Intent?): IBinder? = null

    private fun createChannel(name: String, about: String) {
        val mgr = getSystemService(NotificationManager::class.java)
        val channel = NotificationChannel(
            CHANNEL_ID,
            name,
            NotificationManager.IMPORTANCE_LOW,
        ).apply {
            description = about
            // Silent: the notification is informational, not an
            // alert. Bells play on their own players.
            setSound(null, null)
            enableVibration(false)
        }
        mgr.createNotificationChannel(channel)
    }

    private fun buildNotification(): Notification {
        // MediaStyle + the session token is what lands us in the
        // shade's Media-controls section instead of the regular
        // dismissible list. setOngoing(true) still helps for the
        // (uncommon) case where the session is briefly inactive but
        // the service hasn't stopped yet.
        val style = Notification.MediaStyle()
        mediaSession?.let { style.setMediaSession(it.sessionToken) }
        style.setShowActionsInCompactView(*buttons.indices.take(3).toIntArray())
        val builder = Notification.Builder(this, CHANNEL_ID)
        for ((code, label) in buttons) {
            val tap = Intent(this, MeditateSessionService::class.java).apply {
                action = ACTION_TAP
                putExtra(EXTRA_CODE, code)
            }
            val pending = PendingIntent.getService(this, code, tap, PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            builder.addAction(
                Notification.Action.Builder(Icon.createWithResource(this, buttonIcon(code)), label, pending).build(),
            )
        }
        return builder
            .setContentTitle(title ?: getString(R.string.app_name))
            .setContentText(line ?: running)
            .setSmallIcon(R.drawable.ic_launcher_foreground)
            .setOngoing(true)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setCategory(Notification.CATEGORY_TRANSPORT)
            .setContentIntent(launchIntent(this))
            .setStyle(style)
            .build()
    }
}
