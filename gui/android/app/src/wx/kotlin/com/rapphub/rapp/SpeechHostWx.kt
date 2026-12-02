package com.rapphub.rapp

import android.Manifest
import android.app.Activity
import android.app.Application
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicLong

/** Whether a `/proc/cpuinfo` text has `asimddp` (dotprod) among the tokens of any `Features` line. */
fun hasAsimddp(cpuinfo: String): Boolean = cpuinfo.lineSequence().any { line ->
    val i = line.indexOf(':')
    i > 0 && line.substring(0, i).trim() == "Features" &&
        line.substring(i + 1).split(Regex("\\s+")).contains("asimddp")
}

/**
 * The `rapp/speech` channel (gui/lib/embed/voice_input.dart) with the WeChat offline model (rust/android-speech-wx),
 * spec 2026-11-30-rapp-android-wx-asr §5.3. The model is downloaded on the first press into filesDir/[DIR] and
 * loaded once on a single-thread executor. Everything here runs on the main thread except [WxRecorder]'s reads, the
 * download and the load; their results come back through [main]. Each press is a [Press]; events of any other
 * press (older [gen]) are dropped.
 */
@Suppress("UNUSED_PARAMETER")
class SpeechHostWx(
    private val app: Application,
    messenger: BinaryMessenger,
    host: AndroidHost,
    registerChannel: Boolean = true,
    private val onStateChanged: (() -> Unit)? = null,
) : Speech {
    private val channel = MethodChannel(messenger, "rapp/speech")
    private val main = Handler(Looper.getMainLooper())
    private val dir = File(app.filesDir, DIR).path
    private val loader = Executors.newSingleThreadExecutor { Thread(it, "rapp-wx-load") }

    private var activity: Activity? = null

    // Engine state, main thread only.
    private var checked = false

    /** Why this phone cannot run the model at all (no dotprod, library failed); null: it can. */
    private var blocked: String? = null
    private var downloading = false
    private var loading = false
    private var loaded = false

    /** The last download or load failed and no retry has started: the next press retries and says `unavailable`. */
    private var failed = false

    /** For 「语音识别」: why [failed] (`WxDownload.Failed.code`, or `load`), the running download's bytes, its unpacking. */
    private var failCode = "other"
    private var received = 0L
    private var unpacking = false

    /** The last space check before a download found too little room ([DISK_SHORT]); every press checks again. */
    private var diskShort = false

    /** The press in progress, if any. Every callback checks it is still this one ([live]). */
    private var cur: Press? = null
    private var gen = 0

    init {
        if (registerChannel) channel.setMethodCallHandler(::handle)
    }

    internal val isSupported: Boolean
        get() {
            check()
            return blocked == null
        }

    internal val isLoaded: Boolean get() = loaded

    internal val isBusy: Boolean get() = loading || downloading

    internal fun unavailableReason(): String = blocked ?: if (diskShort) DISK_SHORT else NOT_READY

    internal fun prepareAtLaunch() {
        check()
        // What a download killed with the app (or a failed one) left behind; nothing is downloading at launch.
        if (!downloading && !WxDownload.busy) WxDownload.clean(app)
        if (blocked == null) {
            if (WxNative.ready(dir)) load() else roomShort()
        }
    }

    /**
     * Background model preparation triggered on a press that fell back to the system recogniser (official design
     * 2026-12-01 §4): at most one background job at a time, never touches UI/reply.
     */
    internal fun triggerBackgroundPrepare() {
        check()
        if (blocked != null || loaded || loading || downloading) return
        when {
            WxNative.ready(dir) -> load()
            roomShort() -> Unit
            else -> download()
        }
    }

    override fun attach(a: Activity) {
        activity = a
    }

    override fun detach(a: Activity) {
        if (activity === a) activity = null
    }

    /** Nothing more happens: the next press sees the new state. */
    override fun onRequestPermissionsResult(requestCode: Int, grantResults: IntArray) {
        if (requestCode == SpeechHost.MIC) log("mic permission answered: granted=${grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED}")
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            // Always: the button shows, and a press says what is missing.
            "available" -> result.success(true)
            "engine" -> engine(result)
            "status" -> result.success(status())
            "download" -> {
                downloadNow()
                result.success(null)
            }
            "start" -> start(result)
            "stop" -> {
                stop()
                result.success(null)
            }
            "cancel" -> {
                cancel()
                result.success(null)
            }
            else -> result.notImplemented()
        }
    }

    private fun log(s: String) = Log.i("rapp", "voice wx: $s")

    private fun debuggable() = app.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0

    /** Once per process: dotprod, then the library. Sets [blocked]. */
    private fun check() {
        if (checked) return
        checked = true
        val hook = if (debuggable()) try { File(app.filesDir, SpeechHost.TEST).readText().trim() } catch (_: Exception) { "" } else ""
        val forced = hook == "nodotprod"
        val cpuinfo = try { File("/proc/cpuinfo").readText() } catch (_: Exception) { "" }
        if (forced || !hasAsimddp(cpuinfo)) {
            log(if (forced) "no dotprod (debug hook nodotprod)" else "no dotprod in /proc/cpuinfo")
            blocked = NO_DOTPROD
            return
        }
        try {
            System.loadLibrary("rapp_speech_wx")
        } catch (e: UnsatisfiedLinkError) {
            log("library failed to load: ${e.message}")
            blocked = LIB_FAILED
        } catch (e: Exception) {
            log("library failed to load: $e")
            blocked = LIB_FAILED
        }
    }

    private fun engine(result: MethodChannel.Result) {
        prepareAtLaunch()
        result.success(mapOf(
            "name" to "wx",
            "final_wait_ms" to FINAL_WAIT_MS,
            "denied" to DENIED,
            "unavailable" to unavailableReason(),
        ))
    }

    /**
     * Whether filesDir has less than 3 × the pack's size free: the .part file, unpack's copy of the inner zip and
     * the unpacked model are all on disk at once. Sets [diskShort]. A failed size lookup does not block the download.
     */
    private fun roomShort(): Boolean {
        val need = try { 3 * WxDownload.size() } catch (t: Throwable) { log("size lookup failed: $t"); 0L }
        val usable = app.filesDir.usableSpace
        val was = diskShort
        diskShort = usable < need
        if (was != diskShort) main.post { changed() }
        if (diskShort) log("disk short $usable < $need")
        return diskShort
    }

    /**
     * The `rapp/speech` `status` map for 「语音识别」 (voice engine status design 2026-12-01). This build has no
     * system recogniser to fall back on: the engine is `wx` once the model is loaded or loading, else `none`.
     */
    internal fun statusMap(): MutableMap<String, Any?> {
        check()
        val size = if (blocked == null) try { WxDownload.size() } catch (_: Throwable) { 0L } else 0L
        val m = mutableMapOf<String, Any?>("engine" to if (loaded || loading) "wx" else "none", "size" to size)
        m["model"] = when {
            blocked != null -> "unsupported"
            loaded -> "ready"
            unpacking -> "unpacking"
            downloading -> {
                m["received"] = received
                m["total"] = size
                "downloading"
            }
            loading -> "loading"
            failed -> {
                m["error"] = failCode
                "failed"
            }
            diskShort -> "disk_short"
            WxNative.ready(dir) -> "loading"
            else -> "missing"
        }
        return m
    }

    private fun status(): Map<String, Any?> = statusMap()

    private fun changed() {
        val cb = onStateChanged
        if (cb != null) cb() else channel.invokeMethod("status", status())
    }

    /** 下载 / 重试: what a press with no model would start, now; nothing while a download or load runs. */
    internal fun downloadNow() {
        check()
        if (blocked != null || loaded || loading || downloading) return
        when {
            WxNative.ready(dir) -> load()
            roomShort() -> changed()
            else -> download()
        }
    }

    /** The model download, once at a time; on success the model is loaded. A failure is retried by the next press. */
    private fun download() {
        val t0 = SystemClock.uptimeMillis()
        downloading = true
        failed = false
        received = 0
        unpacking = false
        val started = WxDownload.start(
            app,
            progress = { n -> main.post { if (downloading && !unpacking) { received = n; changed() } } },
            unpacking = { main.post { if (downloading) { unpacking = true; changed() } } },
        ) { err ->
            main.post {
                downloading = false
                unpacking = false
                if (err == null) {
                    log("model ready in ${(SystemClock.uptimeMillis() - t0) / 1000}s")
                    load()
                } else {
                    failed = true
                    failCode = err.code
                    log("download failed: ${err.message}")
                }
                changed()
            }
        }
        if (!started) downloading = false
        changed()
    }

    /**
     * `prepare` on the single-thread executor, once; a failure is retried by the next press. A press that comes during
     * the load queues behind it on the same executor ([afterLoad]).
     */
    private fun load() {
        if (loading || loaded) return
        loading = true
        failed = false
        changed()
        val t0 = SystemClock.uptimeMillis()
        loader.execute {
            val err = try { WxNative.prepare(dir) } catch (t: Throwable) { t.toString() }
            if (err != null && WxNative.ready(dir)) {
                // The files are there and do not load: they never will. Gone, the next press downloads them again.
                File(dir).deleteRecursively()
                log("model dropped after load failure")
            }
            main.post {
                loading = false
                if (err == null) {
                    loaded = true
                    log("model loaded in ${SystemClock.uptimeMillis() - t0}ms")
                } else {
                    failed = true
                    failCode = "load"
                    log("load failed: $err")
                }
                changed()
            }
        }
    }

    /**
     * One hold-to-talk press. Its [gen] tells it from any earlier one; [answered] guards its single `start` reply.
     * [h] is the native handle, read and cleared under the press's lock so `push` never meets a freed one.
     */
    private class Press(val gen: Int, val result: MethodChannel.Result) {
        var h = 0L
        var rec: WxRecorder? = null
        var answered = false
        var ok = false
        var ended = false
        var stopped = false
        var last = ""
        val samples = AtomicLong()
        var startedAt = 0L
        var firstPartialAt = 0L
        var stoppedAt = 0L
        var graceTask: Runnable? = null
    }

    private fun live(p: Press) = !p.ended && cur === p && p.gen == gen

    private fun reply(p: Press, s: String) {
        if (p.answered) return
        p.answered = true
        p.ok = s == "ok"
        log("start: reply $s")
        p.result.success(s)
    }

    private fun stopRecorder(p: Press) {
        val r = p.rec ?: return
        p.rec = null
        try { r.stop() } catch (e: Exception) { log("recorder stop threw ${e.javaClass.simpleName}") }
    }

    /** Releases the handle, once per press. Events may still come from the worker; [live] drops them. */
    private fun free(p: Press) {
        val h = synchronized(p) { p.h.also { p.h = 0L } }
        if (h != 0L) WxNative.free(h)
    }

    /** Ends the press on every path: timer off, recorder stopped, handle freed. No event leaves after this. */
    private fun endPress(p: Press, why: String) {
        if (p.ended) return
        p.ended = true
        p.graceTask?.let { main.removeCallbacks(it) }
        stopRecorder(p)
        free(p)
        if (cur === p) cur = null
        log("end: $why")
    }

    private fun emit(p: Press, name: String, args: Any? = null) {
        if (!live(p) || !p.ok) return
        channel.invokeMethod(name, args)
    }

    internal fun start(result: MethodChannel.Result) {
        cur?.let {
            reply(it, "cancelled")
            endPress(it, "replaced by a new press")
        }
        check()
        blocked?.let {
            log("start: $it, reply unavailable")
            result.success("unavailable")
            return
        }
        // As SpeechHost.start.
        if (app.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            val asked = File(app.filesDir, SpeechHost.MIC_ASKED)
            val a = activity
            if (!asked.exists() && a != null) {
                try { asked.writeText("1") } catch (_: Exception) {}
                a.requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), SpeechHost.MIC)
                log("start: reply asked")
                result.success("asked")
            } else {
                log("start: reply denied")
                result.success("denied")
            }
            return
        }
        // The `hotwords` argument is taken and not used: the model has no biasing.
        if (downloading) {
            log("start: downloading, reply preparing")
            result.success("preparing")
            return
        }
        val ready = WxNative.ready(dir)
        if (!ready && roomShort()) {
            // No download: it would fail on a full disk and leave ~100 MB behind. The next press checks again.
            log("start: disk short, reply unavailable")
            result.success("unavailable")
            return
        }
        if (failed && !loading) {
            // This press says what went wrong; the retry it starts serves the next one.
            if (ready) load() else download()
            log("start: last ${if (ready) "load" else "download"} failed, retrying, reply unavailable")
            result.success("unavailable")
            return
        }
        if (!ready) {
            download()
            log("start: no model, reply preparing")
            result.success("preparing")
            return
        }
        val p = Press(++gen, result)
        cur = p
        p.startedAt = SystemClock.uptimeMillis()
        if (!loaded) {
            // Wait for the load: unanswered until it ends; stop, cancel, interrupt or a new press answer `cancelled`.
            load()
            log("start: model loading, press waits")
            loader.execute { main.post { afterLoad(p) } }
            return
        }
        record(p)
    }

    /** A press that waited for the load: record if it worked, else `unavailable` (the next press retries). */
    private fun afterLoad(p: Press) {
        if (!live(p) || p.answered) return
        if (loaded) return record(p)
        reply(p, "unavailable")
        endPress(p, "model load failed while waiting")
    }

    private fun record(p: Press) {
        val h = WxNative.start(dir, WxNative.Listener { kind, text -> main.post { onEvent(p, kind, text) } })
        if (h == 0L) {
            reply(p, "unavailable")
            endPress(p, "native start failed")
            return
        }
        p.h = h
        try {
            p.rec = WxRecorder(
                onPcm = { pcm, n ->
                    p.samples.addAndGet(n.toLong())
                    synchronized(p) { if (p.h != 0L) WxNative.push(p.h, pcm, minOf(n, pcm.size)) }
                },
                onLevel = { v -> main.post { emit(p, "level", mapOf("value" to v.toDouble())) } },
            )
        } catch (e: Exception) {
            log("start: recorder failed: ${e.message}")
            reply(p, "unavailable")
            endPress(p, "recorder failed")
            return
        }
        reply(p, "ok")
    }

    private fun onEvent(p: Press, kind: Int, text: String) {
        if (!live(p)) return
        when (kind) {
            WxNative.PARTIAL -> {
                if (p.firstPartialAt == 0L) p.firstPartialAt = SystemClock.uptimeMillis()
                p.last = text
                emit(p, "partial", mapOf("text" to text))
            }
            WxNative.FINAL -> {
                val ms = if (p.stoppedAt > 0) SystemClock.uptimeMillis() - p.stoppedAt else 0L
                log(String.format(Locale.ROOT, "%.1fs of audio, final decoded in %dms", p.samples.get() / WxRecorder.RATE.toDouble(), ms))
                finish(p, text, "final")
            }
            else -> {
                log("recognition failed: $text")
                if (p.ok) emit(p, "error", mapOf("code" to "failed"))
                endPress(p, "error event")
            }
        }
    }

    /** `timing`, then `final`, then the press is over (and its handle freed). */
    private fun finish(p: Press, text: String, why: String) {
        if (!live(p)) return
        val now = SystemClock.uptimeMillis()
        emit(p, "timing", mapOf(
            "first_partial_ms" to if (p.firstPartialAt > 0) (p.firstPartialAt - p.startedAt).toInt() else null,
            "final_ms" to if (p.stoppedAt > 0) (now - p.stoppedAt).toInt() else null,
        ))
        emit(p, "final", mapOf("text" to text))
        endPress(p, "final ($why)")
    }

    /** Hand let go. Before the `ok` there is nothing to finish, so that is a cancel. */
    internal fun stop() {
        val p = cur ?: return
        if (!p.ok) return cancel()
        if (p.stopped) return
        p.stopped = true
        p.stoppedAt = SystemClock.uptimeMillis()
        stopRecorder(p)
        synchronized(p) { if (p.h != 0L) WxNative.finish(p.h) }
        val t = Runnable {
            if (!live(p)) return@Runnable
            log("no final in ${FINAL_GRACE_MS / 1000} s, the last partial stands")
            finish(p, p.last, "grace")
        }
        p.graceTask = t
        main.postDelayed(t, FINAL_GRACE_MS)
    }

    internal fun cancel() {
        val p = cur ?: return
        reply(p, "cancelled")
        endPress(p, "cancel")
    }

    /** As SpeechHost.interrupt: a live recording ends with `interrupted`; a stopped one keeps waiting for its text. */
    override fun interrupt() {
        val p = cur ?: return
        if (p.stopped) return
        if (p.ok) {
            emit(p, "error", mapOf("code" to "interrupted"))
            endPress(p, "interrupted (activity paused)")
        } else {
            reply(p, "cancelled")
            endPress(p, "interrupted before ok")
        }
    }

    companion object {
        const val DIR = "wx-asr"
        const val PART = "wx-asr.part"

        /** unpack's work dir next to [DIR] (rust/speech-wx pack.rs: `dir.with_extension("tmp")`). */
        const val TMP = "wx-asr.tmp"
        const val FINAL_GRACE_MS = 5_000L
        const val FINAL_WAIT_MS = 5100
        const val DENIED = "需要麦克风权限"
        const val NO_DOTPROD = "这台手机跑不了离线语音模型"
        const val LIB_FAILED = "离线语音模型加载失败"
        const val NOT_READY = "离线语音模型没准备好，连上网再按一次"
        const val DISK_SHORT = "手机空间不够，离线语音模型要约 300 MB"
    }
}
