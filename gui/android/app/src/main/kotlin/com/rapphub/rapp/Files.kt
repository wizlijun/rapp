package com.rapphub.rapp

import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.util.concurrent.Executors
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/**
 * share / openFile / showDownloads of the `rapp/android` channel. Files go out through [FileProvider]
 * (res/xml/file_paths.xml lists what it may hand out); a folder is zipped into cacheDir/share first.
 * Zipping runs on one background thread, the result and the Activity start on the main thread.
 */
object Files {
    private const val AUTHORITY = "com.rapphub.rapp.files"
    private const val DAY_MS = 24L * 60 * 60 * 1000
    private val io = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    /** A content:// address for [path]; a path outside the listed folders throws IllegalArgumentException. */
    fun uriFor(ctx: Context, path: String): Uri = FileProvider.getUriForFile(ctx, AUTHORITY, File(path))

    /** Called from AndroidHost.handle; false: not one of ours. */
    fun handle(ctx: Context, start: (Intent) -> Unit, call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            "share" -> run(call, result) { path ->
                val f = File(path)
                if (f.isDirectory && !shareableDir(File(ctx.filesDir, "rapp"), f)) {
                    throw IllegalArgumentException("not a shareable folder")
                }
                val file = if (f.isDirectory) zip(ctx, f) else f
                val uri = uriFor(ctx, file.absolutePath)
                val send = Intent(Intent.ACTION_SEND).setType(mime(file))
                    .putExtra(Intent.EXTRA_STREAM, uri)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                val chooser = Intent.createChooser(send, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                main.post { finish(result) { start(chooser) } }
            }
            "openFile" -> run(call, result) { path ->
                val file = File(path)
                val view = Intent(Intent.ACTION_VIEW).setDataAndType(uriFor(ctx, path), mime(file))
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                main.post {
                    if (view.resolveActivity(ctx.packageManager) == null) {
                        result.error("no_app", "No app can open ${file.name}", null)
                    } else {
                        finish(result) { start(view) }
                    }
                }
            }
            "showDownloads" -> {
                finish(result) { start(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)) }
            }
            else -> return false
        }
        return true
    }

    /**
     * Whether [dir] may be zipped and handed out: it is (inside) one of the data root's `logs`, `files/transfers`
     * or `shared`. Canonical paths, compared by whole components: the root itself, its ancestors, `logs/..`,
     * a symlink pointing out and a sibling like `logsX` all fail. The identity key lives elsewhere in the root.
     */
    fun shareableDir(root: File, dir: File): Boolean {
        val d = try { dir.canonicalFile } catch (e: java.io.IOException) { return false }
        val r = try { root.canonicalFile } catch (e: java.io.IOException) { return false }
        return listOf("logs", "files/transfers", "shared").any { sub ->
            val allowed = File(r, sub)
            d == allowed || d.path.startsWith(allowed.path + File.separator)
        }
    }

    /** At start: what share/picked left behind more than a day ago goes. */
    fun sweep(ctx: Context) {
        io.execute {
            val limit = System.currentTimeMillis() - DAY_MS
            for (dir in listOf("share", "picked")) {
                File(ctx.cacheDir, dir).walkBottomUp().forEach {
                    if (it.name != dir && it.lastModified() < limit) it.delete()
                }
            }
        }
    }

    private fun run(call: MethodCall, result: MethodChannel.Result, work: (String) -> Unit) {
        val path = call.argument<String>("path")
        if (path.isNullOrEmpty()) return result.error("bad_path", "no path", null)
        io.execute {
            try {
                work(path)
            } catch (e: IllegalArgumentException) {
                main.post { result.error("bad_path", e.message, null) }
            } catch (e: Exception) {
                Log.w("rapp", "${call.method} failed", e)
                main.post { result.error("failed", e.message, null) }
            }
        }
    }

    private fun finish(result: MethodChannel.Result, f: () -> Unit) {
        try {
            f()
            result.success(null)
        } catch (e: ActivityNotFoundException) {
            result.error("no_app", e.message, null)
        } catch (e: Exception) {
            Log.w("rapp", "start failed", e)
            result.error("failed", e.message, null)
        }
    }

    private fun mime(f: File): String {
        val ext = f.extension.lowercase()
        return MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
    }

    private fun zip(ctx: Context, dir: File): File {
        val out = File(ctx.cacheDir, "share").apply { mkdirs() }.let { File(it, "${dir.name}.zip") }
        ZipOutputStream(out.outputStream().buffered()).use { z ->
            // A symlink inside the folder that points out is left behind.
            val base = dir.canonicalPath + File.separator
            dir.walkTopDown().filter { it.isFile && it.canonicalPath.startsWith(base) }.forEach { f ->
                z.putNextEntry(ZipEntry(f.relativeTo(dir).path.replace(File.separatorChar, '/')))
                f.inputStream().use { it.copyTo(z) }
                z.closeEntry()
            }
        }
        return out
    }
}
