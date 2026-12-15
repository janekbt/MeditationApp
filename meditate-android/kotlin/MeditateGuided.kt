// Guided-meditation track playback (Phase 6.5 GM-3). Separate
// MediaPlayer slot from MeditateAudio's bell player: the guided
// track is long-form spoken content (USAGE_MEDIA /
// CONTENT_TYPE_SPEECH — normal media routing/ducking), whereas
// the end-bell plays as a bell (media, or alarm with "Play Bells
// as Alarm"). Driven from Rust (src/guided.rs) in step with the
// session. Every
// playback has a number from Rust; its events (MeditateEvents:
// opened, open_failed, ended, failed, focus) carry it, so the Rust
// tick ignores an older playback's. A file opens on a worker thread
// (a cloud document can download first), and the session starts on
// "opened"; the natural end forces it into Overtime, mirroring GTK's
// gstreamer EOS, and an error pauses it.

package io.github.janekbt.Meditate

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaPlayer
import android.os.Handler
import android.os.Looper
import android.util.Log

object MeditateGuided {
    private const val TAG = "MeditateGuided"
    // A cloud file downloads before it plays; longer than a length probe.
    private const val OPEN_TIMEOUT_MS = 30_000L

    private val lock = Any()
    private var player: MediaPlayer? = null
    // The player still preparing on the worker thread; only that
    // thread touches it (MediaPlayer isn't thread-safe), so a stop or
    // the timeout just lets go of it.
    private var opening: MediaPlayer? = null
    // The playback that counts; 0 when none.
    @Volatile private var current = 0L
    private var focusRequest: AudioFocusRequest? = null
    // Earbuds disconnecting stop a preview, or it moves to the
    // loudspeaker; a session's pause comes from the session service.
    private var noisyReceiver: BroadcastReceiver? = null
    private val main = Handler(Looper.getMainLooper())

