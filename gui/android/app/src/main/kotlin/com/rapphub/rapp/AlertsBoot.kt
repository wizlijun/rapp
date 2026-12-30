package com.rapphub.rapp

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.util.Log
import java.io.File

/**
 * 后台提醒 again after the phone starts, or after rApp was updated (android-parity: on iOS the push comes whatever runs; here the
 * app's own hub has to be up). When the switch was on (Dart's push settings, `<files>/rapp/local/push-phone.json`), the
 * service is started: the process comes up with it, Dart starts behind and goes on watching, as when the system restarts the
 * service itself. Off, or never set: nothing.
 */
class AlertsBoot : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        if (intent.action !in setOf(Intent.ACTION_BOOT_COMPLETED, Intent.ACTION_MY_PACKAGE_REPLACED)) return
        val text = try {
            File(context.filesDir, "rapp/local/push-phone.json").readText()
        } catch (e: Exception) {
            null
        }
        if (!alertsWereOn(text)) return
        try {
            context.startForegroundService(Intent(context, AlertsService::class.java))
        } catch (e: Exception) { // the system did not let it start now: the next time the app is opened, Dart starts it
            Log.w("rapp", "alerts after boot: " + e.javaClass.simpleName)
        }
    }
}

/** Whether Dart's push settings ([text] of push-phone.json) have 后台提醒 on: `"on": true`, nothing else. */
internal fun alertsWereOn(text: String?): Boolean = (text?.let { CharTableJson.parseOrNull(it) } as? Map<*, *>)?.get("on") == true
