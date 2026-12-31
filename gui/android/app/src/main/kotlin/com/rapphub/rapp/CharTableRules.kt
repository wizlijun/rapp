package com.rapphub.rapp

import java.io.File
import java.net.URI
import java.net.URISyntaxException

// The rules of the character table on Android (android-parity; CharTable.kt is the web view): what CharTable.swift's
// CharTableFiles, CharTableDecide, CharTableRt, CharTableTv and CharTableShell decide, the same way, with nothing of Android in
// them so that they are tested on the JVM. The one difference: a web view here cannot have a scheme of its own (fetch refuses
// one), so the page lives at [CharTablePage.ORIGIN], a made-up http address that CharTable.kt answers itself, and a script
// ([CharTableShim]) put into the page turns the bundle's `rapp-chars://table/` into it and gives the page
// `window.webkit.messageHandlers.rt`, as a WKWebView does. The bundle is the same as iOS's, unchanged.

/** Where the page is, and what of it may be had (CharTable.swift's CharTableFiles). */
internal object CharTablePage {
    /** The page's own origin: never on the network (`.invalid` never resolves; every request to it is answered here). */
    const val HOST = "table.rapp-chars.invalid"
    const val ORIGIN = "http://$HOST"

    /** What the bundle calls the same place (rapp-roundtable's iOS bundle fetches its pictures from it). */
    const val IOS_BASE = "rapp-chars://table/"

    /** Flutter's copy of gui/assets/pages/char-table in the APK, as AssetManager opens it. */
    const val ASSETS = "flutter_assets/assets/pages/char-table/"

    private val bundleFiles = setOf("index.html", "probe.html", "theme/outfits.json")
    private val bundleFolders = listOf("assets/", "p2l/", "probe/", "default/")
    private val themePicture = Regex("theme/[a-z0-9-]{1,32}\\.(png|webp)")
    private val tvName = Regex("[0-9a-f]{32}\\.(png|jpg|jpeg|webp|gif|heic|bmp|mp4|mov|m4v)")
    private val onboardDevice = Regex("[A-Za-z0-9_-]{1,64}")
    private val onboardName = Regex("[cv][1-9]-[0-9a-f]{12}\\.(png|jpg|webp|wav)")
    private val routed = Regex("files/([A-Za-z0-9_-]+\\.[A-Za-z0-9]+)")
    private val lang = Regex("[A-Za-z]{2,3}([-_][A-Za-z0-9]{1,8})?")

    fun isThemePicture(path: String) = themePicture.matches(path)

    fun isTvName(name: String) = tvName.matches(name)

    /**
     * A candidate of a Host's onboarding Dart put in the cache (onboard.dart): `onboard/<device>/<c|v><n>-<12 hex>.<kind>`, a
     * picture or a recording (rt-ios-onboard). The device as a folder's name: letters, digits, `_` and `-`.
     */
    fun isOnboard(device: String, name: String) = onboardDevice.matches(device) && onboardName.matches(name)

    /** The page, in [lang] (letters, and a region after a `-` or `_`; anything else is `en`). */
    fun page(lang: String): String = "$ORIGIN/index.html?lang=" + (if (this.lang.matches(lang)) lang else "en")

    /** The probe page with [query] (debug builds; spec §9.3). A query that makes no address is left out. */
    fun probe(query: String): String {
        val bare = "$ORIGIN/probe.html"
        if (query.isEmpty()) return bare
        return parse("$bare?$query")?.let { "$bare?$query" } ?: bare
    }

    /** [url] read as an address; null for one that is not. */
    fun parse(url: String): URI? = try {
        URI(url)
    } catch (e: URISyntaxException) {
        null
    }

    /**
     * The path [url] means here, as its parts: null for another scheme, host or port, an empty part (a `//`), `.` or `..`
     * (also when it came as `%2e%2e`: [URI.getPath] has the escapes undone).
     */
    fun parts(url: String): List<String>? {
        val u = parse(url) ?: return null
        if (u.scheme?.lowercase() != "http" || u.host?.lowercase() != HOST || (u.port != -1 && u.port != 80)) return null
        val path = u.path ?: return null
        if (!path.startsWith("/")) return null
        val parts = path.substring(1).split('/')
        if (parts.isEmpty() || parts.any { it.isEmpty() || it == "." || it == ".." }) return null
        return parts
    }

