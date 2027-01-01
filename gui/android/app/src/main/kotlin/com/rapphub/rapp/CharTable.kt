package com.rapphub.rapp

import android.annotation.SuppressLint
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ApplicationInfo
import android.content.res.AssetManager
import android.graphics.Color
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import android.util.Log
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.accessibility.AccessibilityManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodCall
import io.flutter.plugin.common.MethodChannel
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory
import java.io.ByteArrayInputStream
import java.io.File
import java.io.FilterInputStream
import java.io.IOException
import java.io.InputStream
import java.io.RandomAccessFile
import java.nio.channels.Channels
import java.util.Locale
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors

// The character table on Android (android-parity; iOS: gui/ios/Runner/CharTable.swift, whose top comment is the contract,
// the same here): the page from rapp-roundtable's iOS bundle (gui/assets/pages/char-table in the APK) in a web view, its
// pictures from the cache Dart fills (<files>/rapp/char-table), and the one thing it may say: a tap on a seat, and the `rt`
// bridge (chat log, say, stop, view, voice, tv, speak, done by Dart). The view and the channel are both `rapp/char-table`,
// with the same calls and events as iOS's. What differs, and why (CharTableRules.kt has the rules):
//  - the page is at http://table.rapp-chars.invalid/, answered by shouldInterceptRequest: a web view here has no scheme of
//    its own for fetch. The bundle's `rapp-chars://table/` is turned into it by a script put into index.html (CharTableShim);
//  - the bridge is androidx.webkit's addWebMessageListener (only the page's own origin, the main frame, the table's page), which
//    the same script dresses as `window.webkit.messageHandlers.rt`: the bundle needs no change. A web view without it gives the
//    page no bridge, and the page hides what needs it;
//  - nothing goes out to the network but the origin the TV plays from now (`tv {allow}`);
//  - `audio` does nothing: no switch silences media here. A Host's line the app plays itself ([CharTableSound]) goes to an
//    AudioTrack for media.

/** The table's own store of web data (rt-ios-persist), apart from the web pages' ([WEB_PROFILE]) and the default one. */
internal const val CHARS_PROFILE = "rapp-chars"

/**
 * Where the table's page keeps what it keeps (rt-ios-persist, 峻哥 01-01: the speaker's switch, who the bar talks to, what was
 * not sent), so that it is there when the table opens again. On a device with profiles it is [CHARS_PROFILE], which only the
 * table's page uses and a wipe or 清除网页数据 empties ([WebData.clear]); without profiles the table holds the default store
 * as before ([DefaultWebData]), which keeps nothing once the last page of the app's own closes. On the main thread only.
 */
internal object CharTableStore {
    /** The default store's hold for a device without profiles ([own] false); null: the table's own store. */
    fun hold(own: Boolean = WebData.keepsLogin(), take: () -> DefaultWebData.Hold = { DefaultWebData.hold() }): DefaultWebData.Hold? =
        if (own) null else take()

    /** Gives back what [hold] took; the table's own store is kept. */
    fun release(hold: DefaultWebData.Hold?, clear: () -> Unit) {
        hold?.release(clear)
    }

    /** Gives [web] the table's store; first of all, before anything else is asked of it. */
    @SuppressLint("RequiresFeature") // hold() said the device has profiles
    fun use(web: WebView) {
        ProfileStore.getInstance().getOrCreateProfile(CHARS_PROFILE)
        WebViewCompat.setProfile(web, CHARS_PROFILE)
    }

    /** Empties the table's store (a wipe, 清除网页数据). */
    @SuppressLint("RequiresFeature") // only where the device has profiles
    fun clear() {
        val profile = ProfileStore.getInstance().getOrCreateProfile(CHARS_PROFILE)
        profile.cookieManager.removeAllCookies(null)
        profile.webStorage.deleteAllData()
    }
}

