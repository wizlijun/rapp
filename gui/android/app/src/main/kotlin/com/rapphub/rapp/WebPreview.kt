package com.rapphub.rapp

import android.webkit.ConsoleMessage
import android.webkit.CookieManager
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.WebChromeClient
import android.webkit.WebStorage
import android.webkit.WebView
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

/**
 * The kinds of page (built-in browser spec §4.1, §16; project canvas spec §10): a web page got from another device, the app's
 * own reader, a page of the web, or the app's own canvas page.
 */
internal enum class PageKind { COPY, READER, WEB, CANVAS }

/** What becomes of a navigation. */
internal sealed interface Decision {
    data object Allow : Decision
    data object Cancel : Decision

    /** An address of the web, for the app to open as a web page on top. */
    data class Web(val url: String) : Decision

    /** Another file of the directory, for the app to open: its path from there, as in a URL. */
    data class Open(val rel: String) : Decision

    /** An action the person asked the canvas page for (`rapp-do:open`, `place`, `hold`), for the app, which reads [url]. */
    data class Act(val url: String) : Decision
}

/** The reader, as Flutter puts gui/assets/pages/reader in the APK. */
internal const val READER_DIR = "/android_asset/flutter_assets/assets/pages/reader/"
internal const val READER_URL = "file://" + READER_DIR + "index.html"

/** The canvas page, as Flutter puts gui/assets/pages/canvas in the APK. */
internal const val CANVAS_DIR = "/android_asset/flutter_assets/assets/pages/canvas/"
internal const val CANVAS_URL = "file://" + CANVAS_DIR + "index.html"

/**
 * `open`, `place` or `hold` when [url] is `rapp-do:open…`, `rapp-do:place…` or `rapp-do:hold…` (up to the `?`); null for
 * anything else (`holdx`, `Hold`). Only the word: Uri.getQueryParameter throws on such an opaque address, and Dart reads the
 * rest (CanvasDo.parse).
 */
internal fun canvasAction(url: String): String? {
    if (!url.startsWith("rapp-do:")) return null
    val word = url.removePrefix("rapp-do:").substringBefore('?')
    return word.takeIf { it == "open" || it == "place" || it == "hold" }
}

/** What the canvas page may load: its own files, by a path with no way out of its directory. Never the network. */
internal fun canvasMayLoad(scheme: String?, path: String?): Boolean = when (scheme) {
    "file" -> path != null && path.startsWith(CANVAS_DIR) &&
        path.removePrefix(CANVAS_DIR).split('/').none { it.isEmpty() || it == "." || it == ".." }
    "data", "blob" -> true
    else -> false
}

/** What the reader may show of its directory. */
private val pictures = setOf("png", "jpg", "jpeg", "gif", "webp", "bmp", "svg")

/**
 * What becomes of a navigation of a page of [kind] in [dir] to [url] ([scheme], decoded [path]). [gesture]: the person tapped
 * (hasGesture). [holding]: a press is going on in the canvas page that a `hold` may come from (CanvasPress.holding; only the
 * canvas reads it). The table of the built-in browser spec §4.4.
 */
internal fun decide(
    kind: PageKind, url: String, scheme: String?, path: String?, mainFrame: Boolean, gesture: Boolean, dir: File,
    holding: Boolean = false,
): Decision {
    val web = scheme == "https" || scheme == "http"
    return when (kind) {
        PageKind.COPY -> when {
            !mainFrame || !web -> if (allowed(scheme, path, dir)) Decision.Allow else Decision.Cancel
            // Not when a script goes there by itself.
            gesture -> Decision.Web(url)
            else -> Decision.Cancel
        }
        PageKind.READER -> when {
            !mainFrame -> Decision.Cancel
            web -> if (gesture) Decision.Web(url) else Decision.Cancel
            scheme == "file" && path == READER_DIR + "index.html" -> Decision.Allow
            scheme == "file" && gesture && path != null -> below(dir, path)?.let { Decision.Open(it) } ?: Decision.Cancel
            // rapp-do: among them: the page asks the app for nothing; the bar over it is the app's (reader-toolbar spec §4.3).
            else -> Decision.Cancel
        }
        // The page itself; `open` and `place` only right after a tap or a drag (project canvas spec §10); `hold` only while a
        // press is going on (round-table spec §13). Not even the web: the page has no link out.
        PageKind.CANVAS -> when {
            !mainFrame -> Decision.Cancel
            scheme == "file" && path == CANVAS_DIR + "index.html" -> Decision.Allow
            scheme == "rapp-do" && canvasAction(url) == "hold" -> if (holding) Decision.Act(url) else Decision.Cancel
            scheme == "rapp-do" && gesture && canvasAction(url) != null -> Decision.Act(url)
            else -> Decision.Cancel
        }
        // On the web anywhere, a script's way or not; a frame may also have its text from the page. Nothing of the device's
        // (file:), of the app's or of another app.
        PageKind.WEB -> when {
            web -> Decision.Allow
            !mainFrame && scheme in setOf("about", "data", "blob") -> Decision.Allow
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

/**
 * Empties the default store, which the pages of files use (and the web pages on a device without profiles); the web pages'
 * own store is [WebData]'s.
 */
internal fun forgetWebData() {
    CookieManager.getInstance().removeAllCookies(null)
    WebStorage.getInstance().deleteAllData()
}

/** No dialogs: a page could ask for ever. Microphone, camera and files it does not get either, unless this says so. */
internal open class QuietChrome : WebChromeClient() {
    /** Taken, or it goes to the system's log, with the page's path. */
    override fun onConsoleMessage(message: ConsoleMessage) = true

    private fun answer(f: () -> Unit) = true.also { f() }
    override fun onJsAlert(view: WebView?, url: String?, message: String?, result: JsResult) = answer(result::cancel)
    override fun onJsConfirm(view: WebView?, url: String?, message: String?, result: JsResult) = answer(result::cancel)
    override fun onJsPrompt(view: WebView?, url: String?, message: String?, value: String?, result: JsPromptResult) =
        answer(result::cancel)
    override fun onJsBeforeUnload(view: WebView?, url: String?, message: String?, result: JsResult) = answer(result::confirm)
}
