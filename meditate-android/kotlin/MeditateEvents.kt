// Signals from the Kotlin side to the Rust tick loop, kept in memory:
// they mean nothing once the process is gone, so they need no files.
// The tick takes them all at once (`take`, src/guided.rs take_events)
// and parses them in src/app.rs parse_events. What must outlive the
// process (the widget launch, the pickers, export and CSV results)
// still goes through MeditateDropFile.

package io.github.janekbt.Meditate

import java.util.concurrent.ConcurrentHashMap

object MeditateEvents {
    // Splits the events in `take`'s text; no path or message has it.
    private const val SEPARATOR = '\u001e'

    private val events = ArrayList<String>()
    // Import run (its uuid) -> percent done.
    private val progress = ConcurrentHashMap<String, Int>()
    private val cancelled = ConcurrentHashMap.newKeySet<String>()

    @JvmStatic
    fun post(kind: String, data: String) {
        synchronized(events) { events.add(kind + "\t" + data.replace(SEPARATOR, ' ')) }
    }

    // Every event since the last take, oldest first; "" when none.
    @JvmStatic
    fun take(): String = synchronized(events) {
        val text = events.joinToString(SEPARATOR.toString())
        events.clear()
        text
    }

    fun setProgress(run: String, percent: Int) {
        progress[run] = percent
    }

    // -1 before the run reports any.
    @JvmStatic
    fun progress(run: String): Int = progress[run] ?: -1

    @JvmStatic
    fun cancel(run: String) {
        cancelled.add(run)
    }

    fun isCancelled(run: String) = run in cancelled

    fun forget(run: String) {
        cancelled.remove(run)
        progress.remove(run)
    }
}
