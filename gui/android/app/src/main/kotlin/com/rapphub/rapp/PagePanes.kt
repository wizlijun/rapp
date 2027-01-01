package com.rapphub.rapp

import android.annotation.SuppressLint
import android.app.Activity
import android.app.AlertDialog
import android.content.Context
import android.net.Uri
import android.net.http.SslError
import android.os.SystemClock
import android.view.View
import android.widget.EditText
import android.widget.FrameLayout
import android.webkit.GeolocationPermissions
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest
import android.webkit.RenderProcessGoneDetail
import android.webkit.SslErrorHandler
import android.webkit.WebResourceError
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebView
import android.webkit.WebViewClient
import androidx.webkit.ProfileStore
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import io.flutter.plugin.platform.PlatformView
import java.io.File
import java.net.URI

/** The web pages' own store (built-in browser spec §16 item 5): it keeps their logins, and no page of a file sees it. */
internal const val WEB_PROFILE = "rapp-web"

/**
 * The default store of web data, which the pages of files use (reader, copy page), and the web pages too on a device without
 * profiles. It is cleared when the first of them opens (what a run that was killed left) and when the last of them closes, not
 * when each closes: the others still use it (built-in browser spec §16 item 5). On the main thread only.
 */
internal object DefaultWebData {
    /** The pages that use it now. */
    var open = 0

    /** One that throws while clearing is not counted: its page is not made. */
    fun opened(clear: () -> Unit = ::forgetWebData) {
        if (open++ == 0) {
            try {
                clear()
            } catch (e: Exception) {
                open--
                throw e
            }
        }
    }

    fun closed(clear: () -> Unit) {
        if (open == 0) return
        if (--open == 0) clear()
    }

    /** A page's use of it ([opened]), given back by [Hold.release]. */
    fun hold(clear: () -> Unit = ::forgetWebData): Hold = Hold().also { opened(clear) }

    /** Given back once, however often its page ends (its process, then Flutter disposing it). */
    class Hold internal constructor() {
        private var held = true

        fun release(clear: () -> Unit) {
            if (!held) return
            held = false
            closed(clear)
        }
    }
}

/**
 * Makes the rest of a page with [make]; should that throw, [undo] gives back what was taken (its use of the default store, its
 * web view) before the exception goes on, so that a page that was never made holds nothing. What [undo] throws is dropped.
 */
internal inline fun <T> undoneIfThrows(undo: () -> Unit, make: () -> T): T = try {
    make()
} catch (e: Exception) {
    try {
        undo()
    } catch (_: Exception) {
    }
    throw e
}

/**
 * Whether a certificate error for [errorUrl] is that of the page itself rather than of something it uses: no page of the main
 * frame has come in since one started loading ([arriving]; a redirect to a bad https site is one), or it is the host of the
 * page loading now, [page].
 */
internal fun certIsThePages(errorUrl: String?, page: String?, arriving: Boolean): Boolean {
    if (arriving) return true
    val host = hostOf(errorUrl) ?: return false
    return host == hostOf(page)
}

private fun hostOf(url: String?): String? = try {
    url?.let { java.net.URI(it).host?.trimEnd('.')?.lowercase() }
} catch (e: Exception) {
    null
}

/**
 * What the person is told when the page itself could not be loaded (WebViewClient's error [code]), as a string
 * resource; null: nothing. ERROR_UNKNOWN is what a load that was stopped comes as (a download this page refused, which
 * says so itself).
 */
internal fun loadFailedWords(code: Int): Int? = if (code == WebViewClient.ERROR_UNKNOWN) null else R.string.web_load_failed