    /**
     * Whether [url] is the page itself, which alone the main frame may go to: index.html with no query or only `lang`, or
     * ([debug] builds only) the probe page with any query; with a #fragment or not.
     */
    fun isPage(url: String, debug: Boolean): Boolean {
        val parts = parts(url) ?: return false
        if (parts.size != 1) return false
        return when (parts[0]) {
            "probe.html" -> debug
            "index.html" -> {
                val q = parse(url)?.rawQuery ?: return true
                val items = q.split('&')
                items.size == 1 && items[0].substringBefore('=') == "lang"
            }
            else -> false
        }
    }

    /** Whether [url] is the table's own page (not the probe page): only it may use the bridge. */
    fun isTable(url: String?): Boolean = url != null && isPage(url, debug = false)

    /** The type of [name], by its extension. */
    fun type(name: String): String = when (name.substringAfterLast('.', "").lowercase()) {
        "html" -> "text/html"
        "js", "mjs" -> "text/javascript"
        "css" -> "text/css"
        "json" -> "application/json"
        "wasm" -> "application/wasm"
        "png" -> "image/png"
        "webp" -> "image/webp"
        "jpg", "jpeg" -> "image/jpeg"
        "gif" -> "image/gif"
        "heic" -> "image/heic"
        "bmp" -> "image/bmp"
        "mp4", "m4v" -> "video/mp4"
        "mov" -> "video/quicktime"
        "wav" -> "audio/wav"
        else -> "application/octet-stream"
    }

    /** Whether [name]'s type is text (given with `charset=utf-8`). */
    fun isText(name: String) = type(name).startsWith("text/")

    /**
     * The bytes [header] (`bytes=a-b`, `bytes=a-`, `bytes=-n`) asks of a file of [size]: the first and the last; null for one
     * that cannot be had (416). One range only.
     */
    fun range(header: String, size: Long): LongRange? {
        val m = Regex("bytes=(\\d*)-(\\d*)").matchEntire(header.trim()) ?: return null
        if (size <= 0) return null
        val a = m.groupValues[1].toLongOrNull()
        val b = m.groupValues[2].toLongOrNull()
        return when {
            a != null && b != null && a <= b && a < size -> a..minOf(b, size - 1)
            a != null && b == null && a < size -> a..(size - 1)
            a == null && b != null && b > 0 -> maxOf(0, size - b)..(size - 1)
            else -> null
        }
    }

    /** Where what a request asks for is. */
    sealed interface Source {
        /** In the APK: the bundle's file at [rel] (under [ASSETS]). */
        data class Bundle(val rel: String) : Source

        /** A file Dart put in the cache. [tv]: the TV's (served in ranges). */
        data class Cached(val file: File, val tv: Boolean = false) : Source
    }

    /**
     * What [url] means, or null (404): the page's own files from the bundle ([inBundle]: whether it has one), `packs/index.json`
     * and the packs' pictures from [cache], the theme from the cache or the bundle, the TV's file from the cache's `tv/`, the
     * candidates of an onboarding from its `onboard/`, and nothing else. [cache]: `<files>/rapp/char-table`, where Dart writes
     * `page-index.json`, `routes.json`, `files/`, `tv/`, `onboard/`.
     */
    fun source(url: String, cache: File?, inBundle: (String) -> Boolean): Source? {
        val parts = parts(url) ?: return null
        val path = parts.joinToString("/")
        if (path == "packs/index.json") return cache?.let { fileIn(it, File(it, "page-index.json").path) }?.let { Source.Cached(it) }
        if (parts.size == 2 && parts[0] == "tv") {
            if (!isTvName(parts[1])) return null
            val dir = cache?.let { File(it, "tv") } ?: return null
            return fileIn(dir, File(dir, parts[1]).path)?.let { Source.Cached(it, tv = true) }
        }
        if (parts.size == 3 && parts[0] == "onboard") {
            if (!isOnboard(parts[1], parts[2])) return null
            val dir = cache?.let { File(File(it, "onboard"), parts[1]) } ?: return null
            return fileIn(dir, File(dir, parts[2]).path)?.let { Source.Cached(it) }
        }
        if (parts[0] == "packs") return routedFile(path, cache, routes(cache))?.let { Source.Cached(it) }
        if (path == "theme/theme.json" || isThemePicture(path)) return theme(path, cache, inBundle)
        if (path !in bundleFiles && bundleFolders.none { path.startsWith(it) }) return null
        return if (inBundle(path)) Source.Bundle(path) else null
    }

