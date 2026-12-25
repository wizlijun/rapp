package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.nio.file.Path
import kotlin.io.path.createSymbolicLinkPointingTo

class WebPreviewTest {
    @get:Rule val tmp = TemporaryFolder()
    private val dir get() = File(tmp.root, "w")

    /** `w` is the page's directory, with a link that stays in it and two that lead out. */
    @Before fun files() {
        for (d in listOf("w/图 1", "w2")) File(tmp.root, d).mkdirs()
        for (f in listOf("w/a.html", "w/图 1/b[1].png", "w2/a.html", "key")) File(tmp.root, f).writeText("x")
        for ((link, to) in listOf("in" to "图 1/b[1].png", "out" to "../key", "up" to "..")) {
            File(dir, link).toPath().createSymbolicLinkPointingTo(Path.of(to))
        }
    }

    private fun check(want: Boolean, scheme: String?, vararg paths: String?) {
        for (p in paths) assertEquals("$scheme $p", want, allowed(scheme, p, dir))
    }

    @Test fun aPageReadsOnlyFilesOfItsOwnDirectory() {
        check(true, "file", "$dir/a.html", "$dir/图 1/b[1].png", "$dir/in", "$dir/图 1/../a.html", "$dir/../w/a.html")
        check(
            false, "file", "$dir/../key", "$dir/../w2/a.html", "$dir/out", "$dir/up/key", "$dir/up/w2/a.html",
            "$dir", "$dir/", "$dir/图 1", "$dir/none.png", "/etc/hosts", "/android_asset/a", "", null,
        )
    }

    @Test fun theNetworkAndWhatThePageMadeItselfMayLoad() {
        for (s in listOf("https", "http", "data", "blob")) check(true, s, "/a.js", null)
        for (s in listOf("content", "intent", "ftp", "javascript", "about", "tel", "rapp", "", null)) {
            check(false, s, "$dir/a.html", null)
        }
    }

    private fun reader(url: String, scheme: String?, path: String?, main: Boolean = true, gesture: Boolean = true) =
        decide(PageKind.READER, url, scheme, path, main, gesture, dir)

    /** The table of the built-in browser spec §4.4, for the reader. */
    @Test fun theReaderGoesOnlyWhereTheTableSays() {
        assertEquals(Decision.Allow, reader(READER_URL, "file", READER_DIR + "index.html", gesture = false))
        assertEquals(Decision.Cancel, reader("file://" + READER_DIR + "reader.js", "file", READER_DIR + "reader.js"))
        assertEquals(Decision.Web("https://e.test/a"), reader("https://e.test/a", "https", "/a"))
        assertEquals("a script went there by itself", Decision.Cancel, reader("https://e.test/a", "https", "/a", gesture = false))
        assertEquals(Decision.Open("%E5%9B%BE%201/b%5B1%5D.png"), reader("file://x", "file", "$dir/图 1/b[1].png"))
        assertEquals(Decision.Open("none.md"), reader("file://x", "file", "$dir/none.md"))
        assertEquals(Decision.Cancel, reader("file://x", "file", "$dir/a.html", gesture = false))
        for (p in listOf("$dir/../key", "$dir/", "$dir", dir.path + "2/a.html", "/etc/hosts", "$dir//a.html")) {
            assertEquals(p, Decision.Cancel, reader("file://x", "file", p))
        }
        // The page asks the app for nothing, tapped or not: the bar over it is the app's (reader-toolbar spec §4.3).
        assertEquals(Decision.Cancel, reader("rapp-do:ask-card", "rapp-do", null))
        assertEquals(Decision.Cancel, reader("rapp-do:ask-card", "rapp-do", null, gesture = false))
        assertEquals(Decision.Cancel, reader("rapp-do:run", "rapp-do", null))
        for (s in listOf("content", "intent", "javascript", "about", "data", "tel", "rapp", null)) {
            assertEquals("$s", Decision.Cancel, reader("$s:x", s, "$dir/a.html"))
        }
        for (u in listOf(READER_URL, "https://e.test")) {
            assertEquals("no frames: $u", Decision.Cancel, reader(u, u.substringBefore(':'), READER_DIR + "index.html", main = false))
        }
    }

