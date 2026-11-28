package com.rapphub.rapp

import android.app.Application
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ApplicationInfo
import android.content.pm.PackageInstaller
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.io.IOException
import java.util.concurrent.Executors

/**
 * canInstall / openInstallSettings / installApk / versionCode / updateTestUrl of the `rapp/android` channel.
 * The APK goes to the system through a [PackageInstaller] session; the copy runs on one background thread, the
 * answer on the main thread. The installer's result comes back as a broadcast to a receiver that [register]
 * puts on the Application, so it lives as long as the process, not the Activity.
 */
object Installer {
    const val ACTION = "com.rapphub.rapp.INSTALL_RESULT"
    private const val TEST = "rapp-update-test"
    private val io = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())

    /** Whether [path] is inside cacheDir/update/ (after resolving `..` and links); the folder itself is not. */
    fun inUpdateDir(cacheDir: File, path: String): Boolean = try {
        File(path).canonicalPath.startsWith(File(cacheDir, "update").canonicalPath + File.separator)
    } catch (e: IOException) {
        false
    }

    fun handle(app: Application, start: (Intent) -> Unit, call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            "canInstall" -> result.success(app.packageManager.canRequestPackageInstalls())
            "openInstallSettings" -> {
                start(Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, Uri.parse("package:${app.packageName}")))
                result.success(null)
            }
            "installApk" -> install(app, call.argument<String>("path") ?: "", result)
            // 0 on a failed lookup: it only tells the log whether the last install took ("没装上" then).
            "versionCode" -> result.success(try { app.packageManager.getPackageInfo(app.packageName, 0).longVersionCode } catch (_: Exception) { 0L })
            "updateTestUrl" -> result.success(updateTestUrl(app))
            else -> return false
        }
        return true
    }

    /**
     * The receiver for the installer's answers. STATUS_PENDING_USER_ACTION starts the system's confirm screen and
     * goes no further; every other status goes to [onResult] (on the main thread, where receivers run).
     */
    fun register(app: Application, onResult: (status: Int, message: String) -> Unit) {
        val receiver = object : BroadcastReceiver() {
            override fun onReceive(ctx: Context, intent: Intent) {
                val status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)
                val message = intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE) ?: ""
                Log.i("rapp", "install: status $status")
                if (status == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                    val confirm = intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                    try {
                        if (confirm != null) return app.startActivity(confirm.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                        Log.w("rapp", "install: no confirm screen in the pending answer")
                    } catch (e: Exception) {
                        Log.w("rapp", "install: confirm screen failed to start", e)
                    }
                    // No confirm screen to show: Dart hears the pending status (a failure to it) instead of waiting forever.
                }
                onResult(status, message)
            }
        }
        app.registerReceiver(receiver, IntentFilter(ACTION), Context.RECEIVER_NOT_EXPORTED)
    }

    /** Debug builds only: logs whether [inUpdateDir] answers the four known cases right. */
    fun checkPaths(app: Application) {
        if (!debuggable(app)) return
        val c = app.cacheDir
        val ok = inUpdateDir(c, File(c, "update/a.apk").path) &&
            !inUpdateDir(c, File(c, "update/../a.apk").path) &&
            !inUpdateDir(c, File(c, "update-x/a.apk").path) &&
            !inUpdateDir(c, File(app.filesDir, "a.apk").path)
        Log.i("rapp", if (ok) "install: path check ok" else "install: path check FAILED")
    }

    private fun install(app: Application, path: String, result: MethodChannel.Result) {
        if (!inUpdateDir(app.cacheDir, path)) return result.error("bad_path", "not in the update folder", null)
        val file = File(path)
        val length = file.length()
        Log.i("rapp", "install: start $length")
        io.execute {
            val installer = app.packageManager.packageInstaller
            var session: PackageInstaller.Session? = null
            var id = -1
            var committed = false
            // Throwable all the way: whatever goes wrong, the caller gets exactly one answer.
            try {
                for (old in installer.mySessions) {
                    try { installer.abandonSession(old.sessionId) } catch (_: Exception) {}
                }
                id = installer.createSession(PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL))
                val s = installer.openSession(id).also { session = it }
                s.openWrite("rapp.apk", 0, length).use { out ->
                    file.inputStream().use { it.copyTo(out) }
                    s.fsync(out)
                }
                val sent = PendingIntent.getBroadcast(
                    app, 0, Intent(ACTION).setPackage(app.packageName),
                    PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
                )
                s.commit(sent.intentSender)
                committed = true
                try { s.close() } catch (_: Exception) {}
                Log.i("rapp", "install: committed $id")
                main.post { result.success(null) }
            } catch (e: Throwable) {
                if (!committed) {
                    // Opening the session can fail after it was created: then abandon it by id.
                    val s = session
                    try {
                        if (s != null) s.abandon() else if (id >= 0) installer.abandonSession(id)
                    } catch (_: Exception) {}
                }
                Log.w("rapp", "install: abandoned ${e.message}")
                main.post { result.error("install_failed", e.message, null) }
            }
        }
    }

    /** Debug builds only: the first line of files/rapp-update-test, trimmed; no file, or nothing in it: null. */
    private fun updateTestUrl(app: Application): String? {
        if (!debuggable(app)) return null
        return try {
            File(app.filesDir, TEST).readText().trim().lineSequence().first().trim().ifEmpty { null }
        } catch (e: Exception) {
            null
        }
    }

    private fun debuggable(app: Application) = app.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
}
