package com.rapphub.rapp

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 后台提醒 again after a restart (android-parity): only when the switch was on. */
class AlertsBootTest {
    @Test fun onlyWhenTheSwitchWasOn() {
        assertTrue(alertsWereOn("{\"on\":true,\"quiet_on\":false,\"off_pending\":[]}"))
        assertFalse(alertsWereOn("{\"on\":false}"))
        assertFalse(alertsWereOn("{\"on\":\"true\"}"))
        assertFalse(alertsWereOn("{\"quiet_on\":true}"))
        assertFalse(alertsWereOn("[true]"))
        assertFalse(alertsWereOn("{\"on\":tru"))
        assertFalse(alertsWereOn(""))
        assertFalse(alertsWereOn(null))
    }
}
