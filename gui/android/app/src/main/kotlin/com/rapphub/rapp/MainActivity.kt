package com.rapphub.rapp

import android.content.Intent
import android.net.ConnectivityManager
import android.net.Network
import android.net.Uri
import android.os.Build
import android.provider.Settings
import android.view.WindowManager
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.plugin.common.MethodChannel

/** The `rapp/android` channel (gui/lib/android_channel.dart). Native-to-Dart: `pathChanged`. */
class MainActivity : FlutterActivity() {
    private var channel: MethodChannel? = null
    private var netCallback: ConnectivityManager.NetworkCallback? = null

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        val ch = MethodChannel(flutterEngine.dartExecutor.binaryMessenger, "rapp/android")
        channel = ch
        ch.setMethodCallHandler { call, result ->
            when (call.method) {
                "paths" -> result.success(mapOf("files" to filesDir.absolutePath, "cache" to cacheDir.absolutePath))
                "deviceName" -> {
                    val n = Settings.Global.getString(contentResolver, Settings.Global.DEVICE_NAME)
                    result.success(if (n.isNullOrEmpty()) Build.MODEL else n)
                }
                "version" -> result.success(packageManager.getPackageInfo(packageName, 0).versionName ?: "")
                "openSettings" -> {
                    startActivity(
                        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.parse("package:$packageName"))
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                    )
                    result.success(null)
                }
                "keepAwake" -> {
                    val on = call.argument<Boolean>("on") == true
                    runOnUiThread {
                        if (on) window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                        else window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                    }
                    result.success(null)
                }
                "fullscreen" -> {
                    val on = call.argument<Boolean>("on") == true
                    runOnUiThread {
                        val c = WindowCompat.getInsetsController(window, window.decorView)
                        if (on) {
                            c.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                            c.hide(WindowInsetsCompat.Type.systemBars())
                        } else {
                            c.show(WindowInsetsCompat.Type.systemBars())
                        }
                    }
                    result.success(null)
                }
                "openUrl" -> {
                    val url = call.argument<String>("url") ?: ""
                    try {
                        startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                        result.success(null)
                    } catch (e: android.content.ActivityNotFoundException) {
                        result.error("no_app", "No app can open $url", null)
                    }
                }
                "moveToBack" -> {
                    moveTaskToBack(true)
                    result.success(null)
                }
                else -> result.notImplemented()
            }
        }
        watchNetwork()
    }

    private fun watchNetwork() {
        val cm = getSystemService(ConnectivityManager::class.java) ?: return
        val cb = object : ConnectivityManager.NetworkCallback() {
            override fun onAvailable(network: Network) = changed()
            override fun onLost(network: Network) = changed()
            private fun changed() = runOnUiThread { channel?.invokeMethod("pathChanged", null) }
        }
        netCallback = cb
        cm.registerDefaultNetworkCallback(cb)
    }

    override fun onDestroy() {
        netCallback?.let { getSystemService(ConnectivityManager::class.java)?.unregisterNetworkCallback(it) }
        netCallback = null
        super.onDestroy()
    }
}
