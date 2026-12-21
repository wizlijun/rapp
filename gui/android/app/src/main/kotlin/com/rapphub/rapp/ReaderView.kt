package com.rapphub.rapp

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Color
import android.net.Uri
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
 * [told]: a file of the directory (`readerOpen`) or an address, for a web page on top (`pageUrl`); and `readerFailed`. It
 * uses the default store ([DefaultWebData]). [gone] is called once it is disposed.
 */
internal class ReaderPane(
    context: Context,
    file: File,
    private var doc: String,
    private val theme: String,
    private val told: (String, Map<String, Any>) -> Unit,
    private val gone: () -> Unit,
) : PlatformView {
    private val dir = file.parentFile!!
    private val web = WebView(context)
    private val hold = undoneIfThrows(web::destroy) { DefaultWebData.hold() }

    /** The latest state of its card and outline, and whether the page has its document. */
    private var besideState: String? = null
    private var given = false

    /** A panel asked for before the page had its document: opened once it has. */
    private var panelWanted: String? = null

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

    /** The document goes in once the reader's script has run. */
    private fun give() {
        if (given) return
        given = true
        val base = Uri.fromFile(dir).toString().trimEnd('/') + "/"
        run("rapp.show(JSON.parse(" + jsString(doc) + "), " + jsString(base) + ", JSON.parse(" + jsString(theme) + "))")
        besideState?.let { run("rapp.beside(JSON.parse(" + jsString(it) + "))") }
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