    private val attrs = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_MEDIA)
        .setContentType(AudioAttributes.CONTENT_TYPE_SPEECH)
        .build()

    // Open playback `n` of `path` (a Local Folder file: the document
    // `path` under `tree`) and play it once prepared. False when Android refuses
    // the audio (a call, say); then nothing plays and no event comes.
    @JvmStatic
    fun startAudio(context: Context, path: String, tree: String?, n: Long, session: Boolean): Boolean {
        val app = context.applicationContext
        val mp = synchronized(lock) {
            releaseLocked(app)
            if (!requestFocus(app)) {
                releaseLocked(app)
                return false
            }
            current = n
            MediaPlayer().also { opening = it }
        }
        main.postDelayed({
            synchronized(lock) {
                if (current != n || player != null) return@postDelayed
                releaseLocked(app)
            }
            MeditateEvents.post("open_failed", "$n\t1")
        }, OPEN_TIMEOUT_MS)
        Thread {
            var opened = false
            try {
                mp.setAudioAttributes(attrs)
                if (tree != null) {
                    val uri = MeditateLocalFolder.document(app, tree, path) ?: throw MissingFile()
                    mp.setDataSource(app, uri)
                } else {
                    mp.setDataSource(path)
                }
                mp.setOnCompletionListener { finished(app, mp, n, "ended") }
                mp.setOnErrorListener { _, what, extra ->
                    Log.w(TAG, "MediaPlayer error what=$what extra=$extra")
                    finished(app, mp, n, "failed")
                    true
                }
                mp.prepare()
                synchronized(lock) {
                    if (current != n || opening !== mp) {
                        runCatching { mp.release() }
                        return@Thread
                    }
                    opening = null
                    main.removeCallbacksAndMessages(null)
                    // Before it plays, so its end or error always comes after.
                    MeditateEvents.post("opened", "$n")
                    opened = true
                    mp.start()
                    player = mp
                    if (!session) {
                        val noisy = object : BroadcastReceiver() {
                            override fun onReceive(c: Context, i: Intent) {
                                markFocusLoss()
                            }
                        }
                        app.registerReceiver(noisy, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
                        noisyReceiver = noisy
                    }
                }
            } catch (e: Exception) {
                Log.w(TAG, "startAudio failed path=$path: $e")
                runCatching { mp.release() }
                val counts = synchronized(lock) {
                    (current == n).also { if (it) releaseLocked(app) }
                }
                // Stopped or timed out meanwhile: already told. Once
                // "opened" went out, the start's failure is the track's.
                // open_failed: 0 failed, 1 too slow, 2 not where the walk found it.
                val why = if (e is MissingFile) 2 else 0
                if (counts) MeditateEvents.post(if (opened) "failed" else "open_failed", if (opened) "$n" else "$n\t$why")
            }
        }.start()
        return true
    }

    private class MissingFile : Exception("not where the walk found it")

    // Playback `n` ended or broke: release only its own player.
    private fun finished(context: Context, mp: MediaPlayer, n: Long, kind: String) {
        val counts = synchronized(lock) {
            (player === mp).also { if (it) releaseLocked(context) else runCatching { mp.release() } }
        }
        if (counts) MeditateEvents.post(kind, "$n")
    }

    @JvmStatic
    fun pauseAudio() {
        synchronized(lock) {
            runCatching { player?.let { if (it.isPlaying) it.pause() } }
        }
    }

    @JvmStatic
    fun resumeAudio(context: Context) {
        synchronized(lock) {
            val mp = player ?: return
            // Denied (a call, another media app): the session pauses again.
            if (!requestFocus(context)) return markFocusLoss()
            runCatching { mp.setVolume(1f, 1f); if (!mp.isPlaying) mp.start() }
        }
    }

    @JvmStatic
    fun stopAudio(context: Context) {
        synchronized(lock) {
            releaseLocked(context)
        }
    }

    // Long-form USAGE_MEDIA content must participate in audio
    // focus: an incoming call or another media app should pause
    // the guide. On loss we post a "focus" event; the Rust
    // tick loop routes it through the normal session-pause path
    // (which also pauses this player), so timer and audio stay in
    // step. No auto-resume — after a call the user resumes
    // deliberately, matching a meditation's flow.
    // A short sound (notification, navigation) only ducks the guide.
    private fun requestFocus(context: Context): Boolean {
        val am = context.getSystemService(Context.AUDIO_SERVICE)
            as? AudioManager ?: return true
        val req = focusRequest ?: AudioFocusRequest
            .Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(attrs)
            .setOnAudioFocusChangeListener { change ->
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS,
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT,
                    -> markFocusLoss()
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> setVolume(0.2f)
                    AudioManager.AUDIOFOCUS_GAIN -> setVolume(1f)
                }
            }
            .build()
        focusRequest = req
        return am.requestAudioFocus(req) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
    }

    private fun setVolume(v: Float) {
        synchronized(lock) { runCatching { player?.setVolume(v, v) } }
    }

    private fun abandonFocus(context: Context) {
        val req = focusRequest ?: return
        focusRequest = null
        val am = context.getSystemService(Context.AUDIO_SERVICE)
            as? AudioManager ?: return
        runCatching { am.abandonAudioFocusRequest(req) }
    }

    private fun markFocusLoss() {
        MeditateEvents.post("focus", "$current")
    }

    private fun releaseLocked(context: Context) {
        noisyReceiver?.let { r ->
            runCatching { context.applicationContext.unregisterReceiver(r) }
        }
        noisyReceiver = null
        abandonFocus(context)
        player?.let { mp ->
            runCatching { if (mp.isPlaying) mp.stop() }
            runCatching { mp.release() }
        }
        player = null
        // Its worker releases it once prepare returns.
        opening = null
        current = 0
        // The open's timeout, the only thing `main` holds.
        main.removeCallbacksAndMessages(null)
    }
}
