package com.rapphub.rapp

import android.Manifest
import android.app.DownloadManager
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ContentUris
import android.content.ContentValues
import android.content.ClipboardManager
import android.content.Context
import android.app.Activity
import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.ImageDecoder
import android.net.Uri
import android.provider.MediaStore
import android.provider.OpenableColumns
import android.os.Build
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.ByteArrayOutputStream
import java.io.File
import java.lang.ref.WeakReference
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.UUID
import java.util.concurrent.Executors
import java.util.zip.ZipEntry
import java.util.zip.ZipOutputStream

/**
 * share / openFile / showDownloads / clipboardRead / clipboardWrite of the `rapp/android` channel. Files go out through [FileProvider]
 * (res/xml/file_paths.xml lists what it may hand out); a folder is zipped into cacheDir/share first.
 * Zipping runs on one background thread, the result and the Activity start on the main thread. The pickers (pickFiles for app
 * sessions, pickAttachments for text terminals) answer through MainActivity.onActivityResult.
 */
object Files {
    private const val AUTHORITY = "com.rapphub.rapp.files"
    private const val DAY_MS = 24L * 60 * 60 * 1000
    private val io = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    /** A content:// address for [path]; a path outside the listed folders throws IllegalArgumentException. */
    fun uriFor(ctx: Context, path: String): Uri {
        if (path.startsWith(PUBLIC_DIR + "/")) return publishedUri(ctx, File(path).name)
        return FileProvider.getUriForFile(ctx, AUTHORITY, File(path))
    }

