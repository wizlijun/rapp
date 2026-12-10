package com.rapphub.rapp

import org.junit.Assert.assertEquals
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
}