    /**
     * A file of the theme, all of it from one place (data spec §1, §6): the owner's when the cache has both its backdrop and
     * its foreground, else the bundle's. A picture the owner's has not is not there, never the bundle's; its config is the
     * bundle's only when it came with none (a computer's export).
     */
    private fun theme(path: String, cache: File?, inBundle: (String) -> Boolean): Source? {
        val routes = routes(cache)
        val own = listOf("webp", "png").any { ext ->
            listOf("table-bg", "table-fg").all { routedFile("theme/$it.$ext", cache, routes) != null }
        }
        if (own) routedFile(path, cache, routes)?.let { return Source.Cached(it) }
        if (own && path != "theme/theme.json") return null
        return if (inBundle(path)) Source.Bundle(path) else null
    }

    /** routes.json; empty when there is none. */
    private fun routes(cache: File?): Map<*, *> {
        val text = try {
            cache?.let { File(it, "routes.json").readText() }
        } catch (e: Exception) {
            null
        } ?: return emptyMap<Any, Any>()
        return CharTableJson.parseOrNull(text) as? Map<*, *> ?: emptyMap<Any, Any>()
    }

    /** A picture by [routes]: only to a file right in `<cache>/files/` that stays there once links are resolved. */
    private fun routedFile(path: String, cache: File?, routes: Map<*, *>): File? {
        cache ?: return null
        val to = routes[path] as? String ?: return null
        val name = routed.matchEntire(to)?.groupValues?.get(1) ?: return null
        val dir = File(cache, "files")
        return fileIn(dir, File(dir, name).path)
    }
}

/** What becomes of a navigation of the table's web view (CharTable.swift's CharTableDecide). */
internal sealed interface CharTableNav {
    data object Allow : CharTableNav
    data object Cancel : CharTableNav

    /** `rapp-do:open…` right after a tap: for Dart, which reads [url]. */
    data class Act(val url: String) : CharTableNav
}

internal object CharTableDecide {
    /**
     * Where the character table's navigations may go (spec §6.3): the page itself; `rapp-do:open` right after a tap
     * ([tapped]); an inner frame (the TV showing a page) only to the origin the TV plays from now ([tv]); nothing else.
     */
    fun decide(url: String, mainFrame: Boolean, tapped: Boolean, tv: String?, debug: Boolean): CharTableNav {
        if (!mainFrame) return if (tv != null && CharTableTv.origin(url) == tv) CharTableNav.Allow else CharTableNav.Cancel
        if (CharTablePage.isPage(url, debug)) return CharTableNav.Allow
        return if (canvasAction(url) == "open" && tapped) CharTableNav.Act(url) else CharTableNav.Cancel
    }

    /**
     * Whether a request of the page may go out to the network: only to the origin the TV plays from now ([tv]). The page's
     * own address is answered here and never asked of this.
     */
    fun mayFetch(url: String, tv: String?): Boolean = tv != null && CharTableTv.origin(url) == tv
}

/** The TV's way out (CharTable.swift's CharTableTv): the origin of what it plays now, as Dart says it, and only that. */
internal object CharTableTv {
    /** [url]'s origin as Dart's `Uri.origin` writes it: `scheme://host`, and `:port` when it is not the scheme's own. */
    fun origin(url: String): String? {
        val u = CharTablePage.parse(url) ?: return null
        val scheme = u.scheme?.lowercase() ?: return null
        if (scheme != "http" && scheme != "https") return null
        val host = u.host?.lowercase()?.takeIf { it.isNotEmpty() } ?: return null
        val port = u.port
        return if (port != -1 && port != (if (scheme == "https") 443 else 80)) "$scheme://$host:$port" else "$scheme://$host"
    }

    /** [s] if it is an origin [origin] would give (and not the page's own), else null. */
    fun checked(s: String?): String? {
        if (s == null || s.length > 300 || s.endsWith("/")) return null
        if (origin("$s/") != s || s == CharTablePage.ORIGIN) return null
        return s
    }
}

