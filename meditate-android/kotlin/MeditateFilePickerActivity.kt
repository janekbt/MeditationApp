// Transparent, no-UI Activity that runs the system audio picker
// (ACTION_OPEN_DOCUMENT) and hands the result back to Rust.
// NativeActivity can't get onActivityResult, so this standalone
// Activity owns the request/result, copies the chosen file into
// app storage, probes its duration, and writes the drop-file
// `<filesDir>/meditate/guided_pick` (3 lines: path / name /
// duration_secs, or `err:<msg>` when the copy failed) that
// src/guided.rs::take_pending_pick reads on
// the next tick. The copy runs off the main thread (a guided
// meditation can be tens of MB → ANR if copied on the UI
// thread); the Activity stays invisible until it finishes.

package io.github.janekbt.Meditate

import android.app.Activity
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.provider.OpenableColumns
import android.util.Log
import java.io.File

class MeditateFilePickerActivity : Activity() {

    private val REQ = 4011

    // "guided" (default) or "bell" — decides the transient-copy
    // directory and the drop-file name so the two import flows
    // can't consume each other's picks.
    private val target: String
        get() = intent.getStringExtra(MeditateGuidedPicker.EXTRA_TARGET)
            ?: "guided"
    // A CSV import: "import-" and the kind Rust reads back.
    private val isCsv: Boolean
        get() = target.startsWith("import-")

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        shown = this
        if (savedInstanceState != null) {
            // Recreated (a rotation): the system picker is still up and
            // answers this instance, or this pick's copy ended meanwhile.
            if (copied == pick) finish()
            return
        }
        pick += 1
        val i = when {
            // Backup export (DP): let the user pick where the CSV
            // lands; the content is pre-written by Rust to the
            // src_path extra and copied over in onActivityResult.
            target == "export" -> Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
                type = "text/csv"
                addCategory(Intent.CATEGORY_OPENABLE)
                putExtra(
                    Intent.EXTRA_TITLE,
                    intent.getStringExtra(EXTRA_SUGGESTED_NAME)
                        ?: "meditate-backup.csv",
                )
            }
            // Guided Local Folder: a folder the user manages outside
            // the app, read in place (MeditateLocalFolder).
            target == "folder" -> Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
                addFlags(
                    Intent.FLAG_GRANT_READ_URI_PERMISSION or
                        Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION,
                )
            }
            // CSV imports (DP): Meditate backup, Insight Timer or
            // Meditation Assistant export. */* because CSV mime types are a mess across
            // file managers (text/csv, text/comma-separated-values,
            // application/csv, text/plain all occur in the wild).
            // The kind ("meditate", "insight", "meditation-assistant") is
            // the target after "import-", and travels on to Rust as is.
            isCsv -> Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                    type = "*/*"
                    addCategory(Intent.CATEGORY_OPENABLE)
                    addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                }
            // Audio picks (guided / bell import). `audio/*` alone
            // greys out an mp4 with a video track (labelled
            // video/mp4) and, on API 26–28, .ogg (application/ogg);
            // the list from meditate_core::sound::
            // ANDROID_PICKER_MIME_TYPES admits those. Per the
            // ACTION_OPEN_DOCUMENT docs, disjoint types go in
            // EXTRA_MIME_TYPES with the type set to */*.
            else -> Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                val mimes = intent.getStringArrayExtra(
                    MeditateGuidedPicker.EXTRA_PICKER_MIME_TYPES,
                )
                if (mimes.isNullOrEmpty()) {
                    type = "audio/*"
                } else {
                    type = "*/*"
                    putExtra(Intent.EXTRA_MIME_TYPES, mimes)
                }
                addCategory(Intent.CATEGORY_OPENABLE)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
        }
        try {
            startActivityForResult(i, REQ)
        } catch (e: Exception) {
            Log.w(TAG, "no document picker: $e")
            finish()
        }
    }

    override fun onActivityResult(
        req: Int,
        res: Int,
        data: Intent?,
    ) {
        super.onActivityResult(req, res, data)
        val uri = if (req == REQ && res == Activity.RESULT_OK) {
            data?.data
        } else {
            null
        }
        if (uri == null) {
            // Cancelled / error → leave the row unset. A cancelled
            // export also drops the CSV Rust wrote for it: it holds
            // every session and note, and nothing will copy it now.
            if (target == "export") {
                intent.getStringExtra(EXTRA_SRC_PATH)?.let { runCatching { File(it).delete() } }
            }
            finish()
            return
        }
        if (target == "folder") {
            // Keep read access across restarts; nothing is copied.
            runCatching {
                contentResolver.takePersistableUriPermission(
                    uri,
                    Intent.FLAG_GRANT_READ_URI_PERMISSION,
                )
            }.onFailure { Log.w(TAG, "persist folder access failed: $it") }
            MeditateDropFile.write(this, "local_folder_pick", uri.toString())
            finish()
            return
        }
        // Copy off the main thread (large files would ANR).
        val mine = pick
        Thread {
            try {
                when {
                    target == "export" -> copyOutForExport(uri)
                    isCsv -> copyInCsv(uri, target.removePrefix("import-"))
                    else -> copyAndProbe(uri)
                }
            } catch (e: Exception) {
                Log.w(TAG, "pick handling failed: $e")
            }
            runOnUiThread { finishShown(mine) }
        }.start()
    }

    private fun copyAndProbe(uri: Uri) {
        // A provider that fails the name query (an offline cloud file)
        // still gets the copy tried, under the generic name.
        val name = runCatching { queryDisplayName(uri) }.onFailure { Log.w(TAG, "name query failed: $it") }.getOrNull()
            ?: getString(R.string.audio_file_fallback)
        val subdir = if (target == "bell") "sounds" else "guided"
        val dropFile = if (target == "bell") "sound_pick" else "guided_pick"
        val dir = MeditateDropFile.file(this, subdir)
        dir.mkdirs()
        // A name of its own: the copy the selection plays stays as it is
        // until this pick is taken, and the start-up sweep's folder list
        // can't hold a copy that lands while the app starts.
        val dest = File(dir, "transient." + System.nanoTime() + extOf(name))
        try {
            copyIn(uri, dest)
        } catch (e: Exception) {
            // Offline cloud file, full storage: say so, like the CSV path.
            Log.w(TAG, "audio copy failed: $e")
            dest.delete()
            MeditateDropFile.write(this, dropFile, MeditateDropFile.err(e))
            return
        }
        val (durSecs, noAudio) = MeditateGuidedImport.probeWith { it.setDataSource(dest.absolutePath) }
        if (noAudio) dest.delete()
        // 4th line: the no-audio marker only when the probe opened
        // the file and found no audio stream (parsed by
        // meditate_core::sound::parse_pick).
        val marker = if (noAudio) MeditateGuidedImport.NO_AUDIO_TRACK else ""
        MeditateDropFile.write(this, dropFile, "${dest.absolutePath}\n$name\n$durSecs\n$marker")
    }

    // Export: copy the Rust-pre-written CSV (src_path extra) to
    // the user's chosen URI, then report via the export_result
    // drop-file ("ok" / "err:<msg>"). The temp file is removed
    // here so a consumed export can't be re-copied.
    private fun copyOutForExport(uri: Uri) {
        val srcPath = intent.getStringExtra(EXTRA_SRC_PATH)
        val result = try {
            val src = File(srcPath ?: throw IllegalStateException("no src"))
            contentResolver.openOutputStream(uri, "wt")?.use { out ->
                src.inputStream().use { it.copyTo(out) }
            } ?: throw IllegalStateException("openOutputStream null")
            src.delete()
            "ok"
        } catch (e: Exception) {
            Log.w(TAG, "export copy failed: $e")
            MeditateDropFile.err(e)
        }
        MeditateDropFile.write(this, "export_result", result)
    }

    // Import: copy the chosen document into app storage and drop
    // `csv_pick` = "<path>\n<kind>" for the Rust tick, or
    // "err:<msg>\n<kind>" when the copy failed, so the user hears
    // about it instead of nothing happening (app::parse_csv_pick).
    private fun copyInCsv(uri: Uri, kind: String) {
        val dest = MeditateDropFile.file(this, "import-transient.csv")
        dest.parentFile?.mkdirs()
        val first = try {
            copyIn(uri, dest)
            dest.absolutePath
        } catch (e: Exception) {
            Log.w(TAG, "import copy failed: $e")
            MeditateDropFile.err(e)
        }
        MeditateDropFile.write(this, "csv_pick", "$first\n$kind")
    }

    private fun copyIn(uri: Uri, dest: File) {
        contentResolver.openInputStream(uri)?.use { input ->
            dest.outputStream().use { out -> input.copyTo(out) }
        } ?: throw IllegalStateException("openInputStream null")
    }

    private fun queryDisplayName(uri: Uri): String? {
        contentResolver.query(
            uri,
            arrayOf(OpenableColumns.DISPLAY_NAME),
            null, null, null,
        )?.use { c ->
            if (c.moveToFirst() && c.columnCount > 0) {
                return c.getString(0)
            }
        }
        return null
    }

    private fun extOf(n: String): String {
        val dot = n.lastIndexOf('.')
        return if (dot in 1 until n.length) n.substring(dot) else ""
    }

    override fun onDestroy() {
        if (shown === this) shown = null
        super.onDestroy()
    }

    // Pick `mine`'s copy ended: close the instance on screen now, which
    // after a rotation is not the one that started the copy (#445); none
    // on screen, or the old one going away: the new one closes itself.
    // A later pick's screen is left alone.
    private fun finishShown(mine: Int) {
        if (mine != pick) return
        val now = shown
        if (now == null || now.isFinishing || now.isChangingConfigurations) copied = mine else now.finish()
    }

    companion object {
        private const val TAG = "MeditateGuided"
        @Volatile private var shown: MeditateFilePickerActivity? = null
        // The pick each fresh open starts, and the last one whose copy
        // ended with no instance on screen to close.
        @Volatile private var pick = 0
        // -1: none, so a restarted process (pick 0 again) closes nothing.
        @Volatile private var copied = -1
        const val EXTRA_SRC_PATH = "src_path"
        const val EXTRA_SUGGESTED_NAME = "suggested_name"

    }
}
