package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class AlertsTest {
    @Test
    fun theMakersOwnScreensComeFirstAndEveryOneIsTried() {
        assertEquals("com.coloros.safecenter", VendorScreens.of("OPPO").first().first)
        assertEquals("com.hihonor.systemmanager", VendorScreens.of("HONOR").first().first)
        assertEquals("com.huawei.systemmanager", VendorScreens.of("HUAWEI").first().first)
        assertEquals("com.miui.securitycenter", VendorScreens.of("Xiaomi").first().first)
        assertEquals("com.vivo.permissionmanager", VendorScreens.of("vivo").first().first)
        val all = VendorScreens.of("Google")
        assertEquals(all.toSet(), VendorScreens.of("OPPO").toSet())
        assertEquals(all.size, all.toSet().size)
    }

    @Test
    fun eachDeviceHasItsOwnNotificationAndNeverTheOngoingOnesId() {
        assertEquals(Alerts.noteId("123456789"), Alerts.noteId("123456789"))
        assertNotEquals(Alerts.noteId("123456789"), Alerts.noteId("987654321"))
        for (id in listOf("", "1", "abc", "   ")) assertTrue(Alerts.noteId(id) >= 1000)
    }

    @Test
    fun theSecurityCheckHasItsOwnChannel() {
        assertEquals("sec", Alerts.channelOf("sec"))
        assertEquals(Alerts.NEEDS, Alerts.channelOf("123456789"))
        assertNotEquals(Alerts.NEEDS, Alerts.SEC)
        assertNotEquals(Alerts.WATCH, Alerts.SEC)
    }
}