/** The web pages' store, for 全局设置's 清除网页数据. On the main thread only. */
internal object WebData {
    /** Whether the web pages have a store of their own that keeps their logins (a profile). */
    fun keepsLogin(): Boolean = try {
        WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE)
    } catch (e: Exception) { // no web view on this device, or it is being updated
        false
    }

    /**
     * Clears the web pages' store; false when nothing was cleared: without profiles the web pages use the default store,
     * which is cleared once no page is up, and not while one is.
     */
    fun clear(context: Context): Boolean {
        if (!keepsLogin()) {
            if (DefaultWebData.open > 0) return false
            forgetWebData()
            return true
        }
        clearProfile(context)
        // the round table's own store, which is not the web pages' but goes with a wipe too
        CharTableStore.clear()
        return true
    }

    @SuppressLint("RequiresFeature") // [keepsLogin] said yes
    private fun clearProfile(context: Context) {
        val profile = ProfileStore.getInstance().getOrCreateProfile(WEB_PROFILE)
        profile.cookieManager.removeAllCookies(null)
        profile.webStorage.deleteAllData()
        // The cache is the profile's, and only a web view of it clears it.
        WebView(context).apply {
            use(this)
            clearCache(true)
            destroy()
        }
    }

    /** Gives [web] the web pages' store; first of all, before anything else is asked of it. */
    @SuppressLint("RequiresFeature") // [keepsLogin] said yes
    fun use(web: WebView) {
        ProfileStore.getInstance().getOrCreateProfile(WEB_PROFILE)
        WebViewCompat.setProfile(web, WEB_PROFILE)
    }
}

/**
 * Where a page is (`webState`: url, canBack, canForward), said once for what changes together. A load that failed has no
 * address: the last one stays, and with none yet nothing is said.
 */
internal class PageState(private val told: (String, Map<String, Any>) -> Unit) {
    private var last: Map<String, Any>? = null

    fun changed(url: String?, canBack: Boolean, canForward: Boolean) {
        val now = url ?: last?.get("url") ?: return
        val state = mapOf("url" to now, "canBack" to canBack, "canForward" to canForward)
        if (state == last) return
        last = state
        told("webState", state)
    }
}

/**
 * What a copy page and a web page share: where the page is ([state]), its use of the default store ([hold], null when it has
 * a store of its own), and its end. A page whose process ended cannot be loaded again (Android's rule): the app is told
 * `pageFailed` and opens it its own way. [gone] and the store's release come once, whichever end comes first.
 */
private class PageLife(
    private val web: WebView,
    private val hold: DefaultWebData.Hold?,
    private val told: (String, Map<String, Any>) -> Unit,
    private val gone: () -> Unit,
) {
    val state = PageState(told)

    /** The page's process ended: the web view is not to be used any more, only destroyed. */
    var dead = false
        private set
    private var ended = false

    fun history(view: WebView, url: String?) = state.changed(url ?: view.url, view.canGoBack(), view.canGoForward())

    fun processGone(): Boolean {
        dead = true
        end()
        told("pageFailed", emptyMap())
        return true
    }

    fun dispose() {
        end()
        web.destroy()
    }

    /** The page was not made after all: its store given back and its web view destroyed, without [gone] (it was never kept). */
    fun abandon() {
        ended = true
        hold?.release { forgetWebData() }
        web.destroy()
    }

    private fun end() {
        if (ended) return
        ended = true
        hold?.release {
            if (!dead) web.clearCache(true)
            forgetWebData()
        }
        gone()
    }
}

private fun forbidden() = WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", emptyMap(), ByteArray(0).inputStream())

/**
 * A copy page (built-in browser spec §4.1, §16): the web page [file] (from [fileIn]), got from another device, as a view
 * inside Flutter, under the app's bar. It is not trusted: its scripts run, but it reads no file outside its own directory, and
 * nothing of the app is in its reach (no addJavascriptInterface). It uses the default store ([DefaultWebData]). It tells the
 * app [told]: `pageUrl` (url) for a tapped address, which the app opens as a web page on top, `webState`, `pageFailed`.
 * [gone] is called once it ends.
 */