/**
 * The page's `rt` bridge (rt-ios-parity §2; CharTable.swift's CharTableRt, the same checks): what the page sends is checked
 * here; Dart does the op (gui/lib/char_table/bridge.dart) and its answer is the reply.
 */
internal object CharTableRt {
    val ops = listOf("log", "say", "stop", "view", "voice", "tv", "speak", "onboard")
    const val LIMIT_MAX = 50

    /** The most characters of the owner's words for an onboarding (`rapp host onboard … --note`, `--words`). */
    const val NOTE_MAX = 500

    /** The most characters a line to say may have (rapp speak R3.2). */
    const val SPEAK_MAX = 2000

    sealed interface Checked {
        data class Ok(val op: String, val args: Map<String, Any?>) : Checked
        data class Refused(val why: String) : Checked
    }

    private val tokenRe = Regex("[A-Za-z0-9-]{1,64}")
    private val traceRe = Regex("[A-Za-z0-9-]{1,32}")
    private val deviceRe = Regex("[A-Za-z0-9._:-]{1,64}")
    private val drive = Regex("^(\\\\\\\\\\?\\\\)?[A-Za-z]:[\\\\/]")
    private val schemeRe = Regex("^[A-Za-z][A-Za-z0-9+.\\-]*:")

    /** A token of a line the page says. */
    fun token(v: Any?): String? = (v as? String)?.takeIf { tokenRe.matches(it) }

    /** A device id as the hub has them. */
    fun device(v: Any?): String? = (v as? String)?.takeIf { deviceRe.matches(it) }

    private fun controls(s: String) = s.any { it.code < 0x20 || it.code == 0x7f }

    /** Characters as Swift counts them (one each, whatever the UTF-16): what the limits are in. */
    private fun count(s: String) = s.codePointCount(0, s.length)

    /** Which half of an onboarding: `face` or `voice`. */
    fun half(v: Any?): String? = (v as? String)?.takeIf { it == "face" || it == "voice" }

    /** The owner's words for an onboarding: a string of at most [NOTE_MAX] characters. */
    fun note(v: Any?): String? = (v as? String)?.takeIf { count(it) <= NOTE_MAX }

    /** A channel's name, as `rapp tv` takes them: 1 to 20 characters, no control character. */
    fun channel(v: Any?): String? {
        val s = v as? String ?: return null
        return s.takeIf { it.isNotEmpty() && count(it) <= 20 && !controls(it) }
    }

    /**
     * A web address (http, https) or a path as a Host wrote it, of its device: `/…`, `~/…`, `C:\…` (also with `\\?\`), or
     * relative to where the Host works. Not a share (`//x`, `\\x`), nothing that reads as a flag, nothing with another scheme.
     */
    fun isTarget(s: String): Boolean {
        if (s.isEmpty() || count(s) > 4096 || s.trim() != s || controls(s)) return false
        if (s.startsWith("http://") || s.startsWith("https://")) {
            if (s.contains(' ')) return false
            return !CharTablePage.parse(s)?.host.isNullOrEmpty()
        }
        if (drive.containsMatchIn(s)) return true
        if (schemeRe.containsMatchIn(s) || s.startsWith("//") || s.startsWith("\\\\") || s.startsWith("-")) return false
        return true
    }

    /** Whether a path [isTarget] takes is relative: it means a file only on the device of the Host that wrote it. */
    fun isRelative(s: String): Boolean =
        !(s.startsWith("/") || s.startsWith("~/") || s.startsWith("~\\") || drive.containsMatchIn(s))

    /** A file a Host handed over, by its address: `rapp://<device id>/<session>/<path>`, as the service writes it. */
    fun isAddr(s: String): Boolean {
        if (count(s) > 4096 || !s.startsWith("rapp://") || s.any { it.code <= 0x20 || it.code == 0x7f }) return false
        val parts = s.removePrefix("rapp://").split('/', limit = 3)
        return parts.size == 3 && device(parts[0]) != null && parts[1].isNotEmpty() && parts[2].isNotEmpty()
    }

    private fun none(v: Any?) = v == null

