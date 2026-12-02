package com.rapphub.rapp

import android.Manifest
import android.app.Activity
import android.app.Application
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.content.res.Resources
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.speech.RecognitionListener
import android.speech.RecognitionService
import android.speech.RecognitionSupport
import android.speech.RecognitionSupportCallback
import android.speech.RecognizerIntent
import android.speech.SpeechRecognizer
import android.util.Log
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File

/**
 * The `rapp/speech` channel (gui/lib/embed/voice_input.dart). Only the system SpeechRecognizer; no Google library.
 * `available` is asked once at launch and decided by the spec's rules 1 to 5, one log line per step
 * ("speech available: ..."). Everything runs on the main thread, and each result is answered once.
 * [mode] keeps the recognizer the check chose: [ON_DEVICE] or [DEFAULT] (null: not available).
 */
class SpeechHost(
    private val app: Application,
    messenger: BinaryMessenger,
    private val host: AndroidHost,
    registerChannel: Boolean = true,
) {
    private val channel = MethodChannel(messenger, "rapp/speech")
    private val main = Handler(Looper.getMainLooper())

    /** The recognizer the check chose; `start` builds the one it needs from this. */
    var mode: String? = null
        private set

    /** Debug builds only: `silent` in filesDir/rapp-speech-test; `start` then does not open a recognizer. */
    var silent = false
        private set

    private var activity: Activity? = null

    /** The press in progress, if any. Every callback checks it is still this one ([live]). */
    private var cur: Press? = null
    private var gen = 0

    init {
        if (registerChannel) channel.setMethodCallHandler(::handle)
    }

    /** From MainActivity.onCreate / onDestroy: the permission prompt goes through this window. */
    fun attach(a: Activity) {
        activity = a
    }

    fun detach(a: Activity) {
        if (activity === a) activity = null
    }

    /** From MainActivity.onRequestPermissionsResult. Nothing more happens: the next press sees the new state. */
    fun onRequestPermissionsResult(requestCode: Int, grantResults: IntArray) {
        if (requestCode == MIC) Log.i("rapp", "speech mic permission answered: granted=${grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED}")
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "available" -> available(result)
            // 「语音识别」: the system's recogniser, found by the last `available`; no model to download here.
            "status" -> result.success(mapOf("engine" to if (mode != null) "system" else "none"))
            "start" -> start(call, result)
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

    private fun log(s: String) = Log.i("rapp", "speech available: $s")

    private fun logRun(s: String) = Log.i("rapp", "speech $s")

    private fun debuggable() = app.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0

    private fun available(result: MethodChannel.Result) = probeAvailable { result.success(it) }

    internal fun probeAvailable(done: (Boolean) -> Unit) {
        mode = null
        silent = false
        val dead = File(app.filesDir, DEAD)
        if (dead.exists()) {
            log("off, rule 5 (recorded by an earlier run)")
            done(false)
            return
        }
        if (debuggable()) {
            val hook = try { File(app.filesDir, TEST).readText().trim() } catch (e: Exception) { "" }
            if (hook == "use-default" || hook == "silent") {
                mode = DEFAULT
                silent = hook == "silent"
                log("on, debug hook $hook (no rule)")
                done(true)
                return
            }
        }
        val services = try {
            app.packageManager.queryIntentServices(Intent(RecognitionService.SERVICE_INTERFACE), 0)
        } catch (e: Exception) {
            emptyList()
        }
        if (services.isEmpty()) {
            log("off, rule 3 (no recognition service)")
            done(false)
            return
        }
        val intent = speechIntent()
        val language = intent.getStringExtra(RecognizerIntent.EXTRA_LANGUAGE) ?: ""
        log("language $language")
        onDevice(intent) { ok ->
            if (ok) {
                mode = ON_DEVICE
                log("on, rule 1 (on-device, $language installed)")
                done(true)
            } else {
                default(intent) { ok2 ->
                    if (ok2) {
                        mode = DEFAULT
                        log("on, rule 2 (default recognizer, $language supported)")
                    } else {
                        log("off, rule 4 (no $language recognition)")
                    }
                    done(ok2)
                }
            }
        }
    }

    /** One hold-to-talk press. Its [gen] tells it from any earlier one; [answered] guards its single `start` reply. */
    private class Press(val gen: Int, val result: MethodChannel.Result) {
        var rec: SpeechRecognizer? = null
        var intent: Intent? = null
        var answered = false
        var ok = false
        var ended = false
        var stopped = false
        var acc = ""
        var seg = ""
        var startedAt = 0L
        var firstPartialAt = 0L
        var stoppedAt = 0L
        var listenAt = 0L
        var restarted = false
        var quick = 0
        var textSince = false
        var timeoutTask: Runnable? = null
        var stopTask: Runnable? = null
    }

    private fun live(p: Press) = !p.ended && cur === p

    /** Answer the `start` call once; whoever comes first (a callback, the 3 s timer, `cancel`) wins. */
    private fun reply(p: Press, s: String) {
        if (p.answered) return
        p.answered = true
        p.ok = s == "ok"
        p.timeoutTask?.let { main.removeCallbacks(it) }
        logRun("start: reply $s")
        p.result.success(s)
    }

    /** Ends the press on every path: timers off, recognizer destroyed. No event leaves after this. */
    private fun endPress(p: Press, why: String) {
        if (p.ended) return
        p.ended = true
        p.timeoutTask?.let { main.removeCallbacks(it) }
        p.stopTask?.let { main.removeCallbacks(it) }
        try { p.rec?.destroy() } catch (_: Exception) {}
        p.rec = null
        if (cur === p) cur = null
        logRun("end: $why")
    }

    private fun emit(p: Press, name: String, args: Any? = null) {
        if (!live(p) || !p.ok) return
        channel.invokeMethod(name, args)
    }

    internal fun start(call: MethodCall, result: MethodChannel.Result) {
        cur?.let {
            reply(it, "cancelled")
            endPress(it, "replaced by a new press")
        }
        val m = mode
        if (m == null) {
            logRun("start: no mode recorded, reply unavailable")
            result.success("unavailable")
            return
        }
        if (app.checkSelfPermission(Manifest.permission.RECORD_AUDIO) != PackageManager.PERMISSION_GRANTED) {
            val asked = File(app.filesDir, MIC_ASKED)
            val a = activity
            if (!asked.exists() && a != null) {
                try { asked.writeText("1") } catch (_: Exception) {}
                a.requestPermissions(arrayOf(Manifest.permission.RECORD_AUDIO), MIC)
                logRun("start: reply asked")
                result.success("asked")
            } else {
                logRun("start: reply denied")
                result.success("denied")
            }
            return
        }
        val hotwords = (call.argument<List<*>>("hotwords") ?: emptyList<Any>()).filterIsInstance<String>()
        val p = Press(++gen, result)
        cur = p
        p.startedAt = android.os.SystemClock.uptimeMillis()
        logRun("start: mode $m${if (silent) ", silent" else ""}")
        val t = Runnable {
            if (!live(p) || p.answered) return@Runnable
            reply(p, "noresponse")
            try { File(app.filesDir, DEAD).writeText("noresponse") } catch (_: Exception) {}
            endPress(p, "no response in ${NO_RESPONSE_MS / 1000} s, recorded as dead")
        }
        p.timeoutTask = t
        main.postDelayed(t, NO_RESPONSE_MS)
        if (silent) return
        try {
            val r = if (m == ON_DEVICE) SpeechRecognizer.createOnDeviceSpeechRecognizer(app) else SpeechRecognizer.createSpeechRecognizer(app)
            p.rec = r
            val intent = recognitionIntent(hotwords)
            p.intent = intent
            r.setRecognitionListener(listener(p))
            p.listenAt = android.os.SystemClock.uptimeMillis()
            r.startListening(intent)
        } catch (e: Exception) {
            logRun("start: recognizer threw ${e.javaClass.simpleName}")
            reply(p, "unavailable")
            endPress(p, "recognizer threw")
        }
    }

    /** Hand let go. Before the `ok` there is nothing to finish, so that is a cancel. */
    internal fun stop() {
        val p = cur ?: return
        if (!p.ok) return cancel()
        if (p.stopped) return
        p.stopped = true
        p.stoppedAt = android.os.SystemClock.uptimeMillis()
        try { p.rec?.stopListening() } catch (e: Exception) { finish(p, "stop threw") ; return }
        // Dart settles for the last partial after 1 s; a recognizer that never answers is let go silently.
        val t = Runnable { endPress(p, "stop: no final in ${STOP_WAIT_MS / 1000} s") }
        p.stopTask = t
        main.postDelayed(t, STOP_WAIT_MS)
    }

    internal fun cancel() {
        val p = cur ?: return
        reply(p, "cancelled")
        endPress(p, "cancel")
    }

    /**
     * The Activity was paused (a call, the home key, the recents screen): as iOS's resign-active, a live recording
     * is cancelled and Dart told `interrupted`; one not started yet answers `cancelled`. A stopped one is only
     * waiting for its text and keeps going.
     */
    fun interrupt() {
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

    private fun text(b: Bundle?): String =
        b?.getStringArrayList(SpeechRecognizer.RESULTS_RECOGNITION)?.firstOrNull() ?: ""

    private fun join(a: String, b: String) = if (a.isEmpty()) b else if (b.isEmpty()) a else a + b

    /** `timing`, then `final`, then the press is over. */
    private fun finish(p: Press, why: String) {
        if (!live(p)) return
        val text = join(p.acc, p.seg)
        val now = android.os.SystemClock.uptimeMillis()
        emit(p, "timing", mapOf(
            "first_partial_ms" to if (p.firstPartialAt > 0) (p.firstPartialAt - p.startedAt).toInt() else null,
            "final_ms" to if (p.stoppedAt > 0) (now - p.stoppedAt).toInt() else null,
        ))
        emit(p, "final", mapOf("text" to text))
        endPress(p, "final ($why)")
    }

    private fun partial(p: Press) {
        if (p.firstPartialAt == 0L) p.firstPartialAt = android.os.SystemClock.uptimeMillis()
        emit(p, "partial", mapOf("text" to join(p.acc, p.seg)))
    }

    /**
     * A recognizer without segments ended its one go: start the next one on the same object. Not from inside the
     * callback that reported the end: many recognizers are still tearing the last go down and answer BUSY (8) or
     * CLIENT (5). One short turn of the main loop later is enough for most, and a quick 8/5 still counts as 6/7.
     */
    private fun again(p: Press) {
        p.acc = join(p.acc, p.seg)
        p.seg = ""
        p.textSince = false
        main.postDelayed({
            if (!live(p)) return@postDelayed
            if (p.stopped) return@postDelayed finish(p, "stopped before restart")
            p.restarted = true
            p.listenAt = android.os.SystemClock.uptimeMillis()
            try {
                p.rec?.startListening(p.intent)
            } catch (e: Exception) {
                fail(p, "restart threw")
            }
        }, RESTART_DELAY_MS)
    }

    private fun fail(p: Press, why: String) {
        if (!live(p)) return
        if (p.ok) {
            emit(p, "error", mapOf("code" to "failed"))
            endPress(p, "error event ($why)")
        } else {
            reply(p, "unavailable")
            endPress(p, "failed before ok ($why)")
        }
    }

    /** Every callback first asks [live]: a press that is over, replaced or cancelled hears nothing. */
    private fun listener(p: Press) = object : RecognitionListener {
        private fun sign() {
            if (live(p)) reply(p, "ok")
        }

        override fun onReadyForSpeech(params: Bundle?) = sign()

        override fun onBeginningOfSpeech() = sign()

        override fun onRmsChanged(rmsdB: Float) {
            if (!live(p)) return
            emit(p, "level", mapOf("value" to ((rmsdB + 2) / 12).coerceIn(0f, 1f).toDouble()))
        }

        override fun onBufferReceived(buffer: ByteArray?) {}

        override fun onEndOfSpeech() {}

        override fun onPartialResults(partialResults: Bundle?) {
            if (!live(p)) return
            sign()
            p.quick = 0
            p.textSince = true
            p.seg = text(partialResults)
            partial(p)
        }

        override fun onSegmentResults(segmentResults: Bundle) {
            if (!live(p)) return
            sign()
            p.quick = 0
            p.textSince = true
            p.acc = join(p.acc, text(segmentResults))
            p.seg = ""
            partial(p)
        }

        override fun onEndOfSegmentedSession() {
            if (!live(p)) return
            sign()
            finish(p, "segmented session ended")
        }

        override fun onResults(results: Bundle?) {
            if (!live(p)) return
            sign()
            p.acc = join(p.acc, text(results))
            p.seg = ""
            if (text(results).isNotEmpty()) p.quick = 0
            if (p.stopped) finish(p, "results after stop") else {
                partial(p)
                again(p)
            }
        }

        override fun onError(error: Int) {
            if (!live(p)) return
            val quickAfterRestart = p.restarted && android.os.SystemClock.uptimeMillis() - p.listenAt < QUICK_MS
            val continuing = error == SpeechRecognizer.ERROR_NO_MATCH || error == SpeechRecognizer.ERROR_SPEECH_TIMEOUT ||
                // BUSY / CLIENT right after a restart: the recognizer was not ready yet, counted like 6/7.
                ((error == SpeechRecognizer.ERROR_RECOGNIZER_BUSY || error == SpeechRecognizer.ERROR_CLIENT) && quickAfterRestart)
            when {
                p.stopped -> {
                    sign()
                    finish(p, "error $error after stop")
                }
                continuing && p.ok -> {
                    // A recognizer that errors 6/7 at once, three times running, is failing, not listening.
                    if (!p.textSince && android.os.SystemClock.uptimeMillis() - p.listenAt < QUICK_MS) p.quick++ else p.quick = 0
                    if (p.quick >= QUICK_MAX) fail(p, "error $error ${QUICK_MAX} times within ${QUICK_MS / 1000} s each, restart cap") else again(p)
                }
                !p.answered && error == SpeechRecognizer.ERROR_INSUFFICIENT_PERMISSIONS -> {
                    reply(p, "denied")
                    endPress(p, "error $error before ok")
                }
                else -> fail(p, "error $error")
            }
        }

        override fun onEvent(eventType: Int, params: Bundle?) {}
    }

    /** Rule 1: the on-device recognizer exists and has the intent's language installed. */
    private fun onDevice(intent: Intent, done: (Boolean) -> Unit) {
        val r = try {
            if (!SpeechRecognizer.isOnDeviceRecognitionAvailable(app)) {
                log("on-device recognizer not available")
                return done(false)
            }
            SpeechRecognizer.createOnDeviceSpeechRecognizer(app)
        } catch (e: Exception) {
            log("on-device recognizer failed: ${e.javaClass.simpleName}")
            return done(false)
        }
        val lang = intent.getStringExtra(RecognizerIntent.EXTRA_LANGUAGE) ?: ""
        runCheck(r, intent, "on-device", { s -> s.installedOnDeviceLanguages.any { sameLanguage(it, lang) } }, done)
    }

    /** Rule 2: the default recognizer is there and any of its language lists has the intent's language. */
    private fun default(intent: Intent, done: (Boolean) -> Unit) {
        val r = try {
            if (!SpeechRecognizer.isRecognitionAvailable(app)) {
                log("default recognizer not available")
                return done(false)
            }
            SpeechRecognizer.createSpeechRecognizer(app)
        } catch (e: Exception) {
            log("default recognizer failed: ${e.javaClass.simpleName}")
            return done(false)
        }
        val lang = intent.getStringExtra(RecognizerIntent.EXTRA_LANGUAGE) ?: ""
        runCheck(r, intent, "default", { s ->
            (s.supportedOnDeviceLanguages + s.onlineLanguages + s.installedOnDeviceLanguages).any { sameLanguage(it, lang) }
        }, done)
    }

    /**
     * checkRecognitionSupport with a 10 s cap. The callback, an error and the timeout race; only the first counts.
     * The timeout counts as "not supported" and writes nothing to disk.
     */
    private fun runCheck(
        r: SpeechRecognizer, intent: Intent, name: String, chinese: (RecognitionSupport) -> Boolean, done: (Boolean) -> Unit,
    ) {
        var finished = false
        fun finish(ok: Boolean, why: String) {
            if (finished) return
            finished = true
            main.removeCallbacksAndMessages(r)
            try { r.destroy() } catch (_: Exception) {}
            log("$name check: $why")
            done(ok)
        }
        main.postAtTime({ finish(false, "timed out after ${CHECK_TIMEOUT_MS / 1000} s") }, r, android.os.SystemClock.uptimeMillis() + CHECK_TIMEOUT_MS)
        try {
            r.checkRecognitionSupport(intent, app.mainExecutor, object : RecognitionSupportCallback {
                override fun onSupportResult(s: RecognitionSupport) {
                    val ok = chinese(s)
                    finish(ok, if (ok) "language found" else "language missing (installed=${s.installedOnDeviceLanguages.size}, " +
                        "on-device=${s.supportedOnDeviceLanguages.size}, online=${s.onlineLanguages.size})")
                }

                override fun onError(error: Int) = finish(false, "error $error")
            })
        } catch (e: Exception) {
            finish(false, "threw ${e.javaClass.simpleName}")
        }
    }

    companion object {
        const val ON_DEVICE = "on-device"
        const val DEFAULT = "default"
        const val DEAD = "rapp-speech-dead"
        const val TEST = "rapp-speech-test"
        const val CHECK_TIMEOUT_MS = 10_000L
        const val MIC_ASKED = "rapp-mic-asked"
        const val MIC = 7102
        const val NO_RESPONSE_MS = 3_000L
        const val STOP_WAIT_MS = 4_000L
        const val QUICK_MS = 1_000L
        const val QUICK_MAX = 3
        const val RESTART_DELAY_MS = 50L

        /** A BCP-47 tag for Chinese: `cmn-...` or `zh-...`, any case. */
        fun isChinese(tag: String): Boolean = tag.lowercase().let { it.startsWith("cmn") || it.startsWith("zh") }

        /** The same spoken language: equal first subtags, with `cmn` and `zh` one language. */
        fun sameLanguage(a: String, b: String): Boolean {
            fun base(t: String) = t.lowercase().substringBefore('-').substringBefore('_').let { if (it == "cmn") "zh" else it }
            return base(a).isNotEmpty() && base(a) == base(b)
        }

        /**
         * The language to listen in, as on iOS (Sources/RappSession/SpeechLanguage.swift, chineseFirst): the first
         * Chinese entry of the system's languages wins (an English UI with Chinese further down is common), else
         * the first entry, else en-US. Chinese is `cmn-Hans-CN`, or `cmn-Hant-TW` for traditional script or region.
         */
        fun speechLanguage(tags: List<String>): String {
            val chinese = tags.firstOrNull(::isChinese)
            if (chinese != null) {
                val t = chinese.lowercase()
                val hant = t.contains("hant") || (!t.contains("hans") && listOf("-tw", "-hk", "-mo").any { t.endsWith(it) || t.contains("$it-") })
                return if (hant) "cmn-Hant-TW" else "cmn-Hans-CN"
            }
            return tags.firstOrNull { it.isNotEmpty() && it != "und" } ?: "en-US"
        }

        /** The system's language list (not the app's: it declares no translations). */
        fun systemLanguages(): List<String> =
            Resources.getSystem().configuration.locales.let { l -> (0 until l.size()).map { l[it].toLanguageTag() } }

        /** The one intent both the support check and the recognition use. */
        fun speechIntent(): Intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE, speechLanguage(systemLanguages()))
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)

        /** The intent for a press: [speechIntent] plus partials, segments and the hotwords. The silence length is an `Int` (36 refuses a `Long`). */
        fun recognitionIntent(hotwords: List<String>): Intent = speechIntent()
            .putExtra(RecognizerIntent.EXTRA_PARTIAL_RESULTS, true)
            .putExtra(RecognizerIntent.EXTRA_SEGMENTED_SESSION, RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS)
            .putExtra(RecognizerIntent.EXTRA_SPEECH_INPUT_COMPLETE_SILENCE_LENGTH_MILLIS, 2000)
            .also { if (hotwords.isNotEmpty()) it.putStringArrayListExtra(RecognizerIntent.EXTRA_BIASING_STRINGS, ArrayList(hotwords)) }
    }
}
