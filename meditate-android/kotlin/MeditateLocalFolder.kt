// Guided Local Folder (GitHub #4): walks the folder the user chose
// (a document tree with persisted read access), reads file lengths,
// and opens a file by the document the walk found it as. Called from Rust
// (src/guided.rs) over JNI; results come back through MeditateEvents,
// which the Rust tick loop drains. Nothing is copied.

package io.github.janekbt.Meditate

import android.content.Context
import android.net.Uri
import android.provider.DocumentsContract
import android.provider.DocumentsContract.Document
import android.util.Log

object MeditateLocalFolder {
    private const val TAG = "MeditateLocalFolder"

    // Walk the tree on a worker thread. Event "scan": "ok" then one
    // "rel_path\tsize\tmtime_secs\tdocument_id" line per file, one
    // "\tfolder/" line per subfolder it couldn't read and one "\tfile"
    // line per file listed without a document id, or "err" when
    // the folder can't be read.
    @JvmStatic
    fun scan(context: Context, tree: String) {
        val app = context.applicationContext
        Thread {
            val text = try {
                val treeUri = Uri.parse(tree)
                val out = StringBuilder("ok\n")
                walk(app, treeUri, DocumentsContract.getTreeDocumentId(treeUri), "", out)
                out.toString()
            } catch (e: Throwable) {
                // Any failure still answers, or Rust waits for this walk forever.
                Log.w(TAG, "scan failed: $e")
                "err"
            }
            MeditateEvents.post("scan", text)
        }.start()
    }

    private fun walk(context: Context, treeUri: Uri, parentId: String, prefix: String, out: StringBuilder) {
        val children = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentId)
        val projection = arrayOf(
            Document.COLUMN_DOCUMENT_ID,
            Document.COLUMN_DISPLAY_NAME,
            Document.COLUMN_MIME_TYPE,
            Document.COLUMN_SIZE,
            Document.COLUMN_LAST_MODIFIED,
        )
        // DocumentsProvider answers a folder that is gone with no cursor.
        val cursor = context.contentResolver.query(children, projection, null, null, null)
            ?: throw java.io.FileNotFoundException(parentId)
        val folders = ArrayList<Pair<String, String>>()
        cursor.use { c ->
            while (c.moveToNext()) {
                val name = c.getString(1) ?: continue
                val id = c.getString(0)
                if (listOf(name, id.orEmpty()).any { it.contains('\t') || it.contains('\n') }) continue
                val rel = prefix + name
                val dir = c.getString(2) == Document.MIME_TYPE_DIR
                if (id == null) {
                    // Listed but can't be opened: named, so Rust keeps its files as they were.
                    out.append('\t').append(if (dir) "$rel/" else rel).append('\n')
                    continue
                }
                if (dir) {
                    folders.add(id to "$rel/")
                } else {
                    val size = if (c.isNull(3)) 0L else c.getLong(3)
                    val mtime = if (c.isNull(4)) 0L else c.getLong(4) / 1000
                    out.append(rel).append('\t').append(size).append('\t').append(mtime).append('\t').append(id).append('\n')
                }
            }
        }
        // A subfolder that can't be read is named ("\tsub/") so its
        // files are kept; one gone meanwhile is just gone. Only the top
        // failing means the folder is unreachable.
        for ((id, sub) in folders) {
            try {
                walk(context, treeUri, id, sub, out)
            } catch (e: java.io.FileNotFoundException) {
                Log.w(TAG, "subfolder gone: $e")
            } catch (e: Exception) {
                Log.w(TAG, "subfolder unreadable: $e")
                out.append('\t').append(sub).append('\n')
            }
        }
    }

    // Read the lengths of the documents `docs` (ids alongside) one by
    // one on a worker thread. Event "length" per file: "id\tsecs", 0
    // when unreadable or no longer there.
    @JvmStatic
    fun readLengths(context: Context, tree: String, ids: LongArray, docs: Array<String>) {
        val app = context.applicationContext
        Thread {
            for (i in ids.indices) {
                // One event per file whatever happens, or Rust waits for it.
                val secs = try {
                    // No check first: a gone document fails the probe all the same.
                    if (docs[i].isEmpty()) 0L else {
                        val uri = DocumentsContract.buildDocumentUriUsingTree(Uri.parse(tree), docs[i])
                        MeditateGuidedImport.probeWith { it.setDataSource(app, uri, null) }.first
                    }
                } catch (e: Throwable) {
                    Log.w(TAG, "length read failed: $e")
                    0L
                }
                MeditateEvents.post("length", "${ids[i]}\t$secs")
            }
        }.start()
    }

    // Document `doc` under `tree` as the walk found it; null when it is
    // no longer there. Nothing else is looked for: a file that moved is
    // missing until the folder is refreshed.
    fun document(context: Context, tree: String, doc: String): Uri? {
        if (doc.isEmpty()) return null
        val uri = DocumentsContract.buildDocumentUriUsingTree(Uri.parse(tree), doc)
        // A thrown query counts as not there: gone, moved out of the tree
        // (SecurityException), or access lost, which Refresh then shows.
        // No cursor at all is the provider failing: a failed open.
        val cursor = runCatching {
            context.contentResolver.query(uri, arrayOf(Document.COLUMN_DOCUMENT_ID), null, null, null)
        }.getOrElse { return null } ?: throw IllegalStateException("provider gave no answer")
        return if (cursor.use { it.moveToFirst() }) uri else null
    }
}