/**
 * One table's web view, known by [id]. What it says goes to [tell] as `{"what": …}` (`ready`, `do` with `url`, `failed`);
 * the page's `rt` calls go to [ask], whose answer is the page's reply. The web view is in a box so that a new one can take the
 * place of one whose process ended. [gone] once it is disposed.
 */
internal class CharTablePane(
    private val context: Context,
    val id: String,
    private val lang: String,
    private val cache: File,
    private val tell: (Map<String, Any?>) -> Unit,
    private val ask: (op: String, args: Map<String, Any?>, reply: (Any?, String?) -> Unit) -> Unit,
    private val gone: () -> Unit = {},
) : PlatformView {
    private val box = FrameLayout(context)
    /** The default store, held on a device without profiles; null: the table's own store ([CharTableStore]). */
    private val hold = CharTableStore.hold()
    private val assets: AssetManager = context.applicationContext.assets
    private val debug = context.applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0
    private val access = context.getSystemService(Context.ACCESSIBILITY_SERVICE) as? AccessibilityManager

    /** Which of the bundle's files the APK has, as they are asked (on the web view's threads). */
    private val inBundle = ConcurrentHashMap<String, Boolean>()

    private var web: WebView = undoneIfThrows({ CharTableStore.release(hold) { forgetWebData() } }) { make() }

    /** The table's page has loaded and has window.rt: until then what Dart says is dropped (it sends everything on ready). */
    private var loaded = false

    private val budget = RebuildBudget(SystemClock::uptimeMillis)

    /** Its process ended for good: nothing is asked of it any more. */
    private var dead = false

    /** Dart closed it: nothing is said to Dart any more. */
    private var closed = false

    /** When a finger last left the page: the page's tap is a script's navigation, which need not count as a gesture. */
    @Volatile private var lastUp = 0L

    /** The origin the TV plays from now (read on the web view's threads); null: nothing outside the app. */
    @Volatile var tv: String? = null
        private set

    init {
        box.addView(web, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
    }

    override fun getView(): View = box

    override fun dispose() {
        closed = true
        // clearCache empties the resource cache only: what the page keeps in its own store stays for the next opening.
        if (hold == null) {
            if (!dead) web.clearCache(true)
        } else {
            hold.release {
                if (!dead) web.clearCache(true)
                forgetWebData()
            }
        }
        box.removeAllViews()
        if (!dead) web.destroy()
        gone()
    }

    /** Dart is done with it: it says nothing more; Flutter disposes of the view. */
    fun close() {
        closed = true
        if (!dead) web.stopLoading()
    }

    /** What Dart asks of the page (the channel's calls in CharTable.swift's top comment). Dropped before the page has loaded. */
    fun call(method: String, args: Map<String, Any?>) {
        if (dead || closed) return
        if (method == "probe") {
            if (debug) {
                loaded = false
                web.loadUrl(CharTablePage.probe(args["query"] as? String ?: ""))
            }
            return
        }
        if (!loaded) return
        fun json(key: String) = (args[key] as? String)?.let { "JSON.parse(" + jsString(it) + ")" }
        when (method) {
            "feed" -> json("feed")?.let { run("rt.feed($it)") }
            "packs" -> run("rt.packs()")
            "focus" -> run("rt.focus(" + ((args["device"] as? String)?.let(::jsString) ?: "null") + ")")
            "power" -> json("power")?.let { run("rt.power($it)") }
            "visible" -> (args["on"] as? Boolean)?.let { run("rt.visible($it)") }
            // A page from before the bridge has no rt.voice, one from before speak no rt.speak.
            "voice" -> json("voice")?.let { run("if (typeof rt.voice === 'function') rt.voice($it)") }
            "speak" -> json("speak")?.let { run("if (typeof rt.speak === 'function') rt.speak($it)") }
            "bar" -> {
                val r = (args["right"] as? Number)?.toDouble() ?: return
                val b = (args["bottom"] as? Number)?.toDouble() ?: return
                run("{const s=document.documentElement.style;s.setProperty('--rapp-bar-right','" + r + "px');" +
                    "s.setProperty('--rapp-bar-bottom','" + b + "px')}")
            }
        }
    }

    /** Lets [origin] (one [CharTableTv.checked] takes) through to the network, and only it; null: nothing. */
    fun allowTv(origin: String?) {
        val o = CharTableTv.checked(origin)
        tv = o
        if (!dead) web.settings.blockNetworkLoads = o == null
    }

    private fun run(script: String) = web.evaluateJavascript(script, null)

    private fun say(what: String, more: Map<String, Any?> = emptyMap()) {
        if (!closed) tell(mapOf("what" to what) + more)
    }

    private fun make(): WebView = WebView(context).also { w ->
        undoneIfThrows(w::destroy) {
            // its own store first of all, before anything else is asked of the web view
            if (hold == null) CharTableStore.use(w)
            load(w)
        }
    }

    @SuppressLint("SetJavaScriptEnabled", "ClickableViewAccessibility") // the page's own script; the listener only notes the time
    @Suppress("DEPRECATION") // the two FromFileURLs: off by default, and it must stay so
    private fun load(w: WebView) {
        w.settings.apply {
            javaScriptEnabled = true // the table's own script; nothing of a Host's gets into the page as script
            // The page keeps the speaker's switch, who the bar talks to, what was not sent and the talk box's height, in the
            // table's own store (CharTableStore) for the next opening; without profiles in the default store, which is emptied
            // when the last page of the app's own closes (DefaultWebData).
            domStorageEnabled = true
            allowFileAccess = false
            allowFileAccessFromFileURLs = false
            allowUniversalAccessFromFileURLs = false
            allowContentAccess = false
            // Nothing from the network (the page's own address is answered before it would go out); the TV's origin, while it
            // plays from outside, is let through (allowTv).
            blockNetworkLoads = true
            cacheMode = WebSettings.LOAD_NO_CACHE
            builtInZoomControls = false
            displayZoomControls = false
            setSupportZoom(false)
            // A Host's voice (Web Audio) and the TV play without a tap of their own: the page wakes its sound on the owner's taps.
            mediaPlaybackRequiresUserGesture = false
        }
        // The app's ground shows through until the page is in; the table is laid out to fit the screen: it does not scroll.
        w.setBackgroundColor(Color.TRANSPARENT)
        w.isVerticalScrollBarEnabled = false
        w.isHorizontalScrollBarEnabled = false
        w.overScrollMode = View.OVER_SCROLL_NEVER
        w.setOnTouchListener { _, e ->
            if (e.actionMasked == MotionEvent.ACTION_UP) lastUp = SystemClock.uptimeMillis()
            false
        }
        w.webViewClient = Client()
        w.webChromeClient = QuietChrome()
        if (WebViewFeature.isFeatureSupported(WebViewFeature.WEB_MESSAGE_LISTENER)) {
            WebViewCompat.addWebMessageListener(w, CharTableShim.PORT, setOf(CharTablePage.ORIGIN)) { view, message, origin, mainFrame, reply ->
                val (callId, body) = CharTableShim.request(message.data) ?: return@addWebMessageListener
                fun answer(value: Any?, error: String?) {
                    if (!closed && view === web) reply.postMessage(CharTableShim.reply(callId, value, error))
                }
                // Only the table's own page, in the main frame, may ask (not the probe page, not a frame in it).
                if (view !== web || !mainFrame || origin.toString() != CharTablePage.ORIGIN || !CharTablePage.isTable(view.url)) {
                    return@addWebMessageListener answer(null, "not the table")
                }
                when (val c = CharTableRt.check(body)) {
                    is CharTableRt.Checked.Refused -> answer(null, c.why)
                    is CharTableRt.Checked.Ok -> ask(c.op, c.args) { value, error ->
                        // Without Dart's list the page has none of the ops: it hides what needs them.
                        if (c.op == "hello") answer(CharTableRt.hello(if (error == null) value else null), null) else answer(value, error)
                    }
                }
            }
        }
        w.loadUrl(CharTablePage.page(lang))
    }

    /** Its process ended: a new web view takes its place, as [budget] says; else Dart is told. */
    private fun processGone() {
        loaded = false
        box.removeView(web)
        web.destroy()
        if (!closed && budget.crashed()) {
            try {
                web = make()
                box.addView(web, ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
                allowTv(tv)
                return
            } catch (e: Exception) { // no web view on this device now, or it is being updated
                Log.w("rapp", "char table not made again: " + e.javaClass.simpleName)
            }
        }
        dead = true
        CharTableStore.release(hold) { forgetWebData() }
        say("failed")
    }

    /** Whether the APK has the bundle's file [rel]. */
    private fun has(rel: String): Boolean = inBundle.getOrPut(rel) {
        try {
            assets.open(CharTablePage.ASSETS + rel).close()
            true
        } catch (e: IOException) {
            false
        }
    }

    /** The answer to a request for the page's own address [url] ([range]: its Range header). */
    private fun serve(url: String, range: String?): WebResourceResponse {
        val headers = mutableMapOf("Cache-Control" to "no-store")
        fun empty(status: Int, reason: String) =
            WebResourceResponse("text/plain", "utf-8", status, reason, headers, ByteArrayInputStream(ByteArray(0)))
        fun ok(name: String, data: InputStream, status: Int = 200, reason: String = "OK") =
            WebResourceResponse(CharTablePage.type(name), if (CharTablePage.isText(name)) "utf-8" else null, status, reason, headers, data)
        return try {
            when (val s = CharTablePage.source(url, cache, ::has)) {
                null -> empty(404, "Not Found")
                is CharTablePage.Source.Bundle -> {
                    val data = assets.open(CharTablePage.ASSETS + s.rel)
                    if (s.rel != "index.html") return ok(s.rel, data)
                    val page = data.use { it.readBytes().toString(Charsets.UTF_8) }
                    ok(s.rel, ByteArrayInputStream(CharTableShim.into(page).toByteArray()))
                }
                is CharTablePage.Source.Cached -> {
                    if (!s.tv) return ok(s.file.name, s.file.inputStream())
                    // The TV's file may be a video of hundreds of MB: only the part asked for is read.
                    val size = s.file.length()
                    headers["Accept-Ranges"] = "bytes"
                    if (range == null) {
                        headers["Content-Length"] = size.toString()
                        return ok(s.file.name, s.file.inputStream())
                    }
                    val r = CharTablePage.range(range, size)
                    if (r == null) {
                        headers["Content-Range"] = "bytes */" + size
                        return empty(416, "Range Not Satisfiable")
                    }
                    headers["Content-Range"] = "bytes " + r.first + "-" + r.last + "/" + size
                    headers["Content-Length"] = (r.last - r.first + 1).toString()
                    ok(s.file.name, Part(s.file, r.first, r.last - r.first + 1), 206, "Partial Content")
                }
            }
        } catch (e: IOException) {
            empty(404, "Not Found")
        }
    }

    private inner class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            if (view !== web) return true
            val url = request.url.toString()
            // TalkBack taps without a touch.
            val tapped = request.hasGesture() || SystemClock.uptimeMillis() - lastUp < 1000 || access?.isTouchExplorationEnabled == true
            return when (val d = CharTableDecide.decide(url, request.isForMainFrame, tapped, tv, debug)) {
                CharTableNav.Allow -> false
                CharTableNav.Cancel -> true
                is CharTableNav.Act -> true.also { say("do", mapOf("url" to d.url)) }
            }
        }

        override fun onPageStarted(view: WebView, url: String?, favicon: android.graphics.Bitmap?) {
            if (view === web) loaded = false
        }

        /** The page's script has run by now: Dart sends the feed and the rest. The probe page has no window.rt: no ready. */
        override fun onPageFinished(view: WebView, url: String?) {
            if (view !== web || dead) return
            budget.loaded()
            if (!CharTablePage.isTable(url)) return
            loaded = true
            say("ready")
        }

        /**
         * Every request of the page comes by here (on the web view's threads): its own address is answered from the bundle and
         * the cache; the TV's origin, while it plays from outside, goes out; anything else is refused.
         */
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url.toString()
            if (request.url.host == CharTablePage.HOST) {
                val range = request.requestHeaders.entries.firstOrNull { it.key.equals("Range", ignoreCase = true) }?.value
                return serve(url, range)
            }
            if (CharTableDecide.mayFetch(url, tv)) return null
            return WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", emptyMap(), ByteArrayInputStream(ByteArray(0)))
        }

        /** Without this the whole app ends with the page's process, and the hub with it. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            if (view === web && !dead) processGone()
            return true
        }
    }
}

/** [left] bytes of [file] from [from]: the part of the TV's file a range asks for. */
private class Part(file: File, from: Long, private var left: Long) :
    FilterInputStream(RandomAccessFile(file, "r").let { f -> f.seek(from); Channels.newInputStream(f.channel) }) {
    override fun read(): Int {
        if (left <= 0) return -1
        return super.read().also { if (it >= 0) left-- }
    }

    override fun read(b: ByteArray, off: Int, len: Int): Int {
        if (left <= 0) return -1
        return super.read(b, off, minOf(len.toLong(), left).toInt()).also { if (it > 0) left -= it }
    }

    override fun available(): Int = minOf(super.available().toLong(), left).toInt()
}

/**
 * A Host's voice played by the app itself (phone-speak-stutter's `play: native`; iOS's CharTableSound): one AudioTrack a line,
 * for media (USAGE_MEDIA, speech), 16-bit mono PCM at the WAV's rate. Pieces are written as they come, on a thread of their
 * own (a write waits while the track is full); `end` answers once all of the line has played, with how often it ran dry;
 * `stop` drops what is left at once. The level of what plays goes to [level] about 15 times a second, on the main thread.
 */
internal class CharTableSound {
    private val main = Handler(Looper.getMainLooper())
    private val writer = Executors.newSingleThreadExecutor { r -> Thread(r, "rapp-char-sound").apply { isDaemon = true } }
    private var track: AudioTrack? = null
    var token: String? = null
        private set
    private var written = 0L
    private var started = false

    /** Times it ran out before the next piece came, this line (as iOS counts them). */
    private var dry = 0
    private val levels = CharTableLevels()
    private var draining: ((Map<String, Any?>) -> Unit)? = null

    /** Bumped by [release]: writes queued before it are dropped. */
    @Volatile private var round = 0
    var level: ((String, Double) -> Unit)? = null

    private val tick = object : Runnable {
        override fun run() {
            val t = track ?: return
            val token = token ?: return
            val head = head(t)
            levels.at(head)?.let { level?.invoke(token, it) }
            val done = draining
            if (done != null && head >= written) {
                draining = null
                val d = dry
                release()
                done(mapOf("dry" to d))
                return
            }
            main.postDelayed(this, 66)
        }
    }

    /** Where the track is playing now, in frames. */
    private fun head(t: AudioTrack): Long = try {
        t.playbackHeadPosition.toLong() and 0xffffffffL
    } catch (e: IllegalStateException) {
        0
    }

    fun begin(token: String, rate: Int) {
        stop(null)
        this.token = token
        dry = 0
        val min = AudioTrack.getMinBufferSize(rate, AudioFormat.CHANNEL_OUT_MONO, AudioFormat.ENCODING_PCM_16BIT)
        track = try {
            AudioTrack.Builder()
                .setAudioAttributes(
                    AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_SPEECH).build(),
                )
                .setAudioFormat(
                    AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT).setSampleRate(rate)
                        .setChannelMask(AudioFormat.CHANNEL_OUT_MONO).build(),
                )
                .setTransferMode(AudioTrack.MODE_STREAM)
                // Half a second: Dart keeps 300 ms back before the first piece, and a piece is 100–300 ms.
                .setBufferSizeInBytes(maxOf(min, rate))
                .build()
        } catch (e: Exception) {
            Log.w("rapp", "char table sound: " + e.javaClass.simpleName)
            null
        }
    }

    fun feed(token: String, pcm: ByteArray) {
        val t = track
        if (token != this.token || t == null || pcm.size < 2) return
        val n = pcm.size / 2
        // All that came before has played: it ran dry before this piece.
        if (started && head(t) >= written) dry++
        levels.add(written, pcm, n)
        written += n
        val r = round
        val first = !started
        writer.execute {
            if (round != r) return@execute
            try {
                // The first piece goes in before the track plays (as much as fits: a write to a track that does not play
                // waits for ever once it is full), so that it does not start empty.
                var off = 0
                if (first) {
                    off = t.write(pcm, 0, n * 2, AudioTrack.WRITE_NON_BLOCKING).coerceAtLeast(0)
                    t.play()
                }
                if (off < n * 2) t.write(pcm, off, n * 2 - off, AudioTrack.WRITE_BLOCKING)
            } catch (e: IllegalStateException) { // released meanwhile
            }
        }
        if (first) {
            started = true
            main.removeCallbacks(tick)
            main.post(tick)
        }
    }

    /** [done] once all of [token] has played (at once when nothing is left, or it is not the line playing). */
    fun end(token: String, done: (Map<String, Any?>) -> Unit) {
        if (token != this.token || track == null || written == 0L) {
            val d = dry
            if (token == this.token) release()
            return done(mapOf("dry" to d))
        }
        draining?.invoke(mapOf("dry" to dry))
        draining = done
    }

    /** Drops what is left of [token] (null: of any line). */
    fun stop(token: String?) {
        if (token != null && token != this.token) return
        val d = draining
        draining = null
        val was = dry
        release()
        d?.invoke(mapOf("dry" to was, "stopped" to true))
    }

    private fun release() {
        round++
        main.removeCallbacks(tick)
        val t = track
        track = null
        token = null
        written = 0
        started = false
        levels.clear()
        if (t != null) {
            try {
                t.pause()
                t.flush()
            } catch (e: IllegalStateException) {
            }
            // After the writes queued: one may be waiting in it.
            writer.execute { t.release() }
        }
    }
}

