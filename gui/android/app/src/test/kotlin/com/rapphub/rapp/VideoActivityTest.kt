package com.rapphub.rapp

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Videos play in rApp (android-parity); everything else still goes to another app. */
class VideoActivityTest {
    @Test fun videosOnly() {
        for (m in listOf("video/mp4", "video/quicktime", "video/webm", "video/x-matroska")) assertTrue(m, playsInApp(m))
        for (m in listOf("image/png", "application/pdf", "audio/mpeg", "text/plain", "application/octet-stream", "")) assertFalse(m, playsInApp(m))
    }
}