internal class CopyPane(
    context: Context,
    file: File,
    private val told: (String, Map<String, Any>) -> Unit,
    gone: () -> Unit,
) : PlatformView {
    private val dir = file.parentFile!!
    private val web = WebView(context)
    private val life = undoneIfThrows(web::destroy) { PageLife(web, DefaultWebData.hold(), told, gone) }

    init {
        undoneIfThrows(life::abandon) { load(file) }
    }

    override fun getView(): View = web

    override fun dispose() = life.dispose()

    fun back() {
        if (!life.dead) web.goBack()
    }

    @SuppressLint("SetJavaScriptEnabled")
    @Suppress("DEPRECATION") // the two FromFileURLs: off by default, and it must stay so
    private fun load(file: File) {
        web.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = true // the page itself is one; [Client] refuses the others
            allowFileAccessFromFileURLs = false
            allowUniversalAccessFromFileURLs = false
            allowContentAccess = false
            // A page made for a wide screen is shown whole, and can be zoomed.
            useWideViewPort = true
            loadWithOverviewMode = true
            builtInZoomControls = true
            displayZoomControls = false
            // Media plays as the page asks, without a tap first (JetKVM's screen is a muted autoplay video).
            mediaPlaybackRequiresUserGesture = false
        }
        web.webViewClient = Client()
        web.webChromeClient = QuietChrome()
        web.loadUrl(Uri.fromFile(file).toString())
    }

    private inner class Client : WebViewClient() {
        private fun isWeb(url: Uri) = url.scheme == "https" || url.scheme == "http"

        /** A tapped link to the web goes to the app. Not asked for a POST, nor for what a page uses. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val url = request.url
            return when (val d = decide(PageKind.COPY, url.toString(), url.scheme, url.path, request.isForMainFrame, request.hasGesture(), dir)) {
                Decision.Allow -> false
                Decision.Cancel, is Decision.Open, is Decision.Act -> true
                is Decision.Web -> true.also { told("pageUrl", mapOf("url" to d.url)) }
            }
        }

        /**
         * Every file comes by here, on a thread of the web view's, but for what a page uses of file:///android_asset and
         * android_res, which the web view never asks about: those are in the APK, the same for everyone.
         */
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url
            if (allowed(url.scheme, url.path, dir) && !(request.isForMainFrame && isWeb(url))) return null
            return forbidden()
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) = life.history(view, url)

        /** Without this the whole app ends with the page's process, and the hub with it. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail) = life.processGone()
    }
}

/**
 * A page of the web (built-in browser spec §16): links go on in it, and it keeps its logins in a store of its own
 * ([WEB_PROFILE]), which no page of a file sees; a device without profiles gives it the default store, which keeps nothing
 * once the pages are closed. No file, no other app, no download; the microphone, the camera and where the person is are
 * refused. Its alerts, confirms and prompts are asked of the person ([PageDialogs]) in [window], the Activity up now. It tells
 * the app [told]: `webState`, `webTell` (text), `pageFailed`. [url]: http or https. [gone] is called once it ends.
 */
