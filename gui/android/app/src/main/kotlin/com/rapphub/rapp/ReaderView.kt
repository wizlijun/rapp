package com.rapphub.rapp

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.net.Uri
import android.view.ActionMode
import android.view.Menu
import android.view.MenuItem
import android.view.View
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory
import java.io.File

/**
 * The reader as a view inside Flutter (reader-toolbar spec §4.3; built-in browser spec §5.1): the app's own page showing the
 * document [doc] (JSON for rapp.show; [update] gives it a newer one) of the copy [file]'s directory, in the app's colours [theme]. It reads only the pictures
 * of that directory and nothing from the network, leaves nothing behind, and nothing of the app is in its reach (no
 * addJavascriptInterface): the page draws no button, the bar over it is Flutter's; a tapped link is all it can say, by
 * [told]: a file of the directory (`readerOpen`) or an address, for a web page on top (`pageUrl`); and `readerFailed`. What
 * is selected it is asked for, when the person taps one of the app's items in the menu over it (`readerPicked`). It
 * uses the default store ([DefaultWebData]). [gone] is called once it is disposed. With [compare] (JSON {parts, who, words}
 * for rapp.compare, live documents step 3 spec §9.2) it shows two versions in one instead of [doc].
 */
internal class ReaderPane(
    context: Context,
    file: File,
    private var doc: String,
    private val theme: String,
    private val compare: String?,
    private val told: (String, Map<String, Any>) -> Unit,
    private val gone: () -> Unit,
) : PlatformView {
    private val dir = file.parentFile!!
    private val web = ReaderWeb(context, ::pick)
    private val hold = undoneIfThrows(web::destroy) { DefaultWebData.hold() }

    /** The latest state of its card and outline, and whether the page has its document. */
    private var besideState: String? = null
    private var given = false

    /** A panel asked for before the page had its document: opened once it has. */
    private var panelWanted: String? = null

    /** The notes on the document and the words for them, JSON for rapp.notes. */
    private var notesState: Pair<String, String>? = null

    /** The page's process ended: the web view is not to be used any more (Android's rule), only destroyed. */
    private var dead = false

    init {
        undoneIfThrows({ hold.release { forgetWebData() }; web.destroy() }) { load() }
    }

    override fun getView(): View = web

    override fun dispose() {
        release()
        web.destroy()
        gone()
    }

    /** Its use of the default store ends, once: when its process ends, or when it is disposed. */
    private fun release() = hold.release {
        if (!dead) web.clearCache(true)
        forgetWebData()
    }

    @SuppressLint("SetJavaScriptEnabled")
    @Suppress("DEPRECATION") // the two FromFileURLs: off by default, and it must stay so
    private fun load() {
        web.settings.apply {
            javaScriptEnabled = true // the reader's own script; a document's never gets into the page
            domStorageEnabled = false
            allowFileAccess = true // the page itself is one; [Client] refuses the others
            allowFileAccessFromFileURLs = false
            allowUniversalAccessFromFileURLs = false
            allowContentAccess = false
            // The reader reads nothing from the network, whatever it says (built-in browser spec §3).
            blockNetworkLoads = true
            useWideViewPort = true
            loadWithOverviewMode = false
            builtInZoomControls = true
            displayZoomControls = false
            // Media plays as the page asks, without a tap first (JetKVM's screen is a muted autoplay video).
            mediaPlaybackRequiresUserGesture = false
        }
        // Flutter's page shows through until the document is in: no white flash on a dark app.
        web.setBackgroundColor(Color.TRANSPARENT)
        web.webViewClient = Client()
        web.webChromeClient = QuietChrome()
        web.loadUrl(READER_URL)
    }

    /** The card and the outline of the document, as JSON for rapp.beside. */
    fun beside(state: String) {
        besideState = state
        if (given) run("rapp.beside(JSON.parse(" + jsString(state) + "))")
    }

    /** Opens the page's panel [name] (outline, card), or closes it when it is open; null closes either. */
    fun panel(name: String?) {
        if (given) run("rapp.panel(" + (name?.let(::jsString) ?: "null") + ")") else panelWanted = name
    }

    /**
     * The document is [doc] now, JSON as for rapp.show: the page changes in place (live documents spec §6.2). [words]: JSON for
     * the line about changes out of sight. A page that cannot says `readerFailed`; one that is not up yet gets it when it is.
     */
    fun update(doc: String, words: String) {
        this.doc = doc
        if (!given || dead) return
        // evaluateJavascript says nothing of an exception but a null, so the script answers itself.
        val script = "(function(){try{rapp.update(JSON.parse(" + jsString(doc) + "),JSON.parse(" + jsString(words) + "));return 1}" +
            "catch(e){return 0}})()"
        web.evaluateJavascript(script) { if (it == "0" && !dead) told("readerFailed", emptyMap()) }
    }

    /** What the menu over a selection has besides the system's own, act to label (live documents step 2 spec §12.1); none: it is as it was. */
    fun menu(items: List<Pair<String, String>>) {
        web.items = items
    }

    /** The notes on the document and the words for them, as JSON for rapp.notes. */
    fun notes(notes: String, words: String) {
        notesState = notes to words
        if (given) giveNotes()
    }

    private fun giveNotes() {
        notesState?.let { (notes, words) -> run("rapp.notes(JSON.parse(" + jsString(notes) + "), JSON.parse(" + jsString(words) + "))") }
    }

    /** Goes to the note [key]; [done] gets whether it is on the page. */
    fun goTo(key: String, done: (Boolean) -> Unit) {
        if (!given || dead) return done(false)
        web.evaluateJavascript("rapp.goTo(" + jsString(key) + ")") { done(it == "true") }
    }

    /**
     * The section to edit, as the page says it (live documents step 3 spec §6.1; rapp.section); [whole]: the whole document.
     * [done] gets its JSON, or null when there is none, the page is not up or cannot say (an exception is a null too).
     */
    fun section(whole: Boolean, done: (String?) -> Unit) {
        if (!given || dead) return done(null)
        web.evaluateJavascript("rapp.section(" + whole + ")") { done(sectionOf(it)) }
    }

    /** The person tapped [act] in the menu: only now is the page asked what is selected. It cannot say so by itself. */
    private fun pick(act: String, done: () -> Unit) {
        if (!given || dead) return done()
        web.evaluateJavascript("rapp.picked()") {
            done()
            if (!dead) told("readerPicked", mapOf("act" to act, "picked" to (pickedOf(it) ?: "null")))
        }
    }

    /** The document goes in once the reader's script has run. */
    private fun give() {
        if (given) return
        given = true
        val base = Uri.fromFile(dir).toString().trimEnd('/') + "/"
        if (compare != null) {
            run("(function(){var c=JSON.parse(" + jsString(compare) + ");rapp.compare(c.parts,c.who,c.words,JSON.parse(" + jsString(theme) +
                ")," + jsString(base) + ")})()")
        } else {
            run("rapp.show(JSON.parse(" + jsString(doc) + "), " + jsString(base) + ", JSON.parse(" + jsString(theme) + "))")
        }
        besideState?.let { run("rapp.beside(JSON.parse(" + jsString(it) + "))") }
        giveNotes()
        panelWanted?.let { run("rapp.panel(" + jsString(it) + ")") }
        panelWanted = null
    }

    private fun run(script: String) {
        if (!dead) web.evaluateJavascript(script, null)
    }

    private inner class Client : WebViewClient() {
        /** A tapped link to the web or to a file of the directory goes to the app. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val url = request.url
            return when (val d = decide(PageKind.READER, url.toString(), url.scheme, url.path, request.isForMainFrame, request.hasGesture(), dir)) {
                Decision.Allow -> false
                Decision.Cancel, is Decision.Act -> true
                is Decision.Web -> true.also { told("pageUrl", mapOf("url" to d.url)) }
                is Decision.Open -> true.also { told("readerOpen", mapOf("rel" to d.rel)) }
            }
        }

        override fun onPageStarted(view: WebView, url: String?, favicon: android.graphics.Bitmap?) {
            given = false
        }

        override fun onPageFinished(view: WebView, url: String?) {
            if (url?.startsWith(READER_URL) == true) give()
        }

        /** Every file comes by here but for what the page uses of file:///android_asset, which is in the APK. */
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url
            if (readerMayLoad(url.scheme, url.path, dir)) return null
            return WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", emptyMap(), ByteArray(0).inputStream())
        }

        /** Without this the whole app ends with the page's process, and the hub with it. The app shows the document its way. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            dead = true
            release()
            gone()
            told("readerFailed", emptyMap())
            return true
        }
    }
}

/** [json], what the page says is selected, when it is no more than 48 KB. What is in it the app looks at (mobile_channel.dart). */
internal fun pickedOf(json: String?): String? =
    json?.takeIf { it.length <= MOST_PICKED && it.toByteArray().size <= MOST_PICKED }

private const val MOST_PICKED = 48 * 1024

/**
 * [json], what the page says of a section (evaluateJavascript's JSON of what rapp.section gave), when it is an object; null
 * for null, an exception or anything else. What is in it Dart looks at (android_channel.dart).
 */
internal fun sectionOf(json: String?): String? =
    json?.trim()?.takeIf { it.startsWith("{") && it.endsWith("}") }

/** The reader's web view: the menu over a selection has [items] too (act to label), and a tap on one goes to [chosen], not to the page. */
@SuppressLint("ViewConstructor")
internal class ReaderWeb(context: Context, private val chosen: (act: String, done: () -> Unit) -> Unit) : WebView(context) {
    var items = emptyList<Pair<String, String>>()

    override fun startActionMode(callback: ActionMode.Callback): ActionMode? = super.startActionMode(with(callback))

    override fun startActionMode(callback: ActionMode.Callback, type: Int): ActionMode? = super.startActionMode(with(callback), type)

    private fun with(callback: ActionMode.Callback) = if (items.isEmpty()) callback else Items(callback)

    /** [system]'s menu, and ours in it. The web view fills its own again and again. */
    private inner class Items(private val system: ActionMode.Callback) : ActionMode.Callback2() {
        private val own = items

        private fun add(menu: Menu) = addOwnItems(menu, own.map { it.second })

        override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean =
            system.onCreateActionMode(mode, menu).also { if (it) add(menu) }

        override fun onPrepareActionMode(mode: ActionMode, menu: Menu): Boolean {
            val changed = system.onPrepareActionMode(mode, menu)
            add(menu)
            return changed
        }

        override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
            val (act, _) = own.getOrNull(item.itemId - FIRST_OWN_ITEM) ?: return system.onActionItemClicked(mode, item)
            // The selection goes with the menu: first the page is asked.
            chosen(act) { mode.finish() }
            return true
        }

        override fun onDestroyActionMode(mode: ActionMode) = system.onDestroyActionMode(mode)

        override fun onGetContentRect(mode: ActionMode, view: View, outRect: android.graphics.Rect) {
            if (system is ActionMode.Callback2) system.onGetContentRect(mode, view, outRect) else super.onGetContentRect(mode, view, outRect)
        }
    }

}

