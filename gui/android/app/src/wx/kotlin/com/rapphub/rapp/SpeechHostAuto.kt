package com.rapphub.rapp

import android.app.Activity
import android.app.Application
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/**
 * Default official Android speech host (aligned with iOS/macOS `SpeechEngineAuto`, official design 2026-12-01 §4):
 * uses the WeChat offline model ([SpeechHostWx]) once downloaded and loaded, and falls back to Android's system
 * recogniser ([SpeechHost]) until then or on devices without dotprod. On phones without a Chinese system recogniser
 * (common in mainland China), voice stays available via [SpeechHostWx] whenever dotprod is supported.
 */
class SpeechHostAuto(
    app: Application,
    messenger: BinaryMessenger,
    host: AndroidHost,
) : Speech {
    private val channel = MethodChannel(messenger, "rapp/speech")
    private val system = SpeechHost(app, messenger, host, registerChannel = false)
    private val wx = SpeechHostWx(app, messenger, host, registerChannel = false, onStateChanged = ::emitStatus)

    private var active: String? = null
    private var systemProbed = false
    private var systemAvailable = false

    init {
        channel.setMethodCallHandler(::handle)
    }

    override fun attach(a: Activity) {
        system.attach(a)
        wx.attach(a)
    }

    override fun detach(a: Activity) {
        system.detach(a)
        wx.detach(a)
    }

    override fun onRequestPermissionsResult(requestCode: Int, grantResults: IntArray) {
        system.onRequestPermissionsResult(requestCode, grantResults)
        wx.onRequestPermissionsResult(requestCode, grantResults)
    }

    override fun interrupt() {
        // Always interrupt both engines so wx's 10 s warm microphone is closed immediately when the app pauses,
        // even if the last press ran on the system recogniser.
        wx.interrupt()
        system.interrupt()
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "available" -> available(result)
            "engine" -> engine(result)
            "status" -> result.success(status())
            "download" -> {
                wx.downloadNow()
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
        if (wx.isSupported) {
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
        wx.prepareAtLaunch()
        val hasSystem = system.mode != null || systemAvailable
        val supported = wx.isSupported
        result.success(
            mapOf(
                "name" to if (wx.isLoaded) "wx" else if (hasSystem) "system" else if (supported) "wx" else "none",
                "final_wait_ms" to if (supported) SpeechHostWx.FINAL_WAIT_MS else SYSTEM_FINAL_WAIT_MS,
                "denied" to SpeechHostWx.DENIED,
                "unavailable" to if (hasSystem) SYSTEM_UNAVAILABLE else wx.unavailableReason(),
            ),
        )
    }

    private fun status(): Map<String, Any?> {
        val hasSystem = system.mode != null || systemAvailable
        if (!wx.isSupported) {
            return if (hasSystem) {
                mapOf("engine" to "system")
            } else {
                mapOf("engine" to "none", "model" to "unsupported")
            }
        }
        val m = wx.statusMap()
        m["engine"] = when {
            wx.isLoaded -> "wx"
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
            "wx" -> wx.cancel()
            "system" -> system.cancel()
        }
        if (wx.isLoaded) {
            active = "wx"
            wx.start(result)
            return
        }
        if (system.mode != null) {
            // Release any warm WxRecorder before handing the microphone to SpeechRecognizer.
            wx.closeMic("switching to system")
            if (wx.isSupported) wx.triggerBackgroundPrepare()
            active = "system"
            system.start(call, result)
            return
        }
        active = "wx"
        wx.start(result)
    }

    private fun stop() {
        when (active) {
            "wx" -> wx.stop()
            "system" -> system.stop()
        }
    }

    private fun cancel() {
        when (active) {
            "wx" -> wx.cancel()
            "system" -> system.cancel()
        }
    }

    companion object {
        private const val SYSTEM_FINAL_WAIT_MS = 2000
        private const val SYSTEM_UNAVAILABLE = "语音识别暂时不可用，请重试，或用输入法上的语音键"
    }
}
