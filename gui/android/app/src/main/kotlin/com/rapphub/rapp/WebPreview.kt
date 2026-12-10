package com.rapphub.rapp

import android.annotation.SuppressLint
import android.app.Activity
import android.app.Dialog
import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import android.os.Bundle
import android.text.TextUtils
import android.view.Gravity
import android.view.ViewGroup.LayoutParams.MATCH_PARENT
import android.view.ViewGroup.LayoutParams.WRAP_CONTENT
import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebChromeClient
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebStorage
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.Button
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import java.io.File
import java.io.IOException
import java.net.URLEncoder

/** [path] with its links resolved, when it is a file in or below [dir]. */
internal fun fileIn(dir: File, path: String): File? = try {
    File(path).canonicalFile.takeIf { it.path.startsWith(dir.canonicalPath + File.separator) && it.isFile }
} catch (e: IOException) {
    null
}

/**
 * Whether a page in the directory [dir] may load the URL with this [scheme] and (decoded) [path]: a file in or below it, links
 * resolved, or what comes from the network or from the page itself.
 */
internal fun allowed(scheme: String?, path: String?, dir: File): Boolean = when (scheme) {
    "file" -> path != null && fileIn(dir, path) != null
    "https", "http", "data", "blob" -> true
    else -> false
}

/** The two kinds of page (built-in browser spec §4.1): a web page got from another device, or the app's own reader. */
internal enum class PageKind { COPY, READER }

/** What becomes of a navigation. */
internal sealed interface Decision {
    data object Allow : Decision
    data object Cancel : Decision

    /** To a browser. */
    data class Browser(val url: String) : Decision

    /** Another file of the directory, for the app to open: its path from there, as in a URL. */
    data class Open(val rel: String) : Decision
}

/** The reader, as Flutter puts gui/assets/pages/reader in the APK. */
internal const val READER_DIR = "/android_asset/flutter_assets/assets/pages/reader/"
internal const val READER_URL = "file://" + READER_DIR + "index.html"

/** What the reader may show of its directory. */
private val pictures = setOf("png", "jpg", "jpeg", "gif", "webp", "bmp", "svg")

/**
 * What becomes of a navigation of a page of [kind] in [dir] to [url] ([scheme], decoded [path]). [gesture]: the person tapped
 * (hasGesture). The table of the built-in browser spec §4.4.
 */
internal fun decide(kind: PageKind, url: String, scheme: String?, path: String?, mainFrame: Boolean, gesture: Boolean, dir: File): Decision {
    val web = scheme == "https" || scheme == "http"
    return when (kind) {
        PageKind.COPY -> when {
            !mainFrame || !web -> if (allowed(scheme, path, dir)) Decision.Allow else Decision.Cancel
            // Not when a script goes there by itself.
            gesture -> Decision.Browser(url)
            else -> Decision.Cancel
        }
        PageKind.READER -> when {
            !mainFrame -> Decision.Cancel
            web -> if (gesture) Decision.Browser(url) else Decision.Cancel
            scheme == "file" && path == READER_DIR + "index.html" -> Decision.Allow
            scheme == "file" && gesture && path != null -> below(dir, path)?.let { Decision.Open(it) } ?: Decision.Cancel
            // rapp-do: among them: the page asks the app for nothing; the bar over it is the app's (reader-toolbar spec §4.3).
            else -> Decision.Cancel
        }
    }
}

/** The way from [dir] down to [path], by its text, each name escaped as in a URL; null: it is not below. */
private fun below(dir: File, path: String): String? {
    val top = dir.path.trimEnd('/') + "/"
    if (!path.startsWith(top)) return null
    val parts = path.removePrefix(top).split('/')
    if (parts.any { it.isEmpty() || it == "." || it == ".." }) return null
    return parts.joinToString("/") { URLEncoder.encode(it, "UTF-8").replace("+", "%20") }
}

/** What the reader in [dir] may load: the pictures of its directory, and its own files. Never the network. */
internal fun readerMayLoad(scheme: String?, path: String?, dir: File): Boolean = when (scheme) {
    "file" -> path != null && (path.startsWith(READER_DIR) && !path.contains("/../") ||
        path.substringAfterLast('.', "").lowercase() in pictures && fileIn(dir, path) != null)
    "data", "blob" -> true
    else -> false
}

private val lineEnds = setOf(Char(0x2028), Char(0x2029))

/** [s] as a JavaScript string literal, to be put into a script whole. */
internal fun jsString(s: String): String = buildString {
    append('"')
    for (c in s) {
        when {
            c == '"' -> append("\\\"")
            c == '\\' -> append("\\\\")
            c == '<' || c.code < 0x20 || c.code == 0x7f || c in lineEnds -> append("\\u%04x".format(c.code))
            else -> append(c)
        }
    }
    append('"')
}

/** No other web view is in this app: all there is came from such pages. */
internal fun forgetWebData() {
    CookieManager.getInstance().removeAllCookies(null)
    WebStorage.getInstance().deleteAllData()
}

/** No dialogs: a page could ask for ever. Microphone, camera and files it does not get either, unless this says so. */
internal object QuietChrome : WebChromeClient() {
    /** Taken, or it goes to the system's log, with the page's path. */
    override fun onConsoleMessage(message: ConsoleMessage) = true

