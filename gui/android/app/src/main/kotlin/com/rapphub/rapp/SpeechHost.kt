package com.rapphub.rapp

import android.app.Application
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.os.Handler
import android.os.Looper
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
class SpeechHost(private val app: Application, messenger: BinaryMessenger, private val host: AndroidHost) {
    private val channel = MethodChannel(messenger, "rapp/speech")
    private val main = Handler(Looper.getMainLooper())

    /** The recognizer the check chose; `start` (a later task) builds the one it needs from this. */
    var mode: String? = null
        private set

    /** Debug builds only: `silent` in filesDir/rapp-speech-test; `start` then does not open a recognizer. */
    var silent = false
        private set

    init {
        channel.setMethodCallHandler(::handle)
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "available" -> available(result)
            else -> result.notImplemented()
        }
    }

    private fun log(s: String) = Log.i("rapp", "speech available: $s")

    private fun debuggable() = app.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0

    private fun available(result: MethodChannel.Result) {
        val dead = File(app.filesDir, DEAD)
        if (dead.exists()) {
            log("off, rule 5 (recorded by an earlier run)")
            result.success(false)
            return
        }
        if (debuggable()) {
            val hook = try { File(app.filesDir, TEST).readText().trim() } catch (e: Exception) { "" }
            if (hook == "use-default" || hook == "silent") {
                mode = DEFAULT
                silent = hook == "silent"
                log("on, test hook $hook")
                result.success(true)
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
            result.success(false)
            return
        }
        val intent = speechIntent()
        onDevice(intent) { ok ->
            if (ok) {
                mode = ON_DEVICE
                log("on, rule 1 (on-device, Chinese installed)")
                result.success(true)
            } else {
                default(intent) { ok2 ->
                    if (ok2) {
                        mode = DEFAULT
                        log("on, rule 2 (default recognizer, Chinese supported)")
                    } else {
                        log("off, rule 4 (no Chinese recognition)")
                    }
                    result.success(ok2)
                }
            }
        }
    }

    /** Rule 1: the on-device recognizer exists and has Chinese installed. */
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
        runCheck(r, intent, "on-device", { s -> s.installedOnDeviceLanguages.any(::isChinese) }, done)
    }

    /** Rule 2: the default recognizer is there and any of its language lists has Chinese. */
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
        runCheck(r, intent, "default", { s ->
            (s.supportedOnDeviceLanguages + s.onlineLanguages + s.installedOnDeviceLanguages).any(::isChinese)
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
                    finish(ok, if (ok) "Chinese found" else "no Chinese (installed=${s.installedOnDeviceLanguages.size}, " +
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

        /** A BCP-47 tag for Chinese: `cmn-...` or `zh-...`, any case. */
        fun isChinese(tag: String): Boolean = tag.lowercase().let { it.startsWith("cmn") || it.startsWith("zh") }

        /** The one intent both the support check and the recognition use. */
        fun speechIntent(): Intent = Intent(RecognizerIntent.ACTION_RECOGNIZE_SPEECH)
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE, "cmn-Hans-CN")
            .putExtra(RecognizerIntent.EXTRA_LANGUAGE_MODEL, RecognizerIntent.LANGUAGE_MODEL_FREE_FORM)
    }
}
