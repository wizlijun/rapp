package com.rapphub.rapp

import android.app.Activity
import android.app.Application
import android.content.ComponentCallbacks2
import android.content.Intent
import android.content.res.Configuration
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.view.WindowManager
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.embedding.engine.FlutterEngineCache
import io.flutter.embedding.engine.dart.DartExecutor
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/**
 * One FlutterEngine for the whole process, made here and kept in [FlutterEngineCache]. The system can
 * destroy and rebuild [MainActivity] while the process lives (a system overlay or a configuration it
 * applies by recreating); the Dart isolate, and the hub it started, must not go with it.
 */
class RappApplication : Application() {
    lateinit var host: AndroidHost
        private set
    lateinit var unlock: UnlockHost
        private set

    lateinit var speech: SpeechHost
        private set

    override fun onCreate() {
        super.onCreate()
        Files.sweep(this)
        val engine = FlutterEngine(this)
        // Before Dart runs: its first call is `paths`.
        host = AndroidHost(this, engine.dartExecutor.binaryMessenger)
        unlock = UnlockHost(this, engine.dartExecutor.binaryMessenger)
        speech = SpeechHost(this, engine.dartExecutor.binaryMessenger, host)
        Installer.register(this) { status, message -> host.installResult(status, message) }
        Installer.checkPaths(this)
        registerComponentCallbacks(object : ComponentCallbacks2 {
            override fun onTrimMemory(level: Int) {
                if (memoryWarns(level)) host.memoryWarning()
            }

            override fun onLowMemory() = host.memoryWarning()

            override fun onConfigurationChanged(newConfig: Configuration) {}
        })
        engine.dartExecutor.executeDartEntrypoint(DartExecutor.DartEntrypoint.createDefault())
        FlutterEngineCache.getInstance().put(ENGINE, engine)
    }

    companion object {
        const val ENGINE = "rapp"

        /**
         * Whether a trim level means the system is short of memory. From API 34 the system sends only
         * UI_HIDDEN and BACKGROUND; UI_HIDDEN just means the UI is out of sight, not that memory is low.
         * RUNNING_CRITICAL is kept for `am send-trim-memory` and later versions.
         */
        fun memoryWarns(level: Int): Boolean =
            level == ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL || level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND
    }
}

/**
 * The `rapp/android` channel (gui/lib/android_channel.dart), bound once to the process's engine. What needs a
 * window goes to the Activity that is alive now ([attach]/[detach]); keepAwake and fullscreen are kept and
 * applied again to a rebuilt Activity, since Dart sends them only when they change. Native-to-Dart:
 * `memoryWarning`, from the process's trim callbacks; `installResult`, from [Installer]'s receiver; `pathChanged`, from a network callback that lives as long as the process (and so is never unregistered).
 */
class AndroidHost(private val app: Application, messenger: BinaryMessenger) {
    private val channel = MethodChannel(messenger, "rapp/android")
    private var activity: Activity? = null
    private var keepAwake = false
    private var fullscreen = false
    private var keyboardAttached = false

    init {
        keyboardAttached = attachedOf(app.resources.configuration)
        channel.setMethodCallHandler(::handle)
        watchNetwork()
    }

    /** From MainActivity.onCreate: the window calls go to [a] from now on. */
    fun attach(a: Activity) {
        activity = a
        applyKeepAwake(a)
        applyFullscreen(a)
    }

    /** From MainActivity.onDestroy; a newer Activity that attached already stays. */
    fun detach(a: Activity) {
        if (activity === a) activity = null
    }

    /** From MainActivity.onActivityResult. */
    fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode == Files.PICK_FILES) Files.onPicked(app, resultCode, data)
    }

    /** The system installer's answer (Installer's receiver), as `installResult`. Called on the main thread. */
    fun installResult(status: Int, message: String) {
        channel.invokeMethod("installResult", mapOf("status" to status, "message" to message))
    }

    /** From MainActivity.onConfigurationChanged: tells Dart when a hardware keyboard comes or goes. */
    fun configChanged(c: Configuration) {
        val now = attachedOf(c)
        if (now == keyboardAttached) return
        keyboardAttached = now
        channel.invokeMethod("keyboardChanged", null)
    }

    private fun attachedOf(c: Configuration) =
        c.keyboard == Configuration.KEYBOARD_QWERTY && c.hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO

    /** The system is short of memory: Dart lets off-stage sessions drop their pictures. Called on the main thread. */
    fun memoryWarning() {
        channel.invokeMethod("memoryWarning", null)
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "paths" -> result.success(mapOf("files" to app.filesDir.absolutePath, "cache" to app.cacheDir.absolutePath))
            "deviceName" -> {
                val n = Settings.Global.getString(app.contentResolver, Settings.Global.DEVICE_NAME)
                result.success(if (n.isNullOrEmpty()) Build.MODEL else n)
            }
            // NameNotFoundException is a checked exception the channel does not catch; a crash for a label is too much.
            "version" -> result.success(try { app.packageManager.getPackageInfo(app.packageName, 0).versionName ?: "" } catch (_: Exception) { "" })
            "hardwareKeyboard" -> result.success(attachedOf(app.resources.configuration))
            "openSettings" -> {
                start(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:${app.packageName}")))
                result.success(null)
            }
            "keepAwake" -> {
                keepAwake = call.argument<Boolean>("on") == true
                activity?.let(::applyKeepAwake)
                result.success(null)
            }
            "fullscreen" -> {
                fullscreen = call.argument<Boolean>("on") == true
                activity?.let(::applyFullscreen)
                result.success(null)
            }
            "openUrl" -> {
                val url = call.argument<String>("url") ?: ""
                try {
                    start(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
                    result.success(null)
                } catch (e: android.content.ActivityNotFoundException) {
                    result.error("no_app", "No app can open $url", null)
                }
            }
            "pickFiles" -> Files.pickFiles(activity, result)
            "moveToBack" -> {
                activity?.moveTaskToBack(true)
                result.success(null)
            }
            else -> if (!Files.handle(app, ::start, call, result) && !Installer.handle(app, ::start, call, result)) {
                result.notImplemented()
            }
        }
    }

    private fun start(intent: Intent) {
        (activity ?: app).startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
    }

    private fun applyKeepAwake(a: Activity) {
        if (keepAwake) a.window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        else a.window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }

    private fun applyFullscreen(a: Activity) {
        val c = WindowCompat.getInsetsController(a.window, a.window.decorView)
        if (fullscreen) {
            c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            c.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            c.show(WindowInsetsCompat.Type.systemBars())
        }
    }

    private fun watchNetwork() {
        val cm = app.getSystemService(ConnectivityManager::class.java) ?: return
        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = changed()
            override fun onLost(network: Network) = changed()
            private fun changed() = channel.invokeMethod("pathChanged", null)
        }
        // On the main thread, where the channel must be called.
        cm.registerDefaultNetworkCallback(cb, Handler(Looper.getMainLooper()))
    }
}