internal class WebPane(
    context: Context,
    url: String,
    private val told: (String, Map<String, Any>) -> Unit,
    gone: () -> Unit,
    window: () -> Activity?,
) : PlatformView {
    private val web = WebView(context)
    private val life: PageLife
    private val dialogs = PageDialogs(window)

    /** The address the page itself is loading now, to tell its certificate from that of something it uses. */
    @Volatile private var loading: String? = null

    /**
     * A load of the page itself has started (a request or redirect of the main frame) and no page has come in since
     * (onPageStarted, onPageCommitVisible): a certificate error now is the page's own. A part's afterwards is not.
     */
    @Volatile private var arriving = true

    /** Why the page's load failed has been said: once is enough. */
    @Volatile private var said = false

    init {
        var hold: DefaultWebData.Hold? = null
        life = undoneIfThrows({ hold?.release { forgetWebData() }; web.destroy() }) {
            val own = WebData.keepsLogin()
            if (own) WebData.use(web) else hold = DefaultWebData.hold()
            PageLife(web, hold, told, gone)
        }
        undoneIfThrows(life::abandon) { load(url) }
    }

    override fun getView(): View = web

    override fun dispose() {
        dialogs.close()
        life.dispose()
    }

    /** A dialog up in [activity], which is going, is answered as if cancelled and taken away. */
    fun closeDialogs(activity: Activity) = dialogs.close(activity)

    fun back() {
        if (!life.dead) web.goBack()
    }

    fun forward() {
        if (!life.dead) web.goForward()
    }

    @SuppressLint("SetJavaScriptEnabled")
    private fun load(url: String) {
        web.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            useWideViewPort = true
            loadWithOverviewMode = true
            builtInZoomControls = true
            displayZoomControls = false
            // Media plays as the page asks, without a tap first (JetKVM's screen is a muted autoplay video).
            mediaPlaybackRequiresUserGesture = false
        }
        web.webViewClient = Client()
        web.webChromeClient = WebChrome(dialogs)
        // Nothing is saved: the person is told to open it in the browser.
        web.setDownloadListener { _, _, _, _, _ -> tell("no_download", R.string.web_no_download) }
        web.loadUrl(url)
    }

    /** `webTell`: [code] stays the same in every language; text is in the app's language (AppLanguage). */
    private fun tell(code: String, id: Int) =
        told("webTell", mapOf("code" to code, "text" to AppLanguage.string(web.context, id)))

    private inner class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val url = request.url
            // No directory: none is read on the web.
            val allow = decide(PageKind.WEB, url.toString(), url.scheme, url.path, request.isForMainFrame, request.hasGesture(), File("/")) == Decision.Allow
            // A redirect of the page itself comes by here, not by shouldInterceptRequest.
            if (allow && request.isForMainFrame) starts(url.toString())
            return !allow
        }

        private fun starts(url: String) {
            loading = url
            arriving = true
            said = false
        }

        override fun onPageStarted(view: WebView, url: String?, favicon: android.graphics.Bitmap?) {
            arriving = false
            dialogs.newPage()
        }

        override fun onPageCommitVisible(view: WebView, url: String?) {
            arriving = false
        }

        /** What a page uses comes from the web or from the page itself; nothing of the device's or the app's. */
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url
            if (request.isForMainFrame) starts(url.toString())
            return if (url.scheme in setOf("https", "http", "data", "blob")) null else forbidden()
        }

        /** The system judges the certificate; a bad one is not opened. Said for the page itself; a part's is only left out. */
        override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
            handler.cancel()
            if (said || !certIsThePages(error.url, loading, arriving)) return
            said = true
            tell("bad_cert", R.string.web_bad_cert)
        }

        /** The page itself could not be loaded (offline, no such site, refused): said; a part's failure is only left out. */
        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (!request.isForMainFrame || said) return
            val words = loadFailedWords(error.errorCode) ?: return
            said = true
            tell("load_failed", words)
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) = life.history(view, url)

        /** Without this the whole app ends with the page's process, and the hub with it. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail) = life.processGone()
    }
}

/** [QuietChrome] but for its dialogs, which [dialogs] asks of the person; and no microphone, camera or place either. */
private class WebChrome(private val dialogs: PageDialogs) : QuietChrome() {
    override fun onPermissionRequest(request: PermissionRequest) = request.deny()

    override fun onGeolocationPermissionsShowPrompt(origin: String?, callback: GeolocationPermissions.Callback) =
        callback.invoke(origin, false, false)

    override fun onJsAlert(view: WebView?, url: String?, message: String?, result: JsResult) =
        dialogs.ask(PageDialogs.Ask.ALERT, view, url, message, null, result)

    override fun onJsConfirm(view: WebView?, url: String?, message: String?, result: JsResult) =
        dialogs.ask(PageDialogs.Ask.CONFIRM, view, url, message, null, result)

    override fun onJsPrompt(view: WebView?, url: String?, message: String?, value: String?, result: JsPromptResult) =
        dialogs.ask(PageDialogs.Ask.PROMPT, view, url, message, value, result)
}

/**
 * A web page's alert, confirm and prompt, asked of the person over it (the owner's JetKVM asks to confirm a restart), titled
 * with the host of the page, in the app's language. A page whose view is not in a window, with no Activity up ([window]),
 * or one that asks again right after each answer ([DialogGate]) gets the old answers at once (nothing, no, none): it could
 * otherwise ask for ever. Each [JsResult] is answered once. On the main thread only.
 */
internal class PageDialogs(private val window: () -> Activity?, private val now: () -> Long = SystemClock::uptimeMillis) {
    enum class Ask { ALERT, CONFIRM, PROMPT }

    /** The dialog up, the Activity it is in, and what answers it: true for 好, false for 取消 or nothing chosen. */
    private class Open(val dialog: AlertDialog, val activity: Activity, val finish: (Boolean) -> Unit)

