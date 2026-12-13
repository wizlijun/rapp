package com.rapphub.rapp

import android.Manifest
import android.app.Activity
import android.app.Application
import android.content.Intent
import android.content.pm.PackageManager
import android.location.Address
import android.location.Geocoder
import android.location.Location
import android.location.LocationManager
import android.net.Uri
import android.os.CancellationSignal
import android.os.Handler
import android.os.Looper
import android.provider.Settings
import android.util.Log
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel

/**
 * What the `rapp/pos` channel answers, the same as gui/macos/Runner/PosPlugin.swift's: `{ok: true, lat, lon, acc,
 * place?: {country, province, city, poi}}` or `{ok: false, code: denied|off|timeout|error, detail?}`. Pure, for the tests.
 */
object PosReply {
    /** Spec §7.2: the network first, then GPS, then the system's own fused one (not Google's); those switched on. */
    fun providers(enabled: (String) -> Boolean): List<String> =
        listOf(LocationManager.NETWORK_PROVIDER, LocationManager.GPS_PROVIDER, LocationManager.FUSED_PROVIDER).filter(enabled)

    /** Spec §16: featureName is often only the house number; then the street, else nothing. */
    fun poi(featureName: String?, thoroughfare: String?): String {
        val f = featureName?.trim().orEmpty()
        if (f.isNotEmpty() && !f.all { it.isDigit() }) return f
        return thoroughfare?.trim().orEmpty()
    }

    /** The four parts as pos-log takes them; null when all are empty (no place name). */
    fun place(country: String?, province: String?, city: String?, poi: String?): Map<String, String>? {
        val parts = mapOf(
            "country" to country.orEmpty(), "province" to province.orEmpty(), "city" to city.orEmpty(), "poi" to poi.orEmpty(),
        )
        return if (parts.values.all { it.isEmpty() }) null else parts
    }

    fun fix(lat: Double, lon: Double, acc: Float?, place: Map<String, String>?): Map<String, Any> {
        val out = mutableMapOf<String, Any>(
            "ok" to true, "lat" to lat, "lon" to lon, "acc" to if (acc != null && acc > 0f) Math.round(acc) else 0,
        )
        if (place != null) out["place"] = place
        return out
    }

    fun fail(code: String, detail: String? = null): Map<String, Any> =
        if (detail == null) mapOf("ok" to false, "code" to code) else mapOf("ok" to false, "code" to code, "detail" to detail)
}

/**
 * The `rapp/pos` channel (gui/lib/pos/pos_channel.dart; pos report spec §7.2). `fetch` takes one fix while the app is in
 * use (Android's own LocationManager, no Google services) and looks up its place name where the phone has a Geocoder;
 * `openSettings` opens rApp's page in the system settings. One fetch at a time: another meanwhile is answered `busy`.
 * The permission prompt goes through the Activity that is alive now ([attach]/[detach]). Neither the place nor the
 * coordinates are ever logged.
 */
class PosHost(private val app: Application, messenger: BinaryMessenger) {
    private val channel = MethodChannel(messenger, "rapp/pos")
    private val main = Handler(Looper.getMainLooper())
    private var activity: Activity? = null

    /** The fetch on its way, answered once. */
    private var pending: MethodChannel.Result? = null
    /** Whether it waits for the person to answer the permission prompt. */
    private var asking = false
    /** Bumped per fetch and per step, so a late timer or callback of an earlier one does nothing. */
    private var turn = 0
    private val cancels = mutableListOf<CancellationSignal>()

    init {
        channel.setMethodCallHandler(::handle)
    }

    /** From MainActivity.onCreate / onDestroy. */
    fun attach(a: Activity) {
        activity = a
    }

    fun detach(a: Activity) {
        if (activity === a) activity = null
    }

