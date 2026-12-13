package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The `rapp/pos` channel's answers (pos report spec §7.2, plan Task 6), the same as gui/macos/Runner/PosPlugin.swift's. */
class PosHostTest {
    /** Spec §16: featureName is often only the house number; then the street. */
    @Test fun thePoiIsTheFeatureNameUnlessItIsAHouseNumber() {
        assertEquals("光谷软件园", PosReply.poi("光谷软件园", "关山大道"))
        assertEquals("12A", PosReply.poi("12A", "关山大道"))
        assertEquals("关山大道", PosReply.poi("1", "关山大道"))
        assertEquals("关山大道", PosReply.poi("０１２", "关山大道"))
        assertEquals("关山大道", PosReply.poi(" ", "关山大道"))
        assertEquals("关山大道", PosReply.poi(null, "关山大道"))
        assertEquals("", PosReply.poi("88", null))
        assertEquals("", PosReply.poi(null, null))
    }

    @Test fun thePlaceHasFourPartsOrIsNone() {
        assertEquals(
            mapOf("country" to "中国", "province" to "湖北省", "city" to "武汉市", "poi" to "光谷软件园"),
            PosReply.place("中国", "湖北省", "武汉市", "光谷软件园"),
        )
        assertEquals(
            mapOf("country" to "中国", "province" to "", "city" to "", "poi" to ""),
            PosReply.place("中国", null, null, ""),
        )
        assertNull("no name at all", PosReply.place(null, "", null, ""))
    }

    @Test fun whatDartIsAnswered() {
        val plain = PosReply.fix(30.5076213, 114.4195649, 64.6f, null)
        assertEquals(true, plain["ok"])
        assertEquals("Dart rounds", 30.5076213, plain["lat"])
        assertEquals(114.4195649, plain["lon"])
        assertEquals("whole metres", 65, plain["acc"])
        assertEquals(false, plain.containsKey("place"))
        val place = mapOf("country" to "中国", "province" to "", "city" to "", "poi" to "")
        val named = PosReply.fix(1.0, 2.0, 0f, place)
        assertEquals(place, named["place"])
        assertEquals(0, named["acc"])
        assertEquals("no accuracy", 0, PosReply.fix(1.0, 2.0, null, null)["acc"])

        assertEquals(mapOf("ok" to false, "code" to "denied"), PosReply.fail("denied"))
        assertEquals(mapOf("ok" to false, "code" to "error", "detail" to "busy"), PosReply.fail("error", "busy"))
    }

    /** Spec §7.2: the network first, then GPS, then the system's fused one; only those switched on. */
    @Test fun theProvidersInTheirOrder() {
        assertEquals(listOf("network", "gps", "fused"), PosReply.providers { true })
        assertEquals(listOf("network", "fused"), PosReply.providers { it != "gps" })
        assertEquals(listOf("gps"), PosReply.providers { it == "gps" })
        assertEquals(emptyList<String>(), PosReply.providers { false })
    }
}
