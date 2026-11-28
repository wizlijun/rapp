package com.rapphub.rapp

import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.concurrent.Executors
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/**
 * share / openFile / showDownloads / clipboardRead / clipboardWrite of the `rapp/android` channel. Files go out through [FileProvider]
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
            "clipboardRead" -> clipboardRead(ctx, result)
            "clipboardWrite" -> clipboardWrite(ctx, call.argument<ByteArray>("bytes"), result)
            "showDownloads" -> {
                finish(result) { start(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)) }
            }
            else -> return false
        }
        return true
    }

    /**
     * The image on the system clipboard as PNG bytes `{kind, uti, bytes}`, or null (no image, a file we cannot
     * decode, a read that throws). Called only when the user pastes (§8.5): the clipboard is never polled.
     */
    private fun clipboardRead(ctx: Context, result: MethodChannel.Result) {
        val item = try {
            val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            val clip = cm.primaryClip
            if (clip != null && clip.itemCount > 0 && clip.description.hasMimeType("image/*")) clip.getItemAt(0).uri else null
        } catch (e: Exception) {
            Log.w("rapp", "clipboard read failed", e)
            null
        }
        if (item == null) return result.success(null)
        io.execute {
            val reply: Map<String, Any>? = try {
                val bitmap = ctx.contentResolver.openInputStream(item)?.use { BitmapFactory.decodeStream(it) }
                if (bitmap == null) null else {
                    val out = ByteArrayOutputStream()
                    bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
                    mapOf("kind" to "image", "uti" to "public.png", "bytes" to out.toByteArray())
                }
            } catch (e: Exception) {
                Log.w("rapp", "clipboard image read failed", e)
                null
            }
            main.post { result.success(reply) }
        }
    }

    /** [png] to cacheDir/clip/<ms>.png (the newest 3 stay), set as the one image on the system clipboard. */
    private fun clipboardWrite(ctx: Context, png: ByteArray?, result: MethodChannel.Result) {
        if (png == null || png.isEmpty()) return result.success(false)
        io.execute {
            val uri = try {
                val dir = File(ctx.cacheDir, "clip").apply { mkdirs() }
                val file = File(dir, "${System.currentTimeMillis()}.png")
                file.writeBytes(png)
                dir.listFiles { f -> f.extension == "png" }
                    ?.sortedByDescending { it.name.removeSuffix(".png").toLongOrNull() ?: 0L }
                    ?.drop(3)?.forEach { it.delete() }
                uriFor(ctx, file.absolutePath)
            } catch (e: Exception) {
                Log.w("rapp", "clipboard write failed", e)
                null
            }
            main.post {
                val ok = uri != null && try {
                    val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                    cm.setPrimaryClip(ClipData.newUri(ctx.contentResolver, "rApp", uri))
                    true
                } catch (e: Exception) {
                    Log.w("rapp", "setPrimaryClip failed", e)
                    false
                }
                result.success(ok)
            }
        }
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