    /** A JavaScript number, read as JSON gives it. */
    private fun number(v: Any?): Double? = when (v) {
        is Boolean -> null
        is Number -> v.toDouble()
        else -> null
    }

    /** The op and what Dart gets for the page's message [body] (JSON read by [CharTableJson]), or why it is refused. */
    fun check(body: Any?): Checked {
        val m = body as? Map<*, *> ?: return Checked.Refused("op")
        val op = m["op"] as? String ?: return Checked.Refused("op")
        fun ok(args: Map<String, Any?>) = Checked.Ok(op, args)
        fun no(why: String) = Checked.Refused(why)
        return when (op) {
            "hello" -> ok(emptyMap())
            "log" -> {
                val d = device(m["device"]) ?: return no("device")
                val n = number(m["limit"])?.toInt() ?: LIMIT_MAX
                ok(mapOf("device" to d, "limit" to n.coerceIn(1, LIMIT_MAX)))
            }
            "say" -> {
                val text = m["text"] as? String
                if (text == null || text.isBlank()) return no("text")
                var to: String? = null
                if (!none(m["device"])) to = device(m["device"]) ?: return no("device")
                val args = mutableMapOf<String, Any?>("device" to to, "text" to text, "queue" to (m["queue"] as? Boolean ?: false), "owner" to true)
                (m["trace"] as? String)?.takeIf { traceRe.matches(it) }?.let { args["trace"] = it }
                // spoken-say: the speaker is on; only when true.
                if (m["spoken"] == true) args["spoken"] = true
                ok(args)
            }
            "stop" -> ok(mapOf("device" to (device(m["device"]) ?: return no("device"))))
            "view" -> {
                if (!none(m["addr"])) {
                    val addr = m["addr"] as? String
                    if (addr == null || !isAddr(addr)) return no("addr")
                    return ok(mapOf("addr" to addr))
                }
                val target = m["target"] as? String
                if (target == null || !isTarget(target)) return no("target")
                val args = mutableMapOf<String, Any?>("target" to target)
                if (!none(m["device"])) {
                    args["device"] = device(m["device"]) ?: return no("device")
                } else if (!target.startsWith("http://") && !target.startsWith("https://") && isRelative(target)) {
                    // From where the Host works: without its device, no file at all.
                    return no("device")
                }
                ok(args)
            }
            "voice" -> {
                val action = m["action"] as? String
                if (action !in setOf("start", "stop", "cancel")) return no("action")
                ok(mapOf("action" to action))
            }
            "tv" -> when (m["action"] as? String) {
                "now" -> ok(mapOf("action" to "now"))
                "show" -> ok(mapOf("action" to "show", "name" to (channel(m["name"]) ?: return no("name"))))
                "meeting" -> {
                    if (none(m["ifSeq"])) return ok(mapOf("action" to "meeting"))
                    val n = number(m["ifSeq"])
                    if (n == null || n < 0 || n != Math.floor(n) || n >= 9_007_199_254_740_992.0) return no("ifSeq")
                    ok(mapOf("action" to "meeting", "ifSeq" to n.toLong()))
                }
                else -> no("action")
            }
            "speak" -> when (m["action"] as? String) {
                "start" -> {
                    val d = device(m["device"]) ?: return no("device")
                    val text = (m["text"] as? String)?.trim() ?: ""
                    if (text.isEmpty() || count(text) > SPEAK_MAX) return no("text")
                    val t = token(m["token"]) ?: return no("token")
                    val start = mutableMapOf<String, Any?>("action" to "start", "device" to d, "text" to text, "token" to t)
                    // The app plays it (CharTableSound); any other value, or none: the page does.
                    if (m["play"] == "native") start["play"] = "native"
                    ok(start)
                }
                "stop" -> {
                    if (none(m["token"])) return ok(mapOf("action" to "stop"))
                    ok(mapOf("action" to "stop", "token" to (token(m["token"]) ?: return no("token"))))
                }
                else -> no("action")
            }
            "onboard" -> {
                val action = m["action"] as? String
                if (action !in setOf("show", "start", "again", "pick", "files")) return no("action")
                val d = device(m["device"]) ?: return no("device")
                val args = mutableMapOf<String, Any?>("action" to action, "device" to d)
                when (action) {
                    "start" -> {
                        if (!none(m["note"])) args["note"] = note(m["note"]) ?: return no("note")
                        // As the round-table window: one half by itself is only ever the voice.
                        if (!none(m["only"])) {
                            if (m["only"] != "voice") return no("only")
                            args["only"] = "voice"
                        }
                    }
                    "again" -> {
                        args["which"] = half(m["which"]) ?: return no("which")
                        if (!none(m["words"])) args["words"] = note(m["words"]) ?: return no("words")
                    }
                    "pick" -> {
                        args["which"] = half(m["which"]) ?: return no("which")
                        val n = number(m["n"])
                        if (n == null || n < 1 || n > 9 || n != Math.floor(n)) return no("n")
                        args["n"] = n.toInt()
                    }
                }
                ok(args)
            }
            else -> no("op")
        }
    }