/**
 * The view `rapp/char-table` and the channel `rapp/char-table` (gui/lib/char_table/char_table_pane.dart): each view holds one
 * [CharTablePane], known by the id Dart gave it; what it says goes to Dart as `event {id, what, …}`, the page's `rt` calls as
 * `rt {id, op, args}`. Power and heat go to every pane up, when it is made and on each change.
 */
internal class CharTableFactory(private val app: Context, messenger: BinaryMessenger) : PlatformViewFactory(StandardMessageCodec.INSTANCE) {
    private val channel = MethodChannel(messenger, "rapp/char-table")
    private val panes = mutableMapOf<String, CharTablePane>()
    private val main = Handler(Looper.getMainLooper())
    private val power = app.getSystemService(Context.POWER_SERVICE) as? PowerManager

    /** Where Dart keeps the pictures (charTableCacheAt). */
    private val cache = File(app.filesDir, "rapp/char-table")

    private val sound by lazy { CharTableSound() }
    private var soundOf = ""

    init {
        channel.setMethodCallHandler(::handle)
        app.registerReceiver(
            object : BroadcastReceiver() {
                override fun onReceive(context: Context, intent: Intent) {
                    powerChanged()
                }
            },
            IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED),
            Context.RECEIVER_NOT_EXPORTED,
        )
        power?.addThermalStatusListener(app.mainExecutor) { powerChanged() }
    }

    private fun powerNow(): Map<String, Any?> = CharTablePower.event(power?.isPowerSaveMode == true, power?.currentThermalStatus ?: 0)

    private fun powerChanged() {
        main.post {
            val now = powerNow()
            for (id in panes.keys.toList()) teller(id)(now)
        }
    }

    private fun teller(id: String): (Map<String, Any?>) -> Unit = { more -> channel.invokeMethod("event", more + ("id" to id)) }

    /** The page's `rt` call, to Dart as `rt {id, op, args}`; its answer (a map) is the reply, its error the words it is rejected with. */
    private fun asker(id: String): (String, Map<String, Any?>, (Any?, String?) -> Unit) -> Unit = { op, args, reply ->
        channel.invokeMethod("rt", mapOf("id" to id, "op" to op, "args" to args), object : MethodChannel.Result {
            override fun success(result: Any?) = if (result is Map<*, *>) reply(result, null) else reply(null, "no answer")
            override fun error(code: String, message: String?, details: Any?) = reply(null, message ?: code)
            override fun notImplemented() = reply(null, "unsupported")
        })
    }

    /** `id`, `lang`. One that cannot be (no web view on this device) says `failed` and is nothing. */
    override fun create(context: Context, viewId: Int, args: Any?): PlatformView {
        val a = args as? Map<*, *>
        val id = a?.get("id") as? String ?: ""
        val tell = teller(id)
        return try {
            lateinit var pane: CharTablePane
            // Only itself: a view made again for the same page comes before the old one goes.
            pane = CharTablePane(context, id, a?.get("lang") as? String ?: "en", cache, tell, asker(id)) { panes.remove(id, pane) }
            if (id.isNotEmpty()) panes.put(id, pane)?.close()
            // Power and heat as they are, once Dart has the view.
            main.post { tell(powerNow()) }
            pane
        } catch (e: Exception) { // no web view on this device, or it is being updated
            Log.w("rapp", "no web view for the char table: " + e.javaClass.simpleName)
            main.post { tell(mapOf("what" to "failed")) }
            NoReader(context)
        }
    }

    /** `sound {id, token, action: begin | feed | end | stop, rate?, pcm?}` (speak.dart's CharSpeakSound). */
    private fun soundCall(id: String, args: Map<String, Any?>, result: MethodChannel.Result) {
        val token = CharTableRt.token(args["token"]) ?: return result.success(null)
        when (args["action"]) {
            "begin" -> {
                val rate = (args["rate"] as? Number)?.toInt() ?: 24000
                if (rate !in 8000..192_000) return result.success(null)
                soundOf = id
                sound.level = { t, v ->
                    panes[id]?.call("speak", mapOf("speak" to "{\"token\":\"" + t + "\",\"level\":" + String.format(Locale.ROOT, "%.2f", v) + "}"))
                }
                sound.begin(token, rate)
                result.success(null)
            }
            "feed" -> {
                (args["pcm"] as? ByteArray)?.let { sound.feed(token, it) }
                result.success(null)
            }
            "end" -> sound.end(token) { result.success(it) }
            "stop" -> {
                sound.stop(token)
                result.success(null)
            }
            else -> result.success(null)
        }
    }

    private fun handle(call: MethodCall, result: MethodChannel.Result) {
        val args = (call.arguments as? Map<*, *>)?.entries?.associate { it.key.toString() to it.value } ?: emptyMap()
        val id = args["id"] as? String ?: ""
        when (call.method) {
            "feed", "packs", "focus", "power", "visible", "bar", "probe", "voice", "speak" -> {
                panes[id]?.call(call.method, args)
                result.success(null)
            }
            // Nothing silences media here: the page's sound plays as it is.
            "audio" -> result.success(null)
            "sound" -> soundCall(id, args, result)
            "tv" -> {
                panes[id]?.allowTv(args["allow"] as? String)
                result.success(null)
            }
            "close" -> {
                if (soundOf == id) sound.stop(null)
                panes.remove(id)?.close()
                result.success(null)
            }
            else -> result.notImplemented()
        }
    }
}
