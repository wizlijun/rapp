package com.rapphub.rapp

import android.app.Activity
import android.app.Application
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/**
 * Default Android speech host (as iOS/macOS `SpeechEngineAuto`; X-ASR design 2026-12-08): the X-ASR offline model
 * ([SpeechHostXasr]) once the user has downloaded it in 全局设置, Android's system recogniser ([SpeechHost]) until
 * then. On phones without a Chinese system recogniser (common in mainland China) the button still shows, and a press
 * without the model says where to download it.
 */
class SpeechHostAuto(
    private val app: Application,
    messenger: BinaryMessenger,
    host: AndroidHost,
) : Speech {
    private val channel = MethodChannel(messenger, "rapp/speech")
    private val system = SpeechHost(app, messenger, host, registerChannel = false)
    private val xasr = SpeechHostXasr(app, messenger, host, registerChannel = false, onStateChanged = ::emitStatus)

    private var active: String? = null
    private var systemProbed = false
    private var systemAvailable = false

    init {
        channel.setMethodCallHandler(::handle)
    }

    override fun attach(a: Activity) {
        system.attach(a)
        xasr.attach(a)
    }

    override fun detach(a: Activity) {
        system.detach(a)
        xasr.detach(a)
    }

    override fun onRequestPermissionsResult(requestCode: Int, grantResults: IntArray) {
        system.onRequestPermissionsResult(requestCode, grantResults)
        xasr.onRequestPermissionsResult(requestCode, grantResults)
    }

    override fun interrupt() {
        // Always interrupt both engines so xasr's 10 s warm microphone is closed immediately when the app pauses,
        // even if the last press ran on the system recogniser.
        xasr.interrupt()
        system.interrupt()
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "available" -> available(result)
            "engine" -> engine(result)
            "status" -> result.success(status())
            "download" -> {
                xasr.downloadNow()
                result.success(null)
            }
            "delete" -> {
                xasr.deleteModel()
                result.success(null)
            }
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

    private fun available(result: MethodChannel.Result) {
        if (xasr.isSupported) {
            result.success(true)
            if (!systemProbed) {
                systemProbed = true
                system.probeAvailable { ok ->
                    systemAvailable = ok
                    emitStatus()
                }
            }
        } else {
            systemProbed = true
            system.probeAvailable { ok ->
                systemAvailable = ok
                emitStatus()
                result.success(ok)
            }
        }
    }

    private fun engine(result: MethodChannel.Result) {
        xasr.prepareAtLaunch()
        val hasSystem = system.mode != null || systemAvailable
        val supported = xasr.isSupported
        val unavailable = if (hasSystem) SpeechHostXasr.SYSTEM_UNAVAILABLE else xasr.unavailableReason()
        result.success(
            mapOf(
                "name" to if (xasr.isLoaded) "xasr" else if (hasSystem) "system" else if (supported) "xasr" else "none",
                "final_wait_ms" to if (supported) SpeechHostXasr.FINAL_WAIT_MS else SYSTEM_FINAL_WAIT_MS,
                "denied" to SpeechHostXasr.words(app, SpeechHostXasr.DENIED),
                "denied_code" to SpeechHostXasr.DENIED,
                "unavailable" to SpeechHostXasr.words(app, unavailable),
                "unavailable_code" to unavailable,
            ),
        )
    }

    private fun status(): Map<String, Any?> {
        val hasSystem = system.mode != null || systemAvailable
        if (!xasr.isSupported) {
            return if (hasSystem) {
                mapOf("engine" to "system")
            } else {
                mapOf("engine" to "none", "model" to "unsupported")
            }
        }
        val m = xasr.statusMap()
        m["engine"] = when {
            xasr.isLoaded -> "xasr"
            hasSystem -> "system"
            else -> "none"
        }
        return m
    }

    private fun emitStatus() {
        channel.invokeMethod("status", status())
    }

    private fun start(call: MethodCall, result: MethodChannel.Result) {
        // Cancel any previous press on whichever engine owned it.
        when (active) {
            "xasr" -> xasr.cancel()
            "system" -> system.cancel()
        }
        if (xasr.isLoaded) {
            active = "xasr"
            xasr.start(result)
            return
        }
        if (system.mode != null) {
            // Release any warm XasrRecorder before handing the microphone to SpeechRecognizer.
            xasr.closeMic("switching to system")
            xasr.loadIfThere()
            active = "system"
            system.start(call, result)
            return
        }
        active = "xasr"
        xasr.start(result)
    }

    private fun stop() {
        when (active) {
            "xasr" -> xasr.stop()
            "system" -> system.stop()
        }
    }

    private fun cancel() {
        when (active) {
            "xasr" -> xasr.cancel()
            "system" -> system.cancel()
        }
    }

    companion object {
        private const val SYSTEM_FINAL_WAIT_MS = 2000
    }
}
