package com.rapphub.rapp

import android.Manifest
import android.app.Activity
import android.app.Application
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.pm.ServiceInfo
import android.net.Uri
import android.os.Build
import android.os.IBinder
import android.provider.Settings
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/**
 * The phone maker's screens for letting an app start on its own and run in the background (push spec §5), first those of
 * [manufacturer]'s system: ColorOS (OPPO, OnePlus, realme), MagicOS (HONOR), EMUI (Huawei), HyperOS/MIUI (Xiaomi), OriginOS
 * (vivo). Pure, for the tests: package and class names.
 */
object VendorScreens {
    private val colorOs = listOf(
        "com.coloros.safecenter" to "com.coloros.safecenter.startupapp.StartupAppListActivity",
        "com.coloros.safecenter" to "com.coloros.safecenter.permission.startup.StartupAppListActivity",
        "com.oplus.safecenter" to "com.oplus.safecenter.startupapp.StartupAppListActivity",
        "com.oppo.safe" to "com.oppo.safe.permission.startup.StartupAppListActivity",
    )
    private val honor = listOf(
        "com.hihonor.systemmanager" to "com.hihonor.systemmanager.startupmgr.ui.StartupNormalAppListActivity",
    )
    private val huawei = listOf(
        "com.huawei.systemmanager" to "com.huawei.systemmanager.startupmgr.ui.StartupNormalAppListActivity",
        "com.huawei.systemmanager" to "com.huawei.systemmanager.optimize.process.ProtectActivity",
    )
    private val xiaomi = listOf(
        "com.miui.securitycenter" to "com.miui.permcenter.autostart.AutoStartManagementActivity",
        "com.miui.powerkeeper" to "com.miui.powerkeeper.ui.HiddenAppsConfigActivity",
    )
    private val vivo = listOf(
        "com.vivo.permissionmanager" to "com.vivo.permissionmanager.activity.BgStartUpManagerActivity",
        "com.iqoo.secure" to "com.iqoo.secure.ui.phoneoptimize.BgStartUpManager",
    )

    fun of(manufacturer: String): List<Pair<String, String>> {
        val m = manufacturer.lowercase()
        val first = when {
            m in setOf("oppo", "oneplus", "realme") -> colorOs
            m == "honor" -> honor
            m == "huawei" -> huawei
            m in setOf("xiaomi", "redmi", "poco") -> xiaomi
            m in setOf("vivo", "iqoo") -> vivo
            else -> emptyList()
        }
        return first + (colorOs + honor + huawei + xiaomi + vivo).filter { it !in first }
    }
}

/**
 * 后台提醒 on `rapp/android` (push spec §5): the notification permission, [AlertsService] that keeps the process (and the
 * hub in it) up while rApp is behind, one notification per device for its needs, and the phone maker's background
 * settings. Every word shown comes from Dart (the ARB files). A tap opens [MainActivity] with the device and the session:
 * Dart hears it as `alertsTap`; one it did not hear stays for `alertsTaken`.
 */
