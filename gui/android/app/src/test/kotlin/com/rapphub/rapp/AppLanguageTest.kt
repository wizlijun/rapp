package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class AppLanguageTest {
    @Test
    fun theSystemsFirstLanguage() {
        for (t in listOf("zh", "zh-CN", "zh-Hans-CN", "zh-Hant-TW", "zh-HK")) assertEquals(t, "zh", AppLanguage.ofSystem(t))
        for (t in listOf("ja", "ja-JP")) assertEquals(t, "ja", AppLanguage.ofSystem(t))
        for (t in listOf("en-US", "fr-FR", "de", "und", "")) assertEquals(t, "en", AppLanguage.ofSystem(t))
        assertEquals("en", AppLanguage.ofSystem(null))
    }

    @Test
    fun whatDartSends() {
        for (c in listOf("en", "zh", "ja")) assertEquals(c, AppLanguage.known(c))
        for (c in listOf("fr", "zh-Hans", "", null)) assertNull("$c", AppLanguage.known(c))
    }
}