    private val PUBLIC_DIR = File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS), "rApp").path
    private const val RELATIVE = "Download/rApp/"

    /** The MediaStore row of a file in Download/rApp/ (looked up by name); none: IllegalArgumentException. */
    private fun publishedUri(ctx: Context, name: String): Uri {
        ctx.contentResolver.query(
            MediaStore.Downloads.EXTERNAL_CONTENT_URI, arrayOf(MediaStore.MediaColumns._ID),
            "${MediaStore.MediaColumns.RELATIVE_PATH} = ? AND ${MediaStore.MediaColumns.DISPLAY_NAME} = ?",
            arrayOf(RELATIVE, name), null,
        )?.use {
            if (it.moveToFirst()) return ContentUris.withAppendedId(MediaStore.Downloads.EXTERNAL_CONTENT_URI, it.getLong(0))
        }
        throw IllegalArgumentException("not in Download/rApp: $name")
    }

    /** [file] into Download/rApp/ (MediaStore picks the name on a clash); gives the published path. The source is deleted. */
    private fun publish(ctx: Context, file: File): String {
        val values = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, file.name)
            put(MediaStore.MediaColumns.RELATIVE_PATH, RELATIVE)
            put(MediaStore.MediaColumns.MIME_TYPE, mime(file))
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val resolver = ctx.contentResolver
        val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            ?: throw java.io.IOException("MediaStore refused ${file.name}")
        try {
            (resolver.openOutputStream(uri) ?: throw java.io.IOException("cannot write $uri")).use { out ->
                file.inputStream().use { it.copyTo(out) }
            }
            val cleared = resolver.update(uri, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
            if (cleared <= 0) throw java.io.IOException("IS_PENDING not cleared for $uri")
            val name = resolver.query(uri, arrayOf(MediaStore.MediaColumns.DISPLAY_NAME), null, null, null)?.use {
                if (it.moveToFirst()) it.getString(0) else null
            } ?: file.name
            if (!file.delete()) Log.w("rapp", "published ${file.name} but could not delete the landing copy")
            return File(PUBLIC_DIR, name).path
        } catch (e: Exception) {
            try { resolver.delete(uri, null, null) } catch (_: Exception) {}
            throw e
        }
    }

    const val PICK_FILES = 7101
    private const val MAX_PASTE_PIXELS = 16_000_000L

    /** Who waits for a picker's answer: [result], asked for in [activity]'s window. */
    private open class Asked(val result: MethodChannel.Result, activity: Activity) {
        private val activity = WeakReference(activity)

        /** The window is gone. One that was only recreated is too, but the new one has the answer. */
        val gone get() = activity.get()?.isDestroyed != false
    }

    private var picking: Asked? = null

    /**
     * From AndroidHost.detach, for a window that is finished for good: the answer to what it asked for will not come. Without
     * this the next pick would be `busy` for ever. Null is [] in Dart.
     */
    fun windowGone() {
        picking?.takeIf { it.gone }?.let {
            picking = null
            it.result.success(null)
        }
        attaching?.takeIf { it.gone }?.let {
            attaching = null
            it.photo?.parentFile?.deleteRecursively()
            it.result.success(null)
        }
        askingCamera?.takeIf { it.gone }?.let {
            askingCamera = null
            it.result.success(null)
        }
    }

    /** The picker for several files; the answer comes back through [onPicked]. One at a time: the second gets `busy`. */
    fun pickFiles(activity: Activity?, result: MethodChannel.Result) {
        if (picking != null) return result.error("busy", "a file picker is already open", null)
        if (activity == null) return result.error("no_activity", "no window", null)
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
            .setType("*/*").putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        picking = Asked(result, activity)
        try {
            activity.startActivityForResult(intent, PICK_FILES)
        } catch (e: Exception) {
            Log.w("rapp", "picker failed to start", e)
            picking = null
            result.error("failed", e.message, null)
        }
    }

    /** From MainActivity.onActivityResult via AndroidHost; copies each chosen file to cacheDir/picked/<ms>/<name>. */
    fun onPicked(ctx: Context, resultCode: Int, data: Intent?) {
        val result = picking?.result ?: return
        picking = null
        // Throwable all the way: whatever goes wrong, the caller gets exactly one answer.
        try {
            val uris = chosen(resultCode, data)
            if (uris.isEmpty()) return result.success(emptyList<String>())
            io.execute {
                val reply = try {
                    val dir = File(File(ctx.cacheDir, "picked"), System.currentTimeMillis().toString()).apply { mkdirs() }
                    val taken = HashSet<String>()
                    uris.map { uri ->
                        val file = File(dir, uniqueName(taken, displayName(ctx, uri)))
                        ctx.contentResolver.openInputStream(uri)?.use { i -> file.outputStream().use { i.copyTo(it) } }
                            ?: throw java.io.IOException("cannot open $uri")
                        file.absolutePath
                    }
                } catch (e: Throwable) {
                    Log.w("rapp", "pick copy failed", e)
                    null
                }
                main.post { if (reply == null) result.error("failed", "copy failed", null) else result.success(reply) }
            }
        } catch (e: Throwable) {
            Log.w("rapp", "pick result failed", e)
            result.error("failed", "pick failed", null)
        }
    }

    /** What a picker's answer holds, in its order; nothing when it was cancelled. */
    private fun chosen(resultCode: Int, data: Intent?): List<Uri> {
        val uris = mutableListOf<Uri>()
        if (resultCode == Activity.RESULT_OK && data != null) {
            data.clipData?.let { c -> for (i in 0 until c.itemCount) c.getItemAt(i).uri?.let(uris::add) }
            if (uris.isEmpty()) data.data?.let(uris::add)
        }
        return uris
    }

    const val PICK_ATTACHMENTS = 7102

    /** The most one attachment may be (`maxAttach` in attach_store.dart). */
    private const val MAX_ATTACH = 256L * 1024 * 1024

    /** [kind]: an AttachKind's name. [photo]: where the camera writes, for that kind. */
    private class Attaching(val kind: String, val photo: File?, result: MethodChannel.Result, activity: Activity) :
        Asked(result, activity)

    private var attaching: Attaching? = null

    const val ASK_CAMERA = 7103

    /** 拍照 waiting for the camera's permission ([onCameraPermission]). */
    private var askingCamera: Asked? = null

    /**
     * Attachments for a text terminal (session-resources spec §15) from [kind]; the answer comes back through
     * [onAttachments]. One at a time: the second gets `busy`. The camera is another app's, but CAMERA is in the manifest
     * (扫码加设备), and then the system's camera refuses an app that has not been given it (a SecurityException): it is asked
     * for first, as iOS asks; refused, the answer is `no_camera` (android-parity).
     */
    fun pickAttachments(activity: Activity?, kind: String, result: MethodChannel.Result) {
        if (attaching != null || askingCamera != null) return result.error("busy", "a picker is already open", null)
        if (activity == null) return result.error("no_activity", "no window", null)
        if (kind == "camera" && activity.checkSelfPermission(Manifest.permission.CAMERA) != PackageManager.PERMISSION_GRANTED) {
            askingCamera = Asked(result, activity)
            activity.requestPermissions(arrayOf(Manifest.permission.CAMERA), ASK_CAMERA)
            return
        }
        fun open(intent: Intent) = activity.startActivityForResult(intent, PICK_ATTACHMENTS)
        fun documents(type: String) = open(
            Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                .setType(type).putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true),
        )
        var photo: File? = null
        try {
            if (kind == "camera") {
                val time = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date())
                photo = File(newPickedDir(activity), "photo-$time.jpg")
            }
            attaching = Attaching(kind, photo, result, activity)
            when (kind) {
                "photos" -> try {
                    val pick = Intent(MediaStore.ACTION_PICK_IMAGES)
                        .putExtra(MediaStore.EXTRA_PICK_IMAGES_MAX, MediaStore.getPickImagesMaxLimit())
                    if (Build.VERSION.SDK_INT >= 35) pick.putExtra(MediaStore.EXTRA_PICK_IMAGES_IN_ORDER, true)
                    open(pick)
                } catch (e: ActivityNotFoundException) {
                    documents("image/*")
                }
                "camera" -> open(
                    Intent(MediaStore.ACTION_IMAGE_CAPTURE)
                        .putExtra(MediaStore.EXTRA_OUTPUT, uriFor(activity, photo!!.path))
                        .addFlags(Intent.FLAG_GRANT_WRITE_URI_PERMISSION or Intent.FLAG_GRANT_READ_URI_PERMISSION),
                )
                "files" -> documents("*/*")
                else -> throw IllegalArgumentException(kind)
            }
        } catch (e: Exception) {
            Log.w("rapp", "attachment picker failed to start: ${e.javaClass.simpleName}")
            attaching = null
            photo?.parentFile?.deleteRecursively()
            result.error("failed", null, null)
        }
    }

    /** From MainActivity.onRequestPermissionsResult: the camera's permission came back; given, 拍照 goes on. */
    fun onCameraPermission(activity: Activity, requestCode: Int, grantResults: IntArray) {
        if (requestCode != ASK_CAMERA) return
        val a = askingCamera ?: return
        askingCamera = null
        if (cameraGranted(grantResults)) pickAttachments(activity, "camera", a.result) else a.result.error("no_camera", null, null)
    }

    /**
     * From MainActivity.onActivityResult via AndroidHost. Each file is copied to cacheDir/picked/<uuid>/<name>, which Dart
     * deletes once it was added; one that fails does not keep the others. Nothing of them is logged. [coming] is called when
     * there is something to copy.
     */
    fun onAttachments(ctx: Context, resultCode: Int, data: Intent?, coming: () -> Unit) {
        val a = attaching ?: return
        attaching = null
        val uris = try {
            if (a.photo == null) chosen(resultCode, data) else emptyList()
        } catch (e: Throwable) {
            return a.result.error("failed", null, null)
        }
        if (uris.isNotEmpty() || (a.photo != null && resultCode == Activity.RESULT_OK)) coming()
        io.execute {
            val paths = mutableListOf<String>()
            var failed = 0
            var tooBig = 0
            // [make] gives the copy, or null for one that is too big.
            fun take(make: () -> File?) = try {
                val file = make()
                if (file == null) tooBig++ else paths.add(file.absolutePath)
            } catch (e: Throwable) { // an OutOfMemoryError too: a photo being converted
                Log.w("rapp", "an attachment could not be copied: ${e.javaClass.simpleName}")
                failed++
            }
            if (a.photo != null) {
                if (resultCode == Activity.RESULT_OK) {
                    take { alone(a.photo) { if (a.photo.length() == 0L) throw java.io.IOException("no photo") else heicToJpeg(a.photo) } }
                } else {
                    a.photo.parentFile?.deleteRecursively()
                }
            }
            for (uri in uris) take { copyAttachment(ctx, uri, a.kind == "photos") }
            main.post { a.result.success(mapOf("paths" to paths, "failed" to failed, "tooBig" to tooBig)) }
        }
    }

    private fun newPickedDir(ctx: Context): File {
        val dir = File(ctx.cacheDir, "picked/${UUID.randomUUID()}")
        if (!dir.mkdirs()) throw java.io.IOException("cannot make a directory")
        return dir
    }

    /** What [make] gives; nothing, or a failure: the directory of [file], which is alone in it, goes. */
    private fun alone(file: File, make: () -> File?): File? {
        var made: File? = null
        try {
            made = make()
            return made
        } finally {
            if (made == null) file.parentFile?.deleteRecursively()
        }
    }

    /** A copy of [uri], a photo's HEIC as a JPEG; null when it is too big, which ends the copying. */
    private fun copyAttachment(ctx: Context, uri: Uri, photo: Boolean): File? {
        val file = File(newPickedDir(ctx), displayName(ctx, uri))
        return alone(file) {
            // A file:// from another app's picker could name one of this app's own (the identity key).
            if (uri.scheme != "content") throw java.io.IOException("not a content address")
            val input = ctx.contentResolver.openInputStream(uri) ?: throw java.io.IOException("cannot open it")
            if (!input.use { copyUpTo(it, file, MAX_ATTACH) }) null else if (photo) heicToJpeg(file) else file
        }
    }

    /** Copies [input] to [file]; false, and not to its end, when there is more than [max] of it. */
    private fun copyUpTo(input: java.io.InputStream, file: File, max: Long): Boolean {
        file.outputStream().use { out ->
            val buffer = ByteArray(64 * 1024)
            var total = 0L
            while (true) {
                val n = input.read(buffer)
                if (n < 0) return true
                total += n
                if (total > max) return false
                out.write(buffer, 0, n)
            }
        }
    }

    /** [file] as an upright .jpg in its place when it holds a HEIC, whatever its name; else [file] itself. */
    private fun heicToJpeg(file: File): File {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeFile(file.path, bounds)
        if (bounds.outMimeType != "image/heif" && bounds.outMimeType != "image/heic") return file
        val bitmap = ImageDecoder.decodeBitmap(ImageDecoder.createSource(file)) { d, _, _ ->
            d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
        }
        try {
            val jpeg = File(file.parentFile, "${file.nameWithoutExtension}.jpg")
            val ok = jpeg.outputStream().use { bitmap.compress(Bitmap.CompressFormat.JPEG, 90, it) }
            if (!ok) throw java.io.IOException("not converted")
            if (jpeg != file) file.delete()
            return jpeg
        } finally {
            bitmap.recycle()
        }
    }

    private fun displayName(ctx: Context, uri: Uri): String {
        val n = try {
            ctx.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
                if (it.moveToFirst()) it.getString(0) else null
            }
        } catch (e: Exception) {
            null
        }
        return safeName(n ?: uri.lastPathSegment ?: "")
    }

    /** `/`, `\` and NUL become `_`; empty, `.` and `..` become `file`. */
    fun safeName(raw: String): String {
        val s = raw.replace('/', '_').replace('\\', '_').replace('\u0000', '_').trim()
        return if (s.isEmpty() || s == "." || s == "..") "file" else s
    }

    /** Same rule as client-core transfer.rs `unique`: `name`, then `base (2).ext`, `base (3).ext`; [taken] remembers the batch. */
    fun uniqueName(taken: MutableSet<String>, name: String): String {
        val dot = name.lastIndexOf('.')
        val base = if (dot <= 0) name else name.substring(0, dot)
        val ext = if (dot <= 0) "" else name.substring(dot)
        var n = 1
        while (true) {
            val cand = if (n == 1) name else "$base ($n)$ext"
            if (taken.add(cand)) return cand
            n++
        }
    }

    /** The share sheet for [file]. */
    fun shareIntent(ctx: Context, file: File): Intent {
        val send = Intent(Intent.ACTION_SEND).setType(mime(file))
            .putExtra(Intent.EXTRA_STREAM, uriFor(ctx, file.absolutePath))
            .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        return Intent.createChooser(send, null).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
    }

    /** Called from AndroidHost.handle; false: not one of ours. */
    fun handle(ctx: Context, start: (Intent) -> Unit, call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            "share" -> run(call, result) { path ->
                val f = File(path)
                if (f.isDirectory && !shareableDir(File(ctx.filesDir, "rapp"), f)) {
                    throw IllegalArgumentException("not a shareable folder")
                }
                val chooser = shareIntent(ctx, if (f.isDirectory) zip(ctx, f) else f)
                main.post { finish(result) { start(chooser) } }
            }
            "openFile" -> run(call, result) { path ->
                val file = File(path)
                // A video plays in rApp, as iOS's preview plays it (android-parity); anything else in another app.
                val view = if (playsInApp(mime(file)) && file.isFile) Intent(ctx, VideoActivity::class.java).putExtra(VideoActivity.PATH, file.path)
                else Intent(Intent.ACTION_VIEW).setDataAndType(uriFor(ctx, path), mime(file))
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                main.post {
                    if (view.resolveActivity(ctx.packageManager) == null) {
                        result.error("no_app", "No app can open ${file.name}", null)
                    } else {
                        finish(result) { start(view) }
                    }
                }
            }
            "publishDownload" -> {
                val path = call.argument<String>("path")
                if (path.isNullOrEmpty()) return result.error("bad_path", "no path", null).let { true }
                io.execute {
                    val reply = try {
                        val file = File(path).canonicalFile
                        val inbox = File(ctx.filesDir, "rapp/files/transfers").canonicalFile
                        if (!file.isFile || !file.path.startsWith(inbox.path + File.separator)) {
                            throw IllegalArgumentException("not a received file")
                        }
                        publish(ctx, file)
                    } catch (e: Exception) {
                        Log.w("rapp", "publishDownload failed", e)
                        null
                    }
                    main.post {
                        if (reply == null) result.error("publish_failed", "could not publish $path", null)
                        else result.success(reply)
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
        var isPng = false
        val item = try {
            val cm = ctx.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
            val clip = cm.primaryClip
            if (clip != null && clip.itemCount > 0 && clip.description.hasMimeType("image/*")) {
                isPng = clip.description.hasMimeType("image/png")
                clip.getItemAt(0).uri
            } else null
        } catch (e: Exception) {
            Log.w("rapp", "clipboard read failed", e)
            null
        }
        if (item == null) return result.success(null)
        io.execute {
            // Throwable: a huge image must fall back to text, not take the process down with an OutOfMemoryError.
            val reply: Map<String, Any>? = try {
                val png = if (isPng) ctx.contentResolver.openInputStream(item)?.use { it.readBytes() } else null
                if (png != null && png.isNotEmpty()) {
                    mapOf("kind" to "image", "uti" to "public.png", "bytes" to png)
                } else decodeToPng(ctx, item)
            } catch (e: Throwable) {
                Log.w("rapp", "clipboard image read failed", e)
                null
            }
            main.post { result.success(reply) }
        }
    }

    /** Decodes [uri] at no more than about 16 MP (bounds first, then a power-of-two sample) and encodes it as PNG. */
    private fun decodeToPng(ctx: Context, uri: Uri): Map<String, Any>? {
        val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        ctx.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, bounds) }
        if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return null
        var sample = 1
        while ((bounds.outWidth.toLong() / sample) * (bounds.outHeight.toLong() / sample) > MAX_PASTE_PIXELS) sample *= 2
        val opts = BitmapFactory.Options().apply { inSampleSize = sample }
        val bitmap = ctx.contentResolver.openInputStream(uri)?.use { BitmapFactory.decodeStream(it, null, opts) } ?: return null
        try {
            val out = ByteArrayOutputStream()
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)
            return mapOf("kind" to "image", "uti" to "public.png", "bytes" to out.toByteArray())
        } finally {
            bitmap.recycle()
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

    internal fun mime(f: File): String {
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

/** Whether the permissions asked were all given ([grants] from onRequestPermissionsResult; none: the question was dropped). */
internal fun cameraGranted(grants: IntArray): Boolean = grants.isNotEmpty() && grants.all { it == PackageManager.PERMISSION_GRANTED }