    /** `hello`'s reply: the ops of [ops] that Dart's [answer] lists (none when Dart gave none); `speakPlay` as Dart says. */
    fun hello(answer: Any?): Map<String, Any?> {
        val a = answer as? Map<*, *>
        val theirs = (a?.get("ops") as? List<*>)?.filterIsInstance<String>() ?: emptyList()
        val reply = mutableMapOf<String, Any?>("v" to 1, "ops" to ops.filter { it in theirs })
        val plays = (a?.get("speakPlay") as? List<*>)?.filterIsInstance<String>() ?: emptyList()
        if ("speak" in theirs && "native" in plays) reply["speakPlay"] = listOf("native")
        return reply
    }
}

/**
 * How loud what plays is, for the page's ring (iOS's CharTableSound.level: the root mean square, times 3, at most 1): kept per
 * piece by the frame it starts at, read by the frame playing now.
 */
internal class CharTableLevels {
    private val starts = ArrayDeque<Long>()
    private val values = ArrayDeque<Double>()

    /** A piece of [n] samples of 16-bit little-endian mono [pcm] that starts at frame [start]. */
    fun add(start: Long, pcm: ByteArray, n: Int) {
        starts.addLast(start)
        values.addLast(level(pcm, n))
    }

    /** The level at frame [head]; the pieces before the one playing are dropped. Null: nothing has come yet. */
    fun at(head: Long): Double? {
        while (starts.size > 1 && starts[1] <= head) {
            starts.removeFirst()
            values.removeFirst()
        }
        return values.firstOrNull()
    }

    fun clear() {
        starts.clear()
        values.clear()
    }

    companion object {
        fun level(pcm: ByteArray, n: Int): Double {
            if (n <= 0) return 0.0
            var sum = 0.0
            for (i in 0 until n) {
                val v = ((pcm[2 * i].toInt() and 0xff) or (pcm[2 * i + 1].toInt() shl 8)).toShort().toInt()
                val f = v / if (v < 0) 32768.0 else 32767.0
                sum += f * f
            }
            return minOf(1.0, Math.sqrt(sum / n) * 3)
        }
    }
}

/** Power and heat as Dart is told them (spec §12): Android's thermal status (PowerManager.THERMAL_STATUS_*) as iOS's words. */
internal object CharTablePower {
    fun thermal(status: Int): String = when {
        status <= 1 -> "nominal" // none, light
        status == 2 -> "fair" // moderate
        status == 3 -> "serious" // severe
        else -> "critical" // critical, emergency, shutdown
    }

    fun event(lowPower: Boolean, thermal: Int): Map<String, Any?> =
        mapOf("what" to "power", "lowPower" to lowPower, "thermal" to thermal(thermal))
}

/**
 * What goes into the page before its own script (CharTable.kt puts it in index.html as it serves it): the bundle's
 * `rapp-chars://table/` turned into the page's own address for `fetch`; `window.webkit.messageHandlers.rt` over the
 * object [PORT] that androidx.webkit's addWebMessageListener gives the page (there only when the bridge is); and the shell's
 * style (CharTable.swift's CharTableShell).
 */
internal object CharTableShim {
    /** The name of the bridge's object in the page (WebViewCompat.addWebMessageListener). */
    const val PORT = "rappRt"

