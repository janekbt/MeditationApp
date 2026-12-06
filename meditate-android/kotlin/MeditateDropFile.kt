// Drop files: how another activity or receiver hands a result (a
// picked file, an export or CSV result, a widget tap) to the Rust tick
// loop, which reads the file and deletes it after this posts its
// "drop" event or the app resumes. Unlike MeditateEvents' signals,
// they survive the process. Written to a sibling
// temp file and renamed into place, so a tick can never read a file
// that is created but not written yet (and lose the event).

package io.github.janekbt.Meditate

import android.content.Context
import java.io.File

object MeditateDropFile {
    // `<filesDir>/meditate/<name>`, the folder drop_file.rs reads.
    fun file(context: Context, name: String) = File(File(context.filesDir, "meditate"), name)

    fun write(context: Context, name: String, text: String) {
        val f = file(context, name)
        f.parentFile?.mkdirs()
        write(f, text)
        // The tick reads drop files on this event, or after a resume.
        MeditateEvents.post("drop", name)
    }

    // A failure as the drop files say it: "err:" and the message.
    fun err(e: Throwable) = "err:" + (e.message ?: e.javaClass.simpleName)

    private fun write(file: File, text: String) {
        val tmp = File(file.parentFile, file.name + ".tmp")
        tmp.writeText(text)
        if (!tmp.renameTo(file)) {
            // rename(2) replaces atomically; this is only a fallback.
            file.writeText(text)
            tmp.delete()
        }
    }
}
