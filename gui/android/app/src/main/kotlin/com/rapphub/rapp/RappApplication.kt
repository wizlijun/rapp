package com.rapphub.rapp

import android.app.Activity
import android.app.Application
import android.content.ComponentCallbacks2
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Rect
import android.net.ConnectivityManager
import android.net.LinkProperties
import android.net.Network
import android.net.NetworkCapabilities
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.provider.Settings
import android.content.Context
import android.util.Log
import android.view.View
import android.view.WindowManager
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.embedding.engine.FlutterEngineCache
import io.flutter.embedding.engine.dart.DartExecutor
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.platform.PlatformView
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread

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

    lateinit var speech: Speech
        private set

    lateinit var pos: PosHost
        private set

    override fun onCreate() {
        super.onCreate()
        Files.sweep(this)
        val engine = FlutterEngine(this)
        // Before Dart runs: its first call is `paths`.
        host = AndroidHost(this, engine.dartExecutor.binaryMessenger)
        AppLanguage.register(engine.dartExecutor.binaryMessenger)
        engine.platformViewsController.registry.apply {
            registerViewFactory("rapp/reader", ReaderFactory(host::reader))
            registerViewFactory("rapp/copy", ReaderFactory(host::copy))
            registerViewFactory("rapp/web", ReaderFactory(host::web))
            registerViewFactory("rapp/canvas", CanvasFactory(engine.dartExecutor.binaryMessenger))
            registerViewFactory("rapp/char-table", CharTableFactory(this@RappApplication, engine.dartExecutor.binaryMessenger))
        }
        unlock = UnlockHost(this, engine.dartExecutor.binaryMessenger)
        speech = speechHost(this, engine.dartExecutor.binaryMessenger, host)
        pos = PosHost(this, engine.dartExecutor.binaryMessenger)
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
 * window goes to the Activity that is alive now ([attach]/[detach]); keepAwake, fullscreen and sessionActive are kept and
 * applied again to a rebuilt Activity, since Dart sends them only when they change. Native-to-Dart:
 * `systemUi`, when the share sheet or another app opens over it ([leave]); `memoryWarning`, from the process's trim callbacks; `installResult`, from [Installer]'s receiver; `pathChanged`, from a network callback that lives as long as the process (and so is never unregistered).
 */
class AndroidHost(private val app: Application, messenger: BinaryMessenger) {
    private val channel = MethodChannel(messenger, "rapp/android")
    private var activity: Activity? = null
    private var keepAwake = false
    private var fullscreen = false
    private var sessionActive = false
    private var keyboardAttached = false
    /** The readers up, by the id Dart gave them (views inside Flutter, reader-toolbar spec §4.3). */
    private val readers = mutableMapOf<String, ReaderPane>()

    /** The copy pages and web pages up, by the id Dart gave them; Flutter holds them as long as they are on its stack. */
    private val panes = mutableMapOf<String, PlatformView>()

    /** 后台提醒 (push spec §5). */
    val alerts = Alerts(app, channel, { activity }, { leave(it) })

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
        applyEdges(a)
        // Size, rotation and inset changes move the bands.
        a.window.decorView.addOnLayoutChangeListener { v, _, _, _, _, _, _, _, _ -> excludeEdges(v) }
    }

    /** From MainActivity.onDestroy; a newer Activity that attached already stays. */
    fun detach(a: Activity) {
        if (activity === a) activity = null
        // A web page's dialog was in its window.
        for (p in panes.values) (p as? WebPane)?.closeDialogs(a)
        if (a.isFinishing) Files.windowGone()
    }

    /** From MainActivity.onActivityResult. */
    fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        if (requestCode == Files.PICK_FILES) Files.onPicked(app, resultCode, data)
        if (requestCode == Files.PICK_ATTACHMENTS) {
            Files.onAttachments(app, resultCode, data) { channel.invokeMethod("attachmentsComing", null) }
        }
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
            "net" -> probeNetwork(result)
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
            "sessionActive" -> {
                sessionActive = call.argument<Boolean>("on") == true
                activity?.let(::applyEdges)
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
            "pageBack" -> {
                when (val p = panes[call.argument<String>("id")]) {
                    is CopyPane -> p.back()
                    is WebPane -> p.back()
                }
                result.success(null)
            }
            "pageForward" -> {
                (panes[call.argument<String>("id")] as? WebPane)?.forward()
                result.success(null)
            }
            "shareUrl" -> shareUrl(call.argument<String>("url") ?: "", result)
            // The web pages' store; the pages of files keep nothing once they are closed.
            "clearWebData" -> try {
                if (WebData.clear(app)) result.success(null) else result.error("busy", "the default store is in use", null)
            } catch (e: Exception) { // no web view on this device, or it is being updated
                Log.w("rapp", "web data not cleared: ${e.javaClass.simpleName}")
                result.error("failed", "no web view", null)
            }
            "webKeepsLogin" -> result.success(WebData.keepsLogin())
            "readerBeside" -> {
                readers[call.argument<String>("id")]?.beside(call.argument<String>("state") ?: "{}")
                result.success(null)
            }
            "readerUpdate" -> {
                val doc = call.argument<String>("doc")
                val words = call.argument<String>("words")
                if (doc != null && words != null) readers[call.argument<String>("id")]?.update(doc, words)
                result.success(null)
            }
            "readerMenu" -> {
                val items = call.argument<List<Map<String, Any?>>>("items").orEmpty()
                    .mapNotNull { i -> (i["act"] as? String)?.let { act -> (i["label"] as? String)?.let { act to it } } }
                readers[call.argument<String>("id")]?.menu(items)
                result.success(null)
            }
            "readerNotes" -> {
                val notes = call.argument<String>("notes")
                val words = call.argument<String>("words")
                if (notes != null && words != null) readers[call.argument<String>("id")]?.notes(notes, words)
                result.success(null)
            }
            "readerGoTo" -> {
                val key = call.argument<String>("key")
                val reader = readers[call.argument<String>("id")]
                if (key == null || reader == null) result.success(false) else reader.goTo(key) { result.success(it) }
            }
            "readerSection" -> {
                val reader = readers[call.argument<String>("id")]
                if (reader == null) result.success(null) else reader.section(call.argument<Boolean>("whole") ?: false) { result.success(it) }
            }
            "readerPanel" -> {
                readers[call.argument<String>("id")]?.panel(call.argument<String>("panel"))
                result.success(null)
            }
            "pickFiles" -> Files.pickFiles(activity, result)
            "pickAttachments" -> Files.pickAttachments(activity, call.argument<String>("kind") ?: "", result)
            "hasCamera" -> result.success(app.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY))
            "moveToBack" -> {
                activity?.moveTaskToBack(true)
                result.success(null)
            }
            else -> if (!Files.handle(app, ::start, call, result) && !Installer.handle(app, ::start, call, result) &&
                !alerts.handle(call, result)
            ) {
                result.notImplemented()
            }
        }
    }

    /** Shares the address [url] as text, by the system's share sheet. */
    private fun shareUrl(url: String, result: MethodChannel.Result) {
        if (url.isEmpty()) return result.error("shareUrl", "bad url", null)
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url)
        try {
            leave(Intent.createChooser(send, null))
            result.success(null)
        } catch (e: android.content.ActivityNotFoundException) {
            result.error("shareUrl", "no share sheet", null)
        }
    }

    /** Says the page [id] cannot be (`pageFailed`, once Dart has its view), and is nothing; Dart opens it its own way. */
    private fun failed(context: Context, id: String): PlatformView {
        Handler(Looper.getMainLooper()).post { channel.invokeMethod("pageFailed", mapOf("id" to id)) }
        return NoReader(context)
    }

    /** What a page with the id [id] says, to Dart, with its id. */
    private fun teller(id: String): (String, Map<String, Any>) -> Unit = { name, more -> channel.invokeMethod(name, more + ("id" to id)) }

    /** Keeps the page [make] makes as [id] until it is gone; one that cannot be made is [failed]. */
    private fun keep(context: Context, id: String, make: (gone: () -> Unit) -> PlatformView): PlatformView = try {
        lateinit var pane: PlatformView
        // Only itself: a view made again for the same page comes before the old one goes.
        pane = make { panes.remove(id, pane) }
        panes[id] = pane
        pane
    } catch (e: Exception) { // no web view on this device, or it is being updated
        Log.w("rapp", "no web view: ${e.javaClass.simpleName}")
        failed(context, id)
    }

    /** A copy page for Flutter (built-in browser spec §16): `id`, `path` (a web page in files/from). */
    fun copy(context: Context, args: Map<*, *>): PlatformView {
        val id = args["id"] as? String ?: return NoReader(context)
        val file = fileIn(File(app.filesDir, "rapp/files/from"), args["path"] as? String ?: "") ?: return failed(context, id)
        return keep(context, id) { gone -> CopyPane(context, file, teller(id), gone) }
    }

    /** A web page for Flutter (built-in browser spec §16): `id`, `url` (http or https). */
    fun web(context: Context, args: Map<*, *>): PlatformView {
        val id = args["id"] as? String ?: return NoReader(context)
        val url = args["url"] as? String ?: ""
        if (Uri.parse(url).scheme?.lowercase() !in setOf("http", "https")) return failed(context, id)
        return keep(context, id) { gone -> WebPane(context, url, teller(id), gone) { activity } }
    }

    /**
     * A reader for Flutter (reader-toolbar spec §4.3): `id`, `path` (a copy in files/from), `doc` and `theme` (JSON for
     * rapp.show); or `compare` (JSON for rapp.compare, live documents step 3 spec §9.2) in place of `doc`. One that cannot be
     * (no web view on this device, not a copy) says `readerFailed` and is nothing.
     */
    fun reader(context: Context, args: Map<*, *>): PlatformView {
        val id = args["id"] as? String ?: return NoReader(context)
        val compare = args["compare"] as? String
        val doc = args["doc"] as? String ?: compare?.let { "{}" }
        val theme = args["theme"] as? String
        val file = fileIn(File(app.filesDir, "rapp/files/from"), args["path"] as? String ?: "")
        try {
            if (doc != null && theme != null && file != null) {
                lateinit var pane: ReaderPane
                // Only itself: a view made again for the same page comes before the old one goes.
                pane = ReaderPane(context, file, doc, theme, compare, teller(id)) {
                    readers.remove(id, pane)
                }
                readers[id] = pane
                return pane
            }
        } catch (e: Exception) { // no web view on this device, or it is being updated
            Log.w("rapp", "no web view: ${e.javaClass.simpleName}")
        }
        android.os.Handler(android.os.Looper.getMainLooper()).post { channel.invokeMethod("readerFailed", mapOf("id" to id)) }
        return NoReader(context)
    }

    private fun leave(intent: Intent) {
        start(intent)
        channel.invokeMethod("systemUi", null)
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

    private fun applyEdges(a: Activity) = excludeEdges(a.window.decorView)

    /**
     * While a session is on stage, a band of each side edge goes to the picture instead of the back gesture,
     * like iOS deferring its edge gestures, so a drag that starts at the edge (a window, a selection, a
     * scroll bar) reaches A. The system honours 200dp per edge, so the band is the middle 200dp: back still
     * works from above and below it, and from the back button. API 29+; nothing to do without gesture insets.
     */
    private fun excludeEdges(v: View) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return
        val insets = ViewCompat.getRootWindowInsets(v)?.getInsets(WindowInsetsCompat.Type.systemGestures())
        val (w, h) = v.width to v.height
        if (!sessionActive || insets == null || w == 0 || h == 0) {
            if (v.systemGestureExclusionRects.isNotEmpty()) v.systemGestureExclusionRects = emptyList()
            return
        }
        val band = minOf(h, (200 * v.resources.displayMetrics.density).toInt())
        val top = (h - band) / 2
        val rects = buildList {
            if (insets.left > 0) add(Rect(0, top, insets.left, top + band))
            if (insets.right > 0) add(Rect(w - insets.right, top, w, top + band))
        }
        if (rects != v.systemGestureExclusionRects) v.systemGestureExclusionRects = rects
    }

    private fun watchNetwork() {
        val cm = app.getSystemService(ConnectivityManager::class.java) ?: return
        val cb = object : ConnectivityManager.NetworkCallback() {
            // What tells one Wi-Fi from the next on the same default network (iOS: interfaces and gateways).
            private var place: List<String>? = null

            override fun onAvailable(network: Network) {
                place = null
                changed()
            }

            override fun onLost(network: Network) {
                place = null
                changed()
            }

            // The first one after onAvailable only records the place; a later different one (another
            // interface or gateway, a roam the system keeps as one network) is a new path for the hub.
            override fun onLinkPropertiesChanged(network: Network, link: LinkProperties) {
                val now = listOf(link.interfaceName ?: "") + link.routes.filter { it.isDefaultRoute }.mapNotNull { it.gateway?.hostAddress }.sorted()
                val before = place
                place = now
                if (before != null && before != now) changed()
            }

            private fun changed() = channel.invokeMethod("pathChanged", null)
        }
        // On the main thread, where the channel must be called.
        cm.registerDefaultNetworkCallback(cb, Handler(Looper.getMainLooper()))
    }

    /**
     * One system HTTP probe plus current [ConnectivityManager] capabilities, matching iOS `IosPlugin.net`.
     * On OEM ROMs (Huawei/Honor/Xiaomi) where the user revoked per-app network access, activeNetwork is absent
     * or restricted, or socket connect fails with EPERM/EACCES/ENETUNREACH/SecurityException; a timeout or HTTP
     * error on an unrestricted Wi-Fi does NOT count as blocked so LAN-only use still boots.
     */
    private fun probeNetwork(result: MethodChannel.Result) {
        val started = SystemClock.uptimeMillis()
        val main = Handler(Looper.getMainLooper())
        thread(name = "rapp-android-net") {
            val cm = app.getSystemService(ConnectivityManager::class.java)
            val active = try { cm?.activeNetwork } catch (_: SecurityException) { null }
            val caps = try { active?.let { cm?.getNetworkCapabilities(it) } } catch (_: SecurityException) { null }
            val wifi = caps?.hasTransport(NetworkCapabilities.TRANSPORT_WIFI) == true
            val cellular = caps?.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR) == true
            val expensive = caps != null && !caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
            val notRestricted = caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_RESTRICTED) != false

            var status = 0
            var error = ""
            try {
                val c = URL(NET_PROBE_URL).openConnection() as HttpURLConnection
                c.connectTimeout = NET_PROBE_TIMEOUT_MS
                c.readTimeout = NET_PROBE_TIMEOUT_MS
                c.useCaches = false
                c.instanceFollowRedirects = false
                try {
                    status = c.responseCode
                } finally {
                    c.disconnect()
                }
            } catch (t: Throwable) {
                error = buildString {
                    append(t.javaClass.simpleName)
                    t.message?.takeIf { it.isNotEmpty() }?.let { append(": ").append(it) }
                    t.cause?.let { cause ->
                        append(" (").append(cause.javaClass.simpleName)
                        cause.message?.takeIf { it.isNotEmpty() }?.let { append(": ").append(it) }
                        append(")")
                    }
                }
            }
            val ok = error.isEmpty() && status == 200
            val blocked = isNetworkBlocked(
                ok = ok,
                error = error,
                hasActiveNetwork = active != null,
                notRestricted = notRestricted,
            )
            val reply = mapOf(
                "ok" to ok,
                "status" to status,
                "error" to error,
                "ms" to (SystemClock.uptimeMillis() - started).toInt(),
                "wifi" to wifi,
                "cellular" to cellular,
                "expensive" to expensive,
                "blocked" to blocked,
            )
            main.post { result.success(reply) }
        }
    }

    companion object {
        private const val NET_PROBE_URL = "https://captive.apple.com/hotspot-detect.html"
        private const val NET_PROBE_TIMEOUT_MS = 5_000

        internal fun isNetworkBlocked(
            ok: Boolean,
            error: String,
            hasActiveNetwork: Boolean,
            notRestricted: Boolean,
        ): Boolean {
            if (ok) return false
            if (!hasActiveNetwork || !notRestricted) return true
            val lower = error.lowercase()
            return lower.contains("securityexception") ||
                lower.contains("eperm") ||
                lower.contains("eacces") ||
                lower.contains("permission denied") ||
                lower.contains("operation not permitted") ||
                lower.contains("enetunreach") ||
                lower.contains("network is unreachable")
        }
    }
}