    @Test fun aCopyPageGoesWhereItDidAndTakesNoAction() {
        fun copy(url: String, scheme: String?, path: String?, main: Boolean = true, gesture: Boolean = true) =
            decide(PageKind.COPY, url, scheme, path, main, gesture, dir)
        assertEquals(Decision.Cancel, copy("rapp-do:ask-card", "rapp-do", null))
        assertEquals(Decision.Allow, copy("file://x", "file", "$dir/a.html"))
        assertEquals(Decision.Cancel, copy("file://x", "file", "$dir/../key"))
        assertEquals(Decision.Web("https://e.test"), copy("https://e.test", "https", ""))
        assertEquals(Decision.Cancel, copy("https://e.test", "https", "", gesture = false))
        assertEquals(Decision.Allow, copy("https://e.test/f", "https", "/f", main = false))
        assertEquals(Decision.Cancel, copy(READER_URL, "file", READER_DIR + "index.html"))
    }

    /** The table of the built-in browser spec §4.4 and §16, for a web page: on the web anywhere, nothing of the device's. */
    @Test fun aWebPageGoesAnywhereOnTheWebAndNowhereElse() {
        fun web(url: String, main: Boolean = true, gesture: Boolean = false): Decision {
            val u = java.net.URI(url)
            return decide(PageKind.WEB, url, u.scheme, u.path, main, gesture, dir)
        }
        for (u in listOf("https://e.test/a", "http://e.test/", "https://e.test/b?c#d")) {
            for (main in listOf(true, false)) for (gesture in listOf(true, false)) {
                assertEquals("$u $main $gesture", Decision.Allow, web(u, main, gesture))
            }
        }
        for (u in listOf("about:blank", "data:text/html,x", "blob:https://e.test/1")) {
            assertEquals("frame $u", Decision.Allow, web(u, main = false))
            assertEquals("page $u", Decision.Cancel, web(u))
        }
        val files = listOf("file://$dir/a.html", "file://" + READER_DIR + "index.html", "file:///etc/hosts")
        val apps = listOf("intent://x#Intent;scheme=x;end", "weixin://dl/x", "tel:123", "content://x/y", "javascript:alert(1)")
        for (u in files + apps) for (main in listOf(true, false)) {
            assertEquals("$u $main", Decision.Cancel, web(u, main, gesture = true))
        }
    }

    @Test fun theReaderLoadsOnlyPicturesOfItsDirectoryAndItsOwnFiles() {
        File(dir, "c.png").writeText("x")
        File(dir, "s.js").writeText("x")
        assertEquals(true, readerMayLoad("file", "$dir/c.png", dir))
        assertEquals(true, readerMayLoad("file", "$dir/图 1/b[1].png", dir))
        assertEquals(true, readerMayLoad("file", READER_DIR + "reader.js", dir))
        assertEquals(true, readerMayLoad("data", null, dir))
        for (p in listOf("$dir/s.js", "$dir/a.html", "$dir/in", "$dir/out", "$dir/none.png", "$dir/../key", READER_DIR + "../x")) {
            assertEquals(p, false, readerMayLoad("file", p, dir))
        }
        for (s in listOf("https", "http", "content", "ftp", null)) assertEquals("$s", false, readerMayLoad(s, "$dir/c.png", dir))
    }

    private fun canvas(url: String, scheme: String?, path: String?, mainFrame: Boolean = true, gesture: Boolean = true, holding: Boolean = false) =
        decide(PageKind.CANVAS, url, scheme, path, mainFrame, gesture, dir, holding)

    /** `hold` (round-table spec §13) only while a press is going on; a tap just now is not one, and a press is no tap. */
    @Test fun hold_without_a_recent_touch_is_ignored() {
        val hold = "rapp-do:hold?node=rt%2Fk%2Fseat%3Aa&x=10&y=20&width=120&height=90"
        assertEquals("hold", canvasAction(hold))
        assertEquals("no press", Decision.Cancel, canvas(hold, "rapp-do", null, gesture = false))
        assertEquals("a tap just now, no press going on", Decision.Cancel, canvas(hold, "rapp-do", null, gesture = true))
        assertEquals("pressed now", Decision.Act(hold), canvas(hold, "rapp-do", null, gesture = false, holding = true))
        assertEquals("not from a frame", Decision.Cancel, canvas(hold, "rapp-do", null, mainFrame = false, holding = true))
        assertEquals("open needs a tap", Decision.Cancel, canvas("rapp-do:open?node=a", "rapp-do", null, gesture = false, holding = true))
        for (u in listOf("rapp-do:holdx?node=a", "rapp-do:Hold?node=a", "rapp-do:HOLD?node=a", "rapp-do:hold/../x?node=a", "rapp-do:xhold")) {
            assertEquals(u, Decision.Cancel, canvas(u, "rapp-do", null, holding = true))
        }
        for (kind in listOf(PageKind.READER, PageKind.COPY, PageKind.WEB)) {
            assertEquals("$kind", Decision.Cancel, decide(kind, hold, "rapp-do", null, true, true, dir, holding = true))
        }
    }

