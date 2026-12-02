// Adapted from voicekey (https://github.com/J3n5en/voicekey), src/android/app/src/main/java/j3/voicekey/WtOffline.kt at commit 65bb5cff8929b84e45b0dc31d04d105e7c36e64c. Copyright 2026 J3n5en. Licensed under the Apache License, Version 2.0 (licenses/voicekey-APACHE-2.0.txt).
// Changed: no Compose state; progress and an unpacking mark through callbacks, failures as codes; one `start` with a done callback; the .part file and unpack's .tmp dir are deleted on every failure path; a body longer than SIZE fails; unpacks into filesDir/wx-asr.
package com.rapphub.rapp

import android.content.Context
import android.net.ConnectivityManager
import android.util.Log
import android.os.SystemClock
import java.io.File
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.concurrent.thread

/** Downloads the WeChat speech pack from `WxNative.info()`'s URL, checks its MD5, and has Rust unpack it. */
object WxDownload {
    /** Why an attempt failed: [code] for 「语音识别」 (`network`, `check`, `unpack`, `disk`, `other`), the message for the log. */
    class Failed(val code: String, message: String) : Exception(message)

    private val running = AtomicBoolean(false)

    /** Whether a download is in progress. */
    val busy: Boolean get() = running.get()

    /** The pack's size in bytes, from `WxNative.info()`; throws if the library cannot answer. */
    fun size(): Long = WxNative.info().split("\n")[1].trim().toLong()

    /**
     * Starts the download on its own thread; false when one is running already. On that thread: [progress] with the
     * bytes so far (at most 4 times a second), [unpacking] once the body is in, then [done] with null on success,
     * else why. No resume: a failed download starts over next time.
     */
    fun start(app: Context, progress: (Long) -> Unit, unpacking: () -> Unit, done: (Failed?) -> Unit): Boolean {
        if (!running.compareAndSet(false, true)) return false
        thread(name = "rapp-wx-download") {
            val r = runCatching { install(app, progress, unpacking) }
            running.set(false)
            done(r.exceptionOrNull()?.let { failure(it) })
        }
        return true
    }

    private fun failure(t: Throwable): Failed = when (t) {
        is Failed -> t
        // Writing the .part file on a full disk throws an IOException too; the message tells it apart.
        is IOException -> Failed(if (t.message?.contains("ENOSPC") == true) "disk" else "network", t.toString())
        else -> Failed("other", t.message ?: t.toString())
    }

    /** Deletes what a failed or killed download leaves: the `.part` file and unpack's `.tmp` dir. */
    fun clean(app: Context) {
        File(app.filesDir, SpeechHostWx.PART).delete()
        File(app.filesDir, SpeechHostWx.TMP).deleteRecursively()
    }

    private fun install(app: Context, progress: (Long) -> Unit, unpacking: () -> Unit) {
        val cm = app.getSystemService(ConnectivityManager::class.java)
        if (cm != null && cm.isActiveNetworkMetered) {
            throw Failed("wifi", "metered network")
        }
        val (url, sizeText, md5) = WxNative.info().split("\n")
        val size = sizeText.trim().toLong()
        Log.i("rapp", "voice wx: downloading $size bytes")
        val part = File(app.filesDir, SpeechHostWx.PART)
        var ok = false
        try {
            val c = URL(url).openConnection() as HttpURLConnection
            c.connectTimeout = 15_000
            c.readTimeout = 30_000
            try {
                if (c.responseCode != 200) throw Failed("network", "HTTP ${c.responseCode}")
                val md = MessageDigest.getInstance("MD5")
                c.inputStream.use { input ->
                    part.outputStream().use { out ->
                        val buf = ByteArray(1 shl 16)
                        var total = 0L
                        var sentAt = 0L
                        while (true) {
                            val k = input.read(buf)
                            if (k < 0) break
                            total += k
                            if (total > size) throw Failed("check", "more than $size bytes")
                            out.write(buf, 0, k)
                            md.update(buf, 0, k)
                            val now = SystemClock.uptimeMillis()
                            if (now - sentAt >= 250) {
                                sentAt = now
                                progress(total)
                            }
                        }
                    }
                }
                unpacking()
                if (md.digest().joinToString("") { "%02x".format(it) } != md5.lowercase()) throw Failed("check", "MD5 mismatch")
            } finally {
                c.disconnect()
            }
            val err = WxNative.unpack(part.path, File(app.filesDir, SpeechHostWx.DIR).path)
            if (err != null) throw Failed("unpack", "unpack: $err")
            ok = true
        } finally {
            part.delete()
            // unpack renames .tmp to the model dir on success; anything left is a failure's.
            if (!ok) File(app.filesDir, SpeechHostWx.TMP).deleteRecursively()
        }
    }
}