class Alerts(
    private val app: Application,
    private val channel: MethodChannel,
    private val activity: () -> Activity?,
    private val leave: (Intent) -> Unit,
) {
    companion object {
        const val ASK = 0x5054
        const val EXTRA_ID = "com.rapphub.rapp.alert.id"
        const val EXTRA_TERM = "com.rapphub.rapp.alert.term"
        const val NEEDS = "needs"
        const val WATCH = "watch"
        /** The security check's own channel (security patrol plan 「安卓」): turned off on its own in the system settings. */
        const val SEC = "sec"
        const val WATCH_ID = 1

        /** The channel of the notification for [id]: the security check's ([SEC], its tap id too) on its own one. */
        fun channelOf(id: String): String = if (id == SEC) SEC else NEEDS

        /** Device [id]'s notification: one per device, the next one takes its place. Never [WATCH_ID]. */
        fun noteId(id: String): Int = 1000 + (id.hashCode() and 0x7fffffff) % 1_000_000

        /** The ongoing notification of [AlertsService]. */
        fun watchNote(context: Context, title: String, text: String): Notification {
            val open = context.packageManager.getLaunchIntentForPackage(context.packageName)
            val tap = open?.let { PendingIntent.getActivity(context, 0, it, PendingIntent.FLAG_IMMUTABLE) }
            return NotificationCompat.Builder(context, WATCH)
                .setSmallIcon(R.drawable.ic_stat_rapp)
                .setContentTitle(title)
                .setContentText(text)
                .setOngoing(true)
                .setSilent(true)
                .setPriority(NotificationCompat.PRIORITY_MIN)
                .setContentIntent(tap)
                .build()
        }
    }

    private val manager get() = app.getSystemService(NotificationManager::class.java)
    private var asking: MethodChannel.Result? = null
    private var pending: Map<String, String>? = null

    /** The calls that are this one's; false for any other. */
    fun handle(call: MethodCall, result: MethodChannel.Result): Boolean {
        when (call.method) {
            "alertsAllow" -> allow(result)
            "alertsStart" -> {
                start(call)
                result.success(null)
            }
            "alertsStop" -> {
                app.stopService(Intent(app, AlertsService::class.java))
                result.success(null)
            }
            "alertsNotify" -> {
                notify(call)
                result.success(null)
            }
            "alertsTaken" -> {
                result.success(pending)
                pending = null
            }
            "alertsVendor" -> result.success(vendor())
            "pushClear" -> {
                clear()
                result.success(null)
            }
            else -> return false
        }
        return true
    }

    private fun allowed() = app.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED

    private fun allow(result: MethodChannel.Result) {
        if (allowed()) return result.success(true)
        val a = activity()
        if (a == null || asking != null) return result.success(false)
        asking = result
        a.requestPermissions(arrayOf(Manifest.permission.POST_NOTIFICATIONS), ASK)
    }

    /** From MainActivity.onRequestPermissionsResult. */
    fun onPermission(requestCode: Int, grantResults: IntArray) {
        if (requestCode != ASK) return
        val r = asking ?: return
        asking = null
        r.success(grantResults.firstOrNull() == PackageManager.PERMISSION_GRANTED)
    }

    private fun channels(call: MethodCall) {
        call.argument<String>("alertsChannel")?.let {
            manager.createNotificationChannel(NotificationChannel(NEEDS, it, NotificationManager.IMPORTANCE_HIGH))
        }
        call.argument<String>("watchChannel")?.let {
            manager.createNotificationChannel(NotificationChannel(WATCH, it, NotificationManager.IMPORTANCE_MIN))
        }
        call.argument<String>("secChannel")?.let {
            manager.createNotificationChannel(NotificationChannel(SEC, it, NotificationManager.IMPORTANCE_HIGH))
        }
    }

    private fun start(call: MethodCall) {
        channels(call)
        val title = call.argument<String>("title") ?: "rApp"
        val text = call.argument<String>("text") ?: ""
        AlertsService.words = title to text
        // Running already (the count changed, maybe with the app behind, where no service may be started): its note only.
        if (AlertsService.running) return manager.notify(WATCH_ID, watchNote(app, title, text))
        try {
            app.startForegroundService(Intent(app, AlertsService::class.java))
        } catch (e: Exception) { // started from behind: it waits for the app to be in front again
            Log.w("rapp", "alerts service: ${e.javaClass.simpleName}")
        }
    }

    private fun notify(call: MethodCall) {
        val id = call.argument<String>("id") ?: return
        val term = call.argument<String>("term") ?: return
        if (!allowed()) return
        channels(call)
        val open = Intent(app, MainActivity::class.java)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            .putExtra(EXTRA_ID, id)
            .putExtra(EXTRA_TERM, term)
        val tap = PendingIntent.getActivity(app, noteId(id), open, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE)
        // A channel never made (no words came) would drop it: the needs' one then.
        val ch = channelOf(id).takeIf { manager.getNotificationChannel(it) != null } ?: NEEDS
        val note = NotificationCompat.Builder(app, ch)
            .setSmallIcon(R.drawable.ic_stat_rapp)
            .setContentTitle(call.argument<String>("title") ?: "rApp")
            .setContentText(call.argument<String>("text") ?: "")
            .setAutoCancel(true)
            .setCategory(NotificationCompat.CATEGORY_REMINDER)
            .setContentIntent(tap)
            .build()
        try {
            manager.notify(noteId(id), note)
        } catch (e: SecurityException) {
            Log.w("rapp", "alerts notify: not allowed")
        }
    }

    /** rApp's delivered needs, not the ongoing one. */
    private fun clear() {
        for (n in manager.activeNotifications) {
            if (n.id != WATCH_ID) manager.cancel(n.tag, n.id)
        }
    }

    /** The phone maker's background settings, else the system's battery list, else this app's page. */
    private fun vendor(): Boolean {
        val pkg = app.packageName
        val tries = VendorScreens.of(Build.MANUFACTURER).map { (p, c) ->
            Intent().setComponent(ComponentName(p, c)).putExtra("package_name", pkg).putExtra("package_label", "rApp")
        } + listOf(
            Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS),
            Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", pkg, null)),
        )
        for (i in tries) {
            try {
                leave(i)
                return true
            } catch (_: Exception) { // not on this phone, or not for other apps to open
            }
        }
        return false
    }

    /** From MainActivity.onCreate and onNewIntent: an intent from a tapped notification goes to Dart. */
    fun tapped(intent: Intent?) {
        val id = intent?.getStringExtra(EXTRA_ID) ?: return
        val term = intent.getStringExtra(EXTRA_TERM) ?: return
        intent.removeExtra(EXTRA_ID)
        intent.removeExtra(EXTRA_TERM)
        val tap = mapOf("id" to id, "term" to term)
        pending = tap
        channel.invokeMethod("alertsTap", tap, object : MethodChannel.Result {
            override fun success(r: Any?) {
                if (r == true && pending == tap) pending = null
            }

            override fun error(code: String, message: String?, details: Any?) {}

            override fun notImplemented() {}
        })
    }
}

/**
 * Keeps the process up while 后台提醒 is on (push spec §5): the hub in it goes on watching the devices. Its one notification
 * says how many; the words are Dart's ([words], kept for a restart by the system).
 */
class AlertsService : Service() {
    companion object {
        @Volatile var running = false
        @Volatile var words: Pair<String, String> = "rApp" to ""
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val (title, text) = words
        ServiceCompat.startForeground(this, Alerts.WATCH_ID, Alerts.watchNote(this, title, text), ServiceInfo.FOREGROUND_SERVICE_TYPE_SPECIAL_USE)
        running = true
        return START_STICKY
    }

    override fun onDestroy() {
        running = false
        super.onDestroy()
    }
}