    /** From MainActivity.onRequestPermissionsResult: the approximate location alone is enough. */
    fun onRequestPermissionsResult(requestCode: Int, grantResults: IntArray) {
        if (requestCode != ASK || pending == null || !asking) return
        asking = false
        if (granted()) locate() else answer(PosReply.fail("denied"))
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        when (call.method) {
            "fetch" -> {
                if (pending != null) return result.success(PosReply.fail("error", "busy"))
                pending = result
                start()
            }
            "openSettings" -> {
                val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", app.packageName, null))
                (activity ?: app).startActivity(intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
                result.success(null)
            }
            else -> result.notImplemented()
        }
    }

    private fun granted() = PERMISSIONS.any { app.checkSelfPermission(it) == PackageManager.PERMISSION_GRANTED }

    private fun start() {
        turn++
        if (granted()) return locate()
        val a = activity ?: return answer(PosReply.fail("error", "no window"))
        asking = true
        after(ASK_MS) { answer(PosReply.fail("timeout", "no answer to the prompt")) }
        // Asked again each time: once the person said never, the system answers at once, without a prompt.
        a.requestPermissions(PERMISSIONS, ASK)
    }

    private fun locate() {
        asking = false
        turn++
        val lm = app.getSystemService(LocationManager::class.java) ?: return answer(PosReply.fail("error", "no location manager"))
        if (!lm.isLocationEnabled) return answer(PosReply.fail("off"))
        val providers = PosReply.providers { runCatching { lm.isProviderEnabled(it) }.getOrDefault(false) }
        if (providers.isEmpty()) return answer(PosReply.fail("off"))
        val at = turn
        after(FIX_MS) { answer(PosReply.fail("timeout")) }
        // All at once, the first fix wins: a network provider with no network would otherwise hold up GPS.
        var left = providers.size
        var refused = false
        fun gone() {
            if (--left == 0 && turn == at && pending != null) {
                answer(if (refused) PosReply.fail("denied") else PosReply.fail("timeout", "no fix"))
            }
        }
        for (p in providers) {
            val sig = CancellationSignal()
            cancels += sig
            try {
                lm.getCurrentLocation(p, sig, app.mainExecutor) { loc: Location? ->
                    if (turn != at || pending == null) return@getCurrentLocation
                    if (loc == null) return@getCurrentLocation gone()
                    turn++
                    cancelAll()
                    name(loc)
                }
            } catch (e: SecurityException) {
                refused = true
                gone()
            } catch (e: IllegalArgumentException) { // a provider that went away in between
                gone()
            }
        }
    }

    /** The place name of [loc]: without it, after its time, on any failure or with no Geocoder, the fix goes alone. */
    private fun name(loc: Location) {
        val at = turn
        val acc = if (loc.hasAccuracy()) loc.accuracy else null
        val plain = PosReply.fix(loc.latitude, loc.longitude, acc, null)
        if (!Geocoder.isPresent()) return answer(plain)
        after(PLACE_MS) { answer(plain) }
        fun done(a: Address?) = main.post {
            if (turn != at || pending == null) return@post
            val place = a?.let { PosReply.place(it.countryName, it.adminArea, it.locality, PosReply.poi(it.featureName, it.thoroughfare)) }
            answer(PosReply.fix(loc.latitude, loc.longitude, acc, place))
        }
        try {
            Geocoder(app).getFromLocation(loc.latitude, loc.longitude, 1, object : Geocoder.GeocodeListener {
                override fun onGeocode(addresses: MutableList<Address>) {
                    done(addresses.firstOrNull())
                }

                override fun onError(errorMessage: String?) {
                    done(null)
                }
            })
        } catch (e: Exception) {
            Log.w("rapp", "pos geocoder: ${e.javaClass.simpleName}")
            answer(plain)
        }
    }

    /** After [ms], unless the fetch has moved on: [then]. */
    private fun after(ms: Long, then: () -> Unit) {
        val at = turn
        main.postDelayed({ if (pending != null && turn == at) then() }, ms)
    }

    private fun cancelAll() {
        cancels.forEach { it.cancel() }
        cancels.clear()
    }

    private fun answer(value: Map<String, Any>) {
        turn++
        asking = false
        cancelAll()
        val r = pending ?: return
        pending = null
        if (value["ok"] != true) Log.i("rapp", "pos fetch: ${value["code"]} ${value["detail"] ?: ""}".trimEnd())
        r.success(value)
    }

    companion object {
        /** The permission request's code (7101/7102 are taken by Files and SpeechHost). */
        const val ASK = 7110
        const val FIX_MS = 15_000L
        const val PLACE_MS = 10_000L
        /** How long the permission prompt may stand unanswered (Dart gave up already). */
        const val ASK_MS = 60_000L
        val PERMISSIONS = arrayOf(Manifest.permission.ACCESS_COARSE_LOCATION, Manifest.permission.ACCESS_FINE_LOCATION)
    }
}
