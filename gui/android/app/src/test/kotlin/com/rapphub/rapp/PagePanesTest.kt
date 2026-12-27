package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

class PagePanesTest {
    @Before fun none() {
        DefaultWebData.open = 0
    }

    /** Built-in browser spec §16 item 5: the default store is cleared when the first page opens and when the last one closes. */
    @Test fun defaultDataIsClearedOnlyWhenTheLastPageCloses() {
        var c = 0
        DefaultWebData.opened { c++ }
        assertEquals("what a run that was killed left", 1, c)
        DefaultWebData.opened { c++ }
        assertEquals(1, c)
        DefaultWebData.closed { c++ }
        assertEquals("another page still has it", 1, c)
        DefaultWebData.closed { c++ }
        assertEquals(2, c)
        DefaultWebData.closed { c++ }
        assertEquals("one too many", 2, c)
        assertEquals(0, DefaultWebData.open)
    }

    /** A page whose process ended is disposed later: it gives the store back once, or it would clear another page's data. */
    @Test fun aPageGivesTheDefaultDataBackOnce() {
        var c = 0
        val dead = DefaultWebData.hold { c++ }
        val other = DefaultWebData.hold { c++ }
        assertEquals(1, c)
        dead.release { c++ } // its process ended
        dead.release { c++ } // and Flutter disposes it
        assertEquals("the other page is still up", 1, c)
        assertEquals(1, DefaultWebData.open)
        other.release { c++ }
        assertEquals(2, c)
        assertEquals(0, DefaultWebData.open)
    }

    /** A page that throws while it is made gives its use of the default store back, or the store would never be cleared. */
    @Test fun aPageThatIsNotMadeHoldsNothing() {
        var c = 0
        var destroyed = 0
        assertThrows(IllegalStateException::class.java) {
            val hold = undoneIfThrows({ destroyed++ }) { DefaultWebData.hold { c++ } }
            undoneIfThrows({ hold.release { c++ }; destroyed++ }) { throw IllegalStateException("no web view") }
        }
        assertEquals(1, destroyed)
        assertEquals(0, DefaultWebData.open)
        assertEquals("cleared when it opened and when it was given back", 2, c)
        // What the undoing throws does not hide why the page was not made.
        val e = assertThrows(IllegalStateException::class.java) {
            undoneIfThrows({ throw IllegalArgumentException() }) { throw IllegalStateException("first") }
        }
        assertEquals("first", e.message)
        // One whose clearing throws is not counted.
        assertThrows(IllegalStateException::class.java) { DefaultWebData.hold { throw IllegalStateException() } }
        assertEquals(0, DefaultWebData.open)
    }

    /** A certificate error is the page's own while none of its pages has come in, or when it is the host of the page. */
    @Test fun aBadCertificateIsSaidForThePageItself() {
        assertTrue("a redirect to a bad site", certIsThePages("https://bad.test/x", "http://start.test/", arriving = true))
        assertTrue(certIsThePages("https://E.test./a", "https://e.test/", arriving = false))
        assertFalse("something the page uses", certIsThePages("https://cdn.test/a.js", "https://e.test/", arriving = false))
        assertFalse(certIsThePages(null, "https://e.test/", arriving = false))
        assertFalse(certIsThePages("not a url", null, arriving = false))
    }

    /** The page that cannot be loaded is said, but not a load that was stopped. */
    @Test fun aPageThatCannotBeLoadedIsSaid() {
        for (code in listOf(-2, -6, -8, -11)) assertEquals("$code", R.string.web_load_failed, loadFailedWords(code)) // host, connect, timeout, ssl
        assertNull(loadFailedWords(-1))
    }

    @Test fun aPageSaysWhereItIsOnceAndKeepsItsLastAddress() {
        val said = mutableListOf<Pair<String, Map<String, Any>>>()
        val state = PageState { name, more -> said += name to more }
        state.changed(null, canBack = false, canForward = false)
        assertEquals("nothing yet to say", 0, said.size)
        state.changed("https://e.test/", canBack = false, canForward = false)
        state.changed("https://e.test/", canBack = false, canForward = false)
        state.changed(null, canBack = true, canForward = false) // a load that failed
        assertEquals(
            listOf(
                "webState" to mapOf("url" to "https://e.test/", "canBack" to false, "canForward" to false),
                "webState" to mapOf("url" to "https://e.test/", "canBack" to true, "canForward" to false),
            ),
            said,
        )
    }

    /** Live documents step 2 spec §12.1: what the page says of a selection is looked at before the app hears it. */
    @Test fun whatIsPickedIsOfTheRightSize() {
        val good = """{"quote":"a"}"""
        assertEquals(good, pickedOf(good))
        assertNull(pickedOf(null))
        assertNull("over 48 KB of bytes, not of letters", pickedOf(good.replace("\"a\"", "\"" + "字".repeat(17000) + "\"")))
    }

    /** Live documents step 3 spec §6.1: what the page says of a section goes to the app only when it is an object. */
    @Test fun aSectionIsAnObjectOrNothing() {
        val good = """{"heading":"一","old":"# 一","before":"","after":""}"""
        assertEquals(good, sectionOf(good))
        assertEquals(good, sectionOf(" $good\n"))
        for (bad in listOf(null, "null", "", "[]", "\"{}\"", "7", "{")) assertNull(bad, sectionOf(bad))
    }

    /** A web page's dialog is answered once: WebKit's page waits for one answer, and a second (a tap, then the dismiss) is not heard. */
    @Test fun aDialogIsAnsweredOnce() {
        val heard = mutableListOf<String>()
        val yes = DialogAnswer({ heard += "yes:$it" }, { heard += "no" })
        yes.yes("typed")
        yes.no()
        yes.yes("again")
        val no = DialogAnswer({ heard += "yes:$it" }, { heard += "no" })
        no.no()
        no.yes("late")
        assertEquals(listOf("yes:typed", "no"), heard)
    }

    /**
     * A page that asks again right after each answer could ask for ever: from the fourth in a row on, it is answered at once.
     * One that asks after a while is not counted with them; a new page asks afresh.
     */
    @Test fun aPageThatAsksRightAfterEachAnswerIsAnsweredAtOnce() {
        var gate = DialogGate()
        assertTrue(gate.mayAsk(0))
        gate.answered(2_000)
        assertTrue("a while after", gate.mayAsk(5_000))
        gate.answered(5_500)
        for (at in listOf(5_600L, 5_700L, 5_800L)) {
            assertTrue("$at", gate.mayAsk(at))
            gate.answered(at + 50)
        }
        assertFalse("the fourth in a row", gate.mayAsk(5_900))
        assertFalse("nor later, on this page", gate.mayAsk(100_000))
        gate = DialogGate()
        assertTrue("a new page", gate.mayAsk(101_000))
    }

    /** A dialog is titled with the host of the page that asks, its port when it has one. */
    @Test fun aDialogIsTitledWithTheHost() {
        assertEquals("localhost:28007", dialogTitle("http://localhost:28007/devices/1?x=1"))
        assertEquals("e.test", dialogTitle("https://e.test/a"))
        assertEquals("[::1]:8080", dialogTitle("http://[::1]:8080/"))
        for (none in listOf(null, "", "about:blank", "data:text/html,x", "not a url")) assertNull(none, dialogTitle(none))
    }
}