    private var open: Open? = null
    private var gate = DialogGate()

    /** Always true: the page's question is taken, and answered here or by the person. */
    fun ask(ask: Ask, view: WebView?, url: String?, message: String?, value: String?, result: JsResult): Boolean {
        val once = DialogAnswer({ text -> if (result is JsPromptResult) result.confirm(text) else result.confirm() }, result::cancel)
        val activity = window()
        // One at a time: a second, from another frame say, is not stacked on the first.
        if (view == null || !view.isAttachedToWindow || activity == null || activity.isFinishing || activity.isDestroyed ||
            open != null || !gate.mayAsk(now())
        ) {
            once.no()
            return true
        }
        val words = AppLanguage.context(view.context)
        val field = if (ask == Ask.PROMPT) EditText(activity).apply {
            setText(value ?: "")
            setSingleLine()
            setSelection(text.length)
        } else null
        lateinit var dialog: AlertDialog
        var finished = false
        val finish = { yes: Boolean ->
            if (!finished) {
                finished = true
                // Cleared first: the page may ask again as soon as it hears.
                if (open?.dialog === dialog) open = null
                gate.answered(now())
                if (yes) once.yes(field?.text?.toString() ?: "") else once.no()
            }
        }
        val builder = AlertDialog.Builder(activity, android.R.style.Theme_DeviceDefault_Dialog_Alert)
            .setTitle(dialogTitle(url))
            .setMessage(message ?: "")
            .setPositiveButton(words.getString(R.string.web_dialog_ok)) { _, _ -> finish(true) }
            .setOnDismissListener { finish(false) }
        if (ask != Ask.ALERT) builder.setNegativeButton(words.getString(R.string.web_dialog_cancel)) { _, _ -> finish(false) }
        if (field != null) {
            val pad = (20 * activity.resources.displayMetrics.density).toInt()
            builder.setView(FrameLayout(activity).apply { setPadding(pad, pad / 2, pad, 0); addView(field) })
        }
        dialog = builder.create()
        open = Open(dialog, activity, finish)
        try {
            dialog.show()
        } catch (e: RuntimeException) { // the window is going (a bad token)
            finish(false)
        }
        return true
    }

    /** A dialog up (in [activity] only, when one is named) is answered as if cancelled and taken away. */
    fun close(activity: Activity? = null) {
        val o = open ?: return
        if (activity != null && o.activity !== activity) return
        o.finish(false)
        try {
            o.dialog.dismiss()
        } catch (e: RuntimeException) { // its window is gone already
        }
    }

    /** Another page is in the view now: it may ask as any page may. */
    fun newPage() {
        gate = DialogGate()
    }
}

/** A dialog's answer, given once and only once: [onYes] (what a prompt's field has) or [onNo]. */
internal class DialogAnswer(private val onYes: (String) -> Unit, private val onNo: () -> Unit) {
    private var done = false

    fun yes(text: String) {
        if (done) return
        done = true
        onYes(text)
    }

    fun no() {
        if (done) return
        done = true
        onNo()
    }
}

/**
 * When a page has asked too often: once [LIMIT] dialogs in a row each come within [QUICK_MS] of the last answer, the page's
 * dialogs are answered at once from then on, until another page comes. One that comes later breaks the row.
 */
internal class DialogGate {
    private var last: Long? = null
    private var inARow = 0
    private var quiet = false

    fun mayAsk(now: Long): Boolean {
        if (quiet) return false
        inARow = if (last?.let { now - it < QUICK_MS } == true) inARow + 1 else 0
        if (inARow >= LIMIT) quiet = true
        return !quiet
    }

    fun answered(now: Long) {
        last = now
    }

    companion object {
        const val QUICK_MS = 1000L
        const val LIMIT = 4
    }
}

/** What a dialog of the page at [url] is titled: its host, with its port when it says one (localhost:28007); null: none. */
internal fun dialogTitle(url: String?): String? {
    val uri = try {
        URI(url ?: return null)
    } catch (e: Exception) {
        return null
    }
    val host = uri.host?.takeIf { it.isNotEmpty() } ?: return null
    return if (uri.port > 0) "$host:${uri.port}" else host
}
