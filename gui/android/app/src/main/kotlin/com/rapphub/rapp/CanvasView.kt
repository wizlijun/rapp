package com.rapphub.rapp

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory
import java.io.File

/**
 * The canvas page on Android (project canvas spec §10, plan C C5; the same as iOS's CanvasPlugin and CanvasWeb): the app's own
 * page (gui/assets/pages/canvas in the APK), which the app draws with `window.rapp`. It loads nothing from the network and
 * nothing of the device's, keeps nothing (no DOM storage), and nothing of the app is in its reach (no
 * addJavascriptInterface): the page asks for `open` and `place` by navigating, and only right after a tap or a drag is that
 * heard. It tells Dart [tell] `{"what": …}`: `ready` (each time the page has loaded: Dart sets the whole scene), `do`
 * (`url`, which Dart reads), `failed`. Its web view is in a box, so that a new one can take the place of one whose process
 * ended. [gone] is called once it is disposed.
 */
internal class CanvasPane(
    private val context: Context,
    val id: String,
    private val tell: (Map<String, Any?>) -> Unit,
    private val gone: () -> Unit = {},
) : PlatformView {
    private val box = FrameLayout(context)
    private val hold = DefaultWebData.hold()
    private var web: WebView = undoneIfThrows({ hold.release { forgetWebData() } }) { make() }

    /** The page has loaded and has `window.rapp`: until then what Dart says is dropped (it sets the whole scene on `ready`). */
    private var loaded = false

    /** Whether a web view whose process ended is made again. */
    private val budget = RebuildBudget(SystemClock::uptimeMillis)

    /** Its process ended for good: nothing is asked of it any more. */
    private var dead = false

    /** Dart closed it: nothing is said to Dart any more. */
    private var closed = false

    /** When a finger last left the page: a drag ends with the page's own navigation, which need not count as a gesture. */
    private var lastUp = 0L

    /** The finger on the page now, for `hold` (round-table spec §13). */
    private val press = CanvasPress()

    /**
     * With TalkBack's explore by touch the page's touches are made up (a double tap lands in the middle of what has the focus),
     * so no hold is taken from them: tapping the seat (open) is the way there (round-table spec §19 #10).
     */
    private val access = context.getSystemService(Context.ACCESSIBILITY_SERVICE) as? AccessibilityManager

    init {
        box.addView(web, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
    }

    override fun getView(): View = box

    override fun dispose() {
        closed = true
        hold.release {
            if (!dead) web.clearCache(true)
            forgetWebData()
        }
        box.removeAllViews()
        // One whose process ended for good was destroyed then.
        if (!dead) web.destroy()
        gone()
    }

    /** Dart is done with it: it says nothing more; Flutter disposes of the view. */
    fun close() {
        closed = true
        if (!dead) web.stopLoading()
    }

    /**
     * What Dart asks of the page (`rapp/canvas`): `set` (scene, opts), `patch` (patch), `theme` (theme), all JSON strings;
     * `fit`; `select` (node, none for no card). Dropped before the page has loaded.
     */
    fun call(method: String, args: Map<String, Any?>) {
        if (!loaded || dead || closed) return
        fun json(key: String) = (args[key] as? String)?.let { "JSON.parse(" + jsString(it) + ")" }
        when (method) {
            "set" -> {
                val scene = json("scene") ?: return
                run("rapp.set(" + scene + (json("opts")?.let { ", $it" } ?: "") + ")")
            }
            "patch" -> json("patch")?.let { run("rapp.patch($it)") }
            "theme" -> json("theme")?.let { run("rapp.theme($it)") }
            "fit" -> run("rapp.fit()")
            "select" -> run("rapp.select(" + ((args["node"] as? String)?.let(::jsString) ?: "null") + ")")
        }
    }

    private fun run(script: String) = web.evaluateJavascript(script, null)

    private fun say(what: String, more: Map<String, Any?> = emptyMap()) {
        if (!closed) tell(mapOf("what" to what) + more)
    }

    /** A web view with the page loading in it; one that throws on the way is destroyed. */
    private fun make(): WebView = WebView(context).also { w -> undoneIfThrows(w::destroy) { load(w) } }

    @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility") // the page's own script; the listener only notes the time
    @Suppress("DEPRECATION") // the two FromFileURLs: off by default, and it must stay so
    private fun load(w: WebView) {
        w.settings.apply {
            javaScriptEnabled = true // the canvas page's own script; a canvas's text never gets into the page as script
            domStorageEnabled = false
            // The page's files are in the APK (file:///android_asset), which this does not touch; no other file is read.
            allowFileAccess = false
            allowFileAccessFromFileURLs = false
            allowUniversalAccessFromFileURLs = false
            allowContentAccess = false
            // Nothing from the network, whatever the page says.
            blockNetworkLoads = true
            // The page moves and zooms the canvas itself.
            builtInZoomControls = false
            displayZoomControls = false
            setSupportZoom(false)
            // Media plays as the page asks, without a tap first (JetKVM's screen is a muted autoplay video).
            mediaPlaybackRequiresUserGesture = false
        }
        // Flutter's page shows through until the canvas is in: no white flash on a dark app.
        w.setBackgroundColor(Color.TRANSPARENT)
        w.setOnTouchListener { v, e ->
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> press.down(e.eventTime)
                // A second finger: a pinch, not a hold.
                MotionEvent.ACTION_POINTER_DOWN -> if (press.cancel()) say("up", mapOf("cancel" to true))
                MotionEvent.ACTION_UP -> {
                    lastUp = SystemClock.uptimeMillis()
                    if (press.up()) {
                        // Logical pixels, as Flutter's: dp.
                        val dp = v.resources.displayMetrics.density.takeIf { it > 0f } ?: 1f
                        say("up", mapOf("x" to (e.x / dp).toDouble(), "y" to (e.y / dp).toDouble()))
                    }
                }
                // Flutter or the system took the touch (a gesture over the view won, the window lost it).
                MotionEvent.ACTION_CANCEL -> if (press.cancel()) say("up", mapOf("cancel" to true))
            }
            false
        }
        w.webViewClient = Client()
        w.webChromeClient = QuietChrome()
        w.loadUrl(CANVAS_URL)
    }

    /** Its process ended: a new web view takes its place, as [budget] says; else Dart is told. */
    private fun processGone() {
        loaded = false
        // The view that had the finger is gone: its end will not be seen.
        if (press.cancel()) say("up", mapOf("cancel" to true))
        box.removeView(web)
        web.destroy()
        if (!closed && budget.crashed()) {
            try {
                web = make()
                box.addView(web, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                return
            } catch (e: Exception) { // no web view on this device now, or it is being updated
                Log.w("rapp", "canvas not made again: ${e.javaClass.simpleName}")
            }
        }
        dead = true
        hold.release { forgetWebData() }
        say("failed")
    }

    private inner class Client : WebViewClient() {
        /** The page itself; `open` and `place` go to Dart, right after a tap or a drag. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (view !== web) return true
            val url = request.url
            val gesture = request.hasGesture() || SystemClock.uptimeMillis() - lastUp < 1000
            val holding = press.holding(SystemClock.uptimeMillis()) && access?.isTouchExplorationEnabled != true
            // No directory: the canvas page reads none.
            val d = decide(PageKind.CANVAS, url.toString(), url.scheme, url.path, request.isForMainFrame, gesture, File("/"), holding)
            return when (d) {
                Decision.Allow -> false
                is Decision.Act -> true.also {
                    if (canvasAction(d.url) == "hold") press.tookHold()
                    say("do", mapOf("url" to d.url))
                }
                else -> true
            }
        }

        override fun onPageStarted(view: WebView, url: String?, favicon: android.graphics.Bitmap?) {
            if (view === web) loaded = false
        }

        /** The page's script has run by now (it is deferred): Dart sets the whole scene. */
        override fun onPageFinished(view: WebView, url: String?) {
            if (view !== web || dead || url?.startsWith(CANVAS_URL) != true) return
            loaded = true
            budget.loaded()
            say("ready")
        }

        /**
         * Every request comes by here but for the page's own files in file:///android_asset, which the web view never asks
         * about: so what this does is refuse everything that is not one of those (the network is blocked as well).
         */
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url
            if (canvasMayLoad(url.scheme, url.path)) return null
            return WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", emptyMap(), ByteArray(0).inputStream())
        }

        /** Without this the whole app ends with the page's process, and the hub with it. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            if (view === web && !dead) processGone()
            return true
        }
    }
}

/**
 * The press going on in the canvas page, for `hold` (round-table spec §13; the same as CanvasPress in gui/darwin/CanvasWeb.swift
 * and Taps in gui/desktop/canvas_rules.h): a `hold` is taken only while a press is going on that began less than [holdFor] ms
 * ago, one a press. Once one was taken ([tookHold]), [up] and [cancel] return true and the shell tells Dart how the press
 * ended (`{"what":"up","x","y"}` or `{"what":"up","cancel":true}`); a press that gave no hold says nothing. Times: ms, monotonic.
 */
internal class CanvasPress(private val holdFor: Long = 5_000) {
    private var downAt: Long? = null
    private var hold = false

    fun down(now: Long) {
        downAt = now
        hold = false
    }

    /** Let go. True: a hold was taken from it. */
    fun up(): Boolean = end()

    /** Taken away by the system. True: a hold was taken from it. */
    fun cancel(): Boolean = end()

    private fun end(): Boolean {
        val told = downAt != null && hold
        downAt = null
        hold = false
        return told
    }

    fun holding(now: Long): Boolean {
        val at = downAt ?: return false
        return !hold && now >= at && now - at < holdFor
    }

    fun tookHold() {
        if (downAt != null) hold = true
    }

    val holdTaken: Boolean get() = downAt != null && hold
}

/**
 * Whether a canvas page whose process ended is made again (by [crashed]): once per crash, and not again until the page made
 * again has stayed up [settle] ms since it last loaded ([loaded]); a second crash sooner, or before it has loaded at all, is
 * the end (a page that dies on each load, say for its memory, is not made again for ever). [now]: ms, monotonic.
 */
internal class RebuildBudget(private val now: () -> Long, private val settle: Long = 30_000) {
    /** When the page last loaded; null: not since it was last made again. */
    private var loadedAt: Long? = null
    private var spent = false

    fun loaded() {
        loadedAt = now()
    }

    /** Its process ended: true, make it again; false, it is the end. */
    fun crashed(): Boolean {
        val at = loadedAt
        if (spent && (at == null || now() - at < settle)) return false
        spent = true
        loadedAt = null
        return true
    }
}

/**
 * The view `rapp/canvas` and the channel `rapp/canvas` (gui/lib/canvas/canvas_pane.dart): each view holds one [CanvasPane],
 * known by the id Dart gave it; what it says goes to Dart as `event {id, what, url?}`. The canvas has no window of its own
 * here: `detach`, `attach`, `raise`, `showMain` are not implemented.
 */
internal class CanvasFactory(messenger: BinaryMessenger) : PlatformViewFactory(StandardMessageCodec.INSTANCE) {
    private val channel = MethodChannel(messenger, "rapp/canvas")

    /** The canvas pages up, by id, until Flutter disposes of them. */
    private val panes = mutableMapOf<String, CanvasPane>()

    init {
        channel.setMethodCallHandler(::handle)
    }

    /** `id`: the pane's. One that cannot be (no web view on this device) says `failed` and is nothing. */
    override fun create(context: Context, viewId: Int, args: Any?): PlatformView {
        val id = (args as? Map<*, *>)?.get("id") as? String ?: ""
        val tell: (Map<String, Any?>) -> Unit = { more -> channel.invokeMethod("event", more + ("id" to id)) }
        return try {
            lateinit var pane: CanvasPane
            // Only itself: a view made again for the same page comes before the old one goes.
            pane = CanvasPane(context, id, tell) { panes.remove(id, pane) }
            if (id.isNotEmpty()) panes.put(id, pane)?.close()
            pane
        } catch (e: Exception) { // no web view on this device, or it is being updated
            Log.w("rapp", "no web view: ${e.javaClass.simpleName}")
            // Once Dart has its view.
            Handler(Looper.getMainLooper()).post { tell(mapOf("what" to "failed")) }
            NoReader(context)
        }
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        val args = (call.arguments as? Map<*, *>)?.entries?.associate { it.key.toString() to it.value } ?: emptyMap()
        val id = args["id"] as? String ?: ""
        when (call.method) {
            "set", "patch", "theme", "fit", "select" -> {
                panes[id]?.call(call.method, args)
                result.success(null)
            }
            "close" -> {
                panes.remove(id)?.close()
                result.success(null)
            }
            else -> result.notImplemented()
        }
    }
}
