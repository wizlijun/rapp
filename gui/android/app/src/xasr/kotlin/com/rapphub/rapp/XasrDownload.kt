// Adapted from voicekey (https://github.com/J3n5en/voicekey), src/android/app/src/main/java/j3/voicekey/WtOffline.kt at commit 65bb5cff8929b84e45b0dc31d04d105e7c36e64c. Copyright 2026 J3n5en. Licensed under the Apache License, Version 2.0 (licenses/voicekey-APACHE-2.0.txt).
// Changed: no Compose state; progress and an unpacking mark through callbacks, failures as codes; one `start` with a done callback; the .part file is deleted on every failure but a broken connection, unpack's .tmp dir on every one; a body longer than SIZE fails; a broken download goes on from its .part file; SHA-256; unpacks into filesDir/x-asr.
package com.rapphub.rapp

import android.content.Context
import android.net.ConnectivityManager
import android.util.Log
import android.os.SystemClock
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.TimeZone
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

/**
 * Downloads the X-ASR model from where rapphub.com redirects to (`XasrNative.info()`), checks its SHA-256, and has
 * Rust unpack it. Only the user starts one (全局设置 → 语音识别).
 */
object XasrDownload {
    /** Why an attempt failed: [code] for 「语音识别」 (`network`, `check`, `unpack`, `disk`, `other`), the message for the log. */
    class Failed(val code: String, message: String) : Exception(message)

    private val running = AtomicBoolean(false)

    /** Failed tries so far: the next one starts from another source (`?n=`), which has the same bytes to go on with. */
    @Volatile private var attempt = 0

    /** Whether a download is in progress. */
    val busy: Boolean get() = running.get()

    /** The pack's size in bytes, from `XasrNative.info()`; throws if the library cannot answer. */
    fun size(): Long = XasrNative.info().split("\n")[1].trim().toLong()

    /**
     * Starts the download on its own thread; false when one is running already. On that thread: [progress] with the
     * bytes so far (at most 4 times a second), [unpacking] once the body is in, then [done] with null on success,
     * else why. A source can be slow: after a broken connection the `.part` file stays and the next start goes on from it.
     */
    fun start(app: Context, progress: (Long) -> Unit, unpacking: () -> Unit, done: (Failed?) -> Unit): Boolean {
        if (!running.compareAndSet(false, true)) return false
        thread(name = "rapp-xasr-download") {
            val why = runCatching { install(app, progress, unpacking) }.exceptionOrNull()?.let { failure(it) }
            if (why != null && why.code != "wifi") attempt++
            running.set(false)
            done(why)
        }
        return true
    }

    private fun failure(t: Throwable): Failed = when (t) {
        is Failed -> t
        // Writing the .part file on a full disk throws an IOException too; the message tells it apart.
        is IOException -> Failed(if (t.message?.contains("ENOSPC") == true) "disk" else "network", t.toString())
        else -> Failed("other", t.message ?: t.toString())
    }

    /**
     * At launch: deletes the `.tmp` dir a killed unpack left, and the WeChat model versions up to 0.15.147 downloaded.
     * A `.part` file stays for 下载 to go on from.
     */
    fun clean(app: Context) {
        File(app.filesDir, SpeechHostXasr.TMP).deleteRecursively()
        for (old in listOf("wx-asr", "wx-asr.part", "wx-asr.tmp")) File(app.filesDir, old).deleteRecursively()
    }

    private fun install(app: Context, progress: (Long) -> Unit, unpacking: () -> Unit) {
        val cm = app.getSystemService(ConnectivityManager::class.java)
        if (cm != null && cm.isActiveNetworkMetered) {
            throw Failed("wifi", "metered network")
        }
        val (url, sizeText, sha256) = XasrNative.info().split("\n")
        val size = sizeText.trim().toLong()
        val part = File(app.filesDir, SpeechHostXasr.PART)
        if (part.length() >= size) part.delete()
        val have = part.length()
        Log.i("rapp", "voice xasr: downloading $size bytes" + if (have > 0) ", from $have" else "")
        var ok = false
        var keep = false
        try {
            // Our site picks the source (website/resources.mjs). On mainland China's time the copies there come first,
            // even when a proxy makes us look abroad; after a failure it starts from another one.
            val query = listOfNotNull("cn=1".takeIf { onChinaTime() }, "n=${attempt % 1000}".takeIf { attempt > 0 })
            val address = if (query.isEmpty()) url else "$url?${query.joinToString("&")}"
            val c = URL(address).openConnection() as HttpURLConnection
            c.connectTimeout = 15_000
            c.readTimeout = 30_000
            try {
                if (have > 0) c.setRequestProperty("Range", "bytes=$have-")
                val code = c.responseCode
                if (code != 200 && code != 206) throw Failed("network", "HTTP $code")
                // 200: the server sends it all again.
                val from = if (code == 206) have else 0L
                c.inputStream.use { input ->
                    FileOutputStream(part, code == 206).use { out ->
                        val buf = ByteArray(1 shl 16)
                        var total = from
                        var sentAt = 0L
                        while (true) {
                            val k = try { input.read(buf) } catch (e: IOException) { keep = true; throw e }
                            if (k < 0) break
                            total += k
                            if (total > size) throw Failed("check", "more than $size bytes")
                            out.write(buf, 0, k)
                            val now = SystemClock.uptimeMillis()
                            if (now - sentAt >= 250) {
                                sentAt = now
                                progress(total)
                            }
                        }
                    }
                }
                unpacking()
                if (hash(part) != sha256.trim().lowercase()) throw Failed("check", "SHA-256 mismatch")
            } catch (e: IOException) {
                // No connection at all: what an earlier attempt got is still good.
                if (have > 0 && part.length() == have) keep = true
                throw e
            } finally {
                c.disconnect()
            }
            val err = XasrNative.unpack(part.path, File(app.filesDir, SpeechHostXasr.DIR).path)
            if (err != null) throw Failed("unpack", "unpack: $err")
            ok = true
        } finally {
            if (!keep) part.delete()
            // unpack renames .tmp to the model dir on success; anything left is a failure's.
            if (!ok) File(app.filesDir, SpeechHostXasr.TMP).deleteRecursively()
        }
    }

    /** As RappSession's `onChinaTime`. */
    private fun onChinaTime() = TimeZone.getDefault().id in setOf(
        "Asia/Shanghai", "Asia/Urumqi", "Asia/Chongqing", "Asia/Chungking", "Asia/Harbin", "Asia/Kashgar", "PRC",
    )

    private fun hash(f: File): String {
        val md = MessageDigest.getInstance("SHA-256")
        f.inputStream().use { input ->
            val buf = ByteArray(1 shl 16)
            while (true) {
                val k = input.read(buf)
                if (k < 0) break
                md.update(buf, 0, k)
            }
        }
        return md.digest().joinToString("") { "%02x".format(it) }
    }
}