    private fun answer(f: () -> Unit) = true.also { f() }
    override fun onJsAlert(view: WebView?, url: String?, message: String?, result: JsResult) = answer(result::cancel)
    override fun onJsConfirm(view: WebView?, url: String?, message: String?, result: JsResult) = answer(result::cancel)
    override fun onJsPrompt(view: WebView?, url: String?, message: String?, value: String?, result: JsPromptResult) =
        answer(result::cancel)
    override fun onJsBeforeUnload(view: WebView?, url: String?, message: String?, result: JsResult) = answer(result::confirm)
}

/**
 * The web page [file] (from [fileIn]), got from another device, over the whole window of [activity]: a Dialog, so the app does
 * not go to the background. It turns with the Activity, which handles its configuration itself (configChanges). The page is not
 * trusted: its scripts run, but it reads no file outside its own directory, leaves nothing behind, and nothing of the app is in
 * its reach (no addJavascriptInterface). [note] stands under the bar. [leave] starts another app's screen. The reader, the
 * other kind of page, is [ReaderPane], a view inside Flutter (reader-toolbar spec §4.3).
 */
internal class WebPreview(
    val activity: Activity,
    private val file: File,
    private val note: String?,
    private val leave: (Intent) -> Unit,
) : Dialog(activity, android.R.style.Theme_DeviceDefault_NoActionBar) {
    private val dir = file.parentFile!!
    private val web = WebView(activity)
    private val kind = PageKind.COPY

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        val bar = LinearLayout(context).apply {
            gravity = Gravity.CENTER_VERTICAL
            addView(button("完成") { dismiss() })
            addView(
                TextView(context).apply {
                    text = file.name
                    gravity = Gravity.CENTER
                    isSingleLine = true
                    ellipsize = TextUtils.TruncateAt.MIDDLE
                },
                LinearLayout.LayoutParams(0, WRAP_CONTENT, 1f),
            )
            addView(button("分享") { go(Files.shareIntent(context, file)) })
        }
        val all = LinearLayout(context).apply {
            orientation = LinearLayout.VERTICAL
            addView(bar, LinearLayout.LayoutParams(MATCH_PARENT, WRAP_CONTENT))
            if (note != null) {
                addView(TextView(context).apply {
                    val dp = resources.displayMetrics.density
                    text = note
                    setPadding((16 * dp).toInt(), 0, (16 * dp).toInt(), (8 * dp).toInt())
                })
            }
            addView(web, LinearLayout.LayoutParams(MATCH_PARENT, 0, 1f))
        }
        WindowCompat.setDecorFitsSystemWindows(window!!, false)
        ViewCompat.setOnApplyWindowInsetsListener(all) { v, insets ->
            val i = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime(),
            )
            v.setPadding(i.left, i.top, i.right, i.bottom)
            WindowInsetsCompat.CONSUMED
        }
        setContentView(all)
        window!!.setLayout(MATCH_PARENT, MATCH_PARENT)
        load()
    }

    private fun button(label: String, tapped: () -> Unit) = Button(context, null, android.R.attr.borderlessButtonStyle).apply {
        text = label
        minHeight = (56 * resources.displayMetrics.density).toInt() // phoneTap
        setOnClickListener { tapped() }
    }

    @SuppressLint("SetJavaScriptEnabled")
    @Suppress("DEPRECATION") // the two FromFileURLs: off by default, and it must stay so
    private fun load() {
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
        }
        web.webViewClient = Client()
        web.webChromeClient = QuietChrome
        forgetWebData() // what a run that was killed left
        web.loadUrl(Uri.fromFile(file).toString())
        web.requestFocus()
    }

    @Deprecated("Deprecated in Java")
    override fun onBackPressed() {
        if (web.canGoBack()) web.goBack() else dismiss()
    }

    /** It is closed. */
    override fun onStop() {
        super.onStop()
        web.clearCache(true)
        web.destroy()
        forgetWebData()
    }

    private fun go(intent: Intent) {
        try {
            leave(intent)
        } catch (_: ActivityNotFoundException) { // the share sheet is always there
            Toast.makeText(context, "没有能打开网址的应用", Toast.LENGTH_SHORT).show()
        }
    }

    private inner class Client : WebViewClient() {
        private fun isWeb(url: Uri) = url.scheme == "https" || url.scheme == "http"

        /** A tapped link to the web goes to the browser. Not asked for a POST, nor for what a page uses. */
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val url = request.url
            return when (val d = decide(kind, url.toString(), url.scheme, url.path, request.isForMainFrame, request.hasGesture(), dir)) {
                Decision.Allow -> false
                Decision.Cancel -> true
                is Decision.Browser -> true.also {
                    go(Intent(Intent.ACTION_VIEW, Uri.parse(d.url)).addCategory(Intent.CATEGORY_BROWSABLE))
                }
                is Decision.Open -> true
            }
        }

        /**
         * Every file comes by here, on a thread of the web view's, but for what a page uses of file:///android_asset and
         * android_res, which the web view never asks about: those are in the APK, the same for everyone.
         */
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url
            if (allowed(url.scheme, url.path, dir) && !(request.isForMainFrame && isWeb(url))) return null
            return WebResourceResponse("text/plain", "utf-8", 403, "Forbidden", emptyMap(), ByteArray(0).inputStream())
        }

        /** Without this the whole app ends with the page's process, and the hub with it. */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            dismiss()
            return true
        }
    }
}