    /** CharTable.swift's CharTableShell.css, word for word. */
    const val CSS = ".banner{display:flex;align-items:center;justify-content:center;" +
        "padding:calc(env(safe-area-inset-top) + .6em) max(1em, calc(env(safe-area-inset-right) + 1em)) .6em " +
        "max(1em, calc(var(--rapp-bar-right, 0px) + 1em));min-height:calc(var(--rapp-bar-bottom, 0px) + 6px)}\n" +
        ".banner[hidden]{display:none}\n" +
        ".table:before{border-radius:50%}\n"

    val script: String = "(()=>{const B=" + jsString(CharTablePage.IOS_BASE) + ",O=location.origin+'/',f=window.fetch.bind(window);" +
        "const s=u=>typeof u==='string'&&u.startsWith(B)?O+u.slice(B.length):u;" +
        "window.fetch=(i,o)=>f(i instanceof URL?s(i.href):s(i),o);" +
        "const p=window." + PORT + ";if(!p||typeof p.postMessage!=='function')return;" +
        "let n=0;const w=new Map();" +
        "p.addEventListener('message',e=>{let m;try{m=JSON.parse(e.data)}catch(_){return}const h=w.get(m&&m.id);if(!h)return;w.delete(m.id);" +
        "if(typeof m.error==='string')h[1](m.error);else h[0](m.value===undefined?null:m.value)});" +
        "const rt={postMessage:b=>new Promise((y,x)=>{const id=++n;w.set(id,[y,x]);" +
        "try{p.postMessage(JSON.stringify({id,body:b}))}catch(e){w.delete(id);x(String(e))}})};" +
        "const k=window.webkit||(window.webkit={});(k.messageHandlers||(k.messageHandlers={})).rt=rt;})();"

    /** [html] with the script first in its head and the style last (so it wins over the page's own). */
    fun into(html: String): String {
        val head = Regex("<head[^>]*>", RegexOption.IGNORE_CASE).find(html)
        val withScript = if (head == null) "<script>$script</script>$html"
        else html.substring(0, head.range.last + 1) + "<script>$script</script>" + html.substring(head.range.last + 1)
        val end = Regex("</head>", RegexOption.IGNORE_CASE).find(withScript)
        val style = "<style id=\"rapp-shell\">$CSS</style>"
        return if (end == null) withScript + style
        else withScript.substring(0, end.range.first) + style + withScript.substring(end.range.first)
    }

    /** A message from the page's [PORT]: its id and body; null for anything else. */
    fun request(text: String?): Pair<Long, Any?>? {
        val m = text?.let { CharTableJson.parseOrNull(it) } as? Map<*, *> ?: return null
        val id = (m["id"] as? Long) ?: return null
        return id to m["body"]
    }

    /** The answer to the page's call [id]: [value], or the words it is rejected with ([error]). */
    fun reply(id: Long, value: Any?, error: String?): String =
        CharTableJson.encode(if (error != null) mapOf("id" to id, "error" to error) else mapOf("id" to id, "value" to value))
}

/**
 * JSON for the page's messages and Dart's answers, with nothing of Android's (org.json is not there on the JVM's tests):
 * objects are maps, arrays lists, numbers Long when whole and written so, else Double; null is null.
 */
internal object CharTableJson {
    class Bad(why: String) : Exception(why)

    fun parseOrNull(s: String): Any? = try {
        parse(s)
    } catch (e: Bad) {
        null
    }

    fun parse(s: String): Any? {
        val p = Parser(s)
        p.space()
        val v = p.value(0)
        p.space()
        if (p.i != s.length) throw Bad("trailing")
        return v
    }

    private class Parser(val s: String) {
        var i = 0

        fun space() {
            while (i < s.length && s[i] in " \t\r\n") i++
        }

        fun value(depth: Int): Any? {
            if (depth > 64) throw Bad("deep")
            if (i >= s.length) throw Bad("end")
            return when (s[i]) {
                '{' -> obj(depth)
                '[' -> arr(depth)
                '"' -> str()
                't' -> word("true", true)
                'f' -> word("false", false)
                'n' -> word("null", null)
                else -> num()
            }
        }

        fun word(w: String, v: Any?): Any? {
            if (!s.startsWith(w, i)) throw Bad("word")
            i += w.length
            return v
        }

