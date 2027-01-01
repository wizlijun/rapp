package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Before
import org.junit.Test

/**
 * rt-ios-persist: what the table's page keeps (the speaker's switch, who the bar talks to, what was not sent) is there when it
 * opens again. It has a store of its own where the device has profiles; the default store, which the pages of files use, is
 * emptied when the first of them opens and when the last closes, and that took the table's with it.
 *
 * WebView.clearCache(true), which a closing table calls, empties the resource cache only (the profile's HTTP cache); the page's
 * localStorage is WebStorage's, which only [CharTableStore.clear] (a wipe, 清除网页数据) and, without profiles, [forgetWebData]
 * empty.
 */
class CharTableStoreTest {
    @Before fun none() {
        DefaultWebData.open = 0
    }

    @Test fun theTableKeepsItsOwnStoreApartFromTheWebPages() {
        assertNotEquals(WEB_PROFILE, CHARS_PROFILE)
        assertNotEquals("Default", CHARS_PROFILE)
    }

    /** With profiles the table does not hold the default store: the pages of files clear it, the table's is not in it. */
    @Test fun withProfilesTheTableTakesNoHoldOfTheDefaultStore() {
        var cleared = 0
        val table = CharTableStore.hold(own = true) { DefaultWebData.hold { cleared++ } }
        assertNull(table)
        assertEquals(0, DefaultWebData.open)
        // a reader opens and closes while the table is up: the default store is emptied, the table's is elsewhere
        val reader = DefaultWebData.hold { cleared++ }
        reader.release { cleared++ }
        assertEquals(2, cleared)
        assertEquals(0, DefaultWebData.open)
        CharTableStore.release(table) { cleared++ }
        assertEquals("closing the table clears nothing", 2, cleared)
    }

    /** Without profiles the table uses the default store as before, and keeps nothing once the last page of the app's closes. */
    @Test fun withoutProfilesTheTableHoldsTheDefaultStoreAsBefore() {
        var cleared = 0
        val table = CharTableStore.hold(own = false) { DefaultWebData.hold { cleared++ } }
        assertNotNull(table)
        assertEquals(1, DefaultWebData.open)
        assertEquals(1, cleared)
        val reader = DefaultWebData.hold { cleared++ }
        reader.release { cleared++ }
        assertEquals("not while the table is up", 1, cleared)
        CharTableStore.release(table) { cleared++ }
        assertEquals(2, cleared)
        assertEquals(0, DefaultWebData.open)
    }
}