    /** The canvas page (project canvas spec §10): itself; `open` and `place` right after a tap or a drag; nothing else. */
    @Test fun canvasTakesOnlyOpenAndPlaceAfterAGesture() {
        val open = "rapp-do:open?node=c2%2Fk%2Fitem%3A1"
        val place = "rapp-do:place?node=c1&x=0&y=0&width=960&height=320"
        assertEquals(Decision.Act(open), canvas(open, "rapp-do", null))
        assertEquals(Decision.Act(place), canvas(place, "rapp-do", null))
        assertEquals("a script went there by itself", Decision.Cancel, canvas(open, "rapp-do", null, gesture = false))
        assertEquals("a script went there by itself", Decision.Cancel, canvas(place, "rapp-do", null, gesture = false))
        for (u in listOf("rapp-do:run", "rapp-do:openx?node=a", "rapp-do:")) {
            assertEquals(u, Decision.Cancel, canvas(u, "rapp-do", null))
        }
        assertEquals(Decision.Cancel, canvas("https://example.com", "https", ""))
        assertEquals(Decision.Allow, canvas(CANVAS_URL, "file", CANVAS_DIR + "index.html", gesture = false))
        assertEquals(Decision.Cancel, canvas(READER_URL, "file", READER_DIR + "index.html"))
        assertEquals(Decision.Cancel, canvas("file:///etc/hosts", "file", "/etc/hosts"))
        assertEquals("no frames", Decision.Cancel, canvas("rapp-do:open?node=a", "rapp-do", null, mainFrame = false))
        assertEquals("no frames", Decision.Cancel, canvas(CANVAS_URL, "file", CANVAS_DIR + "index.html", mainFrame = false))
    }

    @Test fun otherPagesStillRefuseCanvasActions() {
        for (kind in listOf(PageKind.READER, PageKind.COPY, PageKind.WEB)) {
            assertEquals("$kind", Decision.Cancel, decide(kind, "rapp-do:open?node=a", "rapp-do", null, true, true, dir))
        }
    }

    @Test fun canvasActionReadsTheWord() {
        assertEquals("open", canvasAction("rapp-do:open?node=a"))
        assertEquals("place", canvasAction("rapp-do:place?node=a&x=1"))
        assertEquals("open", canvasAction("rapp-do:open"))
        assertEquals("hold", canvasAction("rapp-do:hold?node=a&x=1"))
        for (u in listOf("rapp-do:openx", "rapp-do:", "https://open?x", "RAPP-DO:open?node=a", "rapp-do:/open?node=a", "rapp-do:holdx", "rapp-do:Hold?node=a")) {
            assertEquals(u, null, canvasAction(u))
        }
    }

    /** The canvas page loads only its own files of the APK, nothing from a way out of them, nothing of the device's. */
    @Test fun theCanvasLoadsOnlyItsOwnFiles() {
        assertEquals(true, canvasMayLoad("file", CANVAS_DIR + "index.html"))
        assertEquals(true, canvasMayLoad("file", CANVAS_DIR + "canvas.js"))
        assertEquals(true, canvasMayLoad("data", null))
        for (p in listOf(
            CANVAS_DIR + "../reader/index.html", CANVAS_DIR + "a/../../reader/index.html", CANVAS_DIR + "./index.html",
            CANVAS_DIR, CANVAS_DIR + "a//b.js", READER_DIR + "index.html", "/etc/hosts", "$dir/a.html", "", null,
        )) {
            assertEquals("$p", false, canvasMayLoad("file", p))
        }
        for (s in listOf("https", "http", "content", "ftp", "rapp-do", null)) assertEquals("$s", false, canvasMayLoad(s, CANVAS_DIR + "index.html"))
    }

    @Test fun aStringGoesIntoAScriptWhole() {
        val nasty = "a\"b\\c\n</script>" + Char(0x2028) + Char(0x2029) + Char(0) + "中"
        val u = "\\" + "u"
        assertEquals("\"a\\\"b\\\\c" + u + "000a" + u + "003c/script>" + u + "2028" + u + "2029" + u + "0000中\"", jsString(nasty))
    }
}