        fun obj(depth: Int): Map<String, Any?> {
            i++
            val m = LinkedHashMap<String, Any?>()
            space()
            if (i < s.length && s[i] == '}') return m.also { i++ }
            while (true) {
                space()
                if (i >= s.length || s[i] != '"') throw Bad("key")
                val k = str()
                space()
                if (i >= s.length || s[i] != ':') throw Bad("colon")
                i++
                space()
                m[k] = value(depth + 1)
                space()
                if (i >= s.length) throw Bad("end")
                when (s[i++]) {
                    ',' -> continue
                    '}' -> return m
                    else -> throw Bad("object")
                }
            }
        }

        fun arr(depth: Int): List<Any?> {
            i++
            val l = ArrayList<Any?>()
            space()
            if (i < s.length && s[i] == ']') return l.also { i++ }
            while (true) {
                space()
                l.add(value(depth + 1))
                space()
                if (i >= s.length) throw Bad("end")
                when (s[i++]) {
                    ',' -> continue
                    ']' -> return l
                    else -> throw Bad("array")
                }
            }
        }

        fun str(): String {
            i++
            val b = StringBuilder()
            while (true) {
                if (i >= s.length) throw Bad("string")
                val c = s[i++]
                when {
                    c == '"' -> return b.toString()
                    c == '\\' -> {
                        if (i >= s.length) throw Bad("escape")
                        when (val e = s[i++]) {
                            '"', '\\', '/' -> b.append(e)
                            'b' -> b.append(8.toChar())
                            'f' -> b.append(12.toChar())
                            'n' -> b.append('\n')
                            'r' -> b.append('\r')
                            't' -> b.append('\t')
                            'u' -> {
                                if (i + 4 > s.length) throw Bad("escape")
                                b.append(s.substring(i, i + 4).toIntOrNull(16)?.toChar() ?: throw Bad("escape"))
                                i += 4
                            }
                            else -> throw Bad("escape")
                        }
                    }
                    c.code < 0x20 -> throw Bad("control")
                    else -> b.append(c)
                }
            }
        }

        fun num(): Any {
            val start = i
            if (i < s.length && s[i] == '-') i++
            while (i < s.length && (s[i].isDigit() || s[i] in ".eE+-")) i++
            val t = s.substring(start, i)
            if (t.isEmpty() || t == "-") throw Bad("number")
            if (t.none { it in ".eE" }) t.toLongOrNull()?.let { return it }
            return t.toDoubleOrNull()?.takeIf { it.isFinite() } ?: throw Bad("number")
        }
    }

    fun encode(v: Any?): String = StringBuilder().also { write(it, v) }.toString()

    private fun write(b: StringBuilder, v: Any?) {
        when (v) {
            null -> b.append("null")
            is Boolean -> b.append(v)
            is Int, is Long, is Short, is Byte -> b.append(v)
            is Double -> when {
                !v.isFinite() -> b.append("null")
                v == Math.floor(v) && Math.abs(v) < 1e15 -> b.append(v.toLong())
                else -> b.append(v.toString())
            }
            is Float -> write(b, v.toDouble())
            is Number -> b.append(v.toDouble())
            is String -> string(b, v)
            is Map<*, *> -> {
                b.append('{')
                var first = true
                for ((k, x) in v) {
                    if (!first) b.append(',')
                    first = false
                    string(b, k.toString())
                    b.append(':')
                    write(b, x)
                }
                b.append('}')
            }
            is Iterable<*> -> {
                b.append('[')
                var first = true
                for (x in v) {
                    if (!first) b.append(',')
                    first = false
                    write(b, x)
                }
                b.append(']')
            }
            is Array<*> -> write(b, v.toList())
            is ByteArray -> write(b, v.map { it.toInt() and 0xff })
            else -> string(b, v.toString())
        }
    }

    /** [s] as a JSON string; the line ends JavaScript does not take in a string too (the page reads it with JSON.parse). */
    private fun string(b: StringBuilder, s: String) {
        b.append('"')
        for (c in s) {
            when {
                c == '"' -> b.append("\\\"")
                c == '\\' -> b.append("\\\\")
                c.code < 0x20 || c.code == 0x2028 || c.code == 0x2029 -> b.append("\\").append("u").append("%04x".format(c.code))
                else -> b.append(c)
            }
        }
        b.append('"')
    }
}