/** Item ids that neither the system nor the web view has. */
internal const val FIRST_OWN_ITEM = 0x72617070

/**
 * Puts the app's items [labels] into [menu], once each, ahead of the system's (coloros-menu): the toolbar over a selection shows
 * the items that must be shown (SHOW_AS_ACTION_ALWAYS) first, and those in the order of the menu; the web view's copy, share, select
 * all and search are such items, from order 10 on (Chromium's DEFAULT_ITEMS). The app's had to wait for room, so on a narrow phone
 * they went behind the ⋮. Now they are such items too, with orders 0, 1, 2: the toolbar starts with them. Only the system's
 * assistant item (an address, a phone number) still goes before them: the toolbar puts it first, whatever it is.
 */
internal fun addOwnItems(menu: Menu, labels: List<String>) = labels.forEachIndexed { i, label ->
    if (menu.findItem(FIRST_OWN_ITEM + i) == null) {
        menu.add(Menu.NONE, FIRST_OWN_ITEM + i, i, label).setShowAsAction(MenuItem.SHOW_AS_ACTION_ALWAYS)
    }
}

/** What stands in for a reader that cannot be: the app has been told, and shows the document its own way. */
internal class NoReader(context: Context) : PlatformView {
    private val empty = View(context)
    override fun getView(): View = empty
    override fun dispose() {}
}

/** Makes the pages Flutter asks for (`rapp/reader`, `rapp/copy`, `rapp/web`), each with its own [make], which gets the creation arguments. */
internal class ReaderFactory(private val make: (Context, Map<*, *>) -> PlatformView) :
    PlatformViewFactory(StandardMessageCodec.INSTANCE) {
    override fun create(context: Context, viewId: Int, args: Any?): PlatformView = make(context, args as? Map<*, *> ?: emptyMap<Any, Any>())
}
