package com.rapphub.rapp

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 拍照 asks for the camera first (android-parity): what counts as given. */
class FilesCameraTest {
    @Test fun givenOnlyWhenEveryOneAskedIsGiven() {
        assertTrue(cameraGranted(intArrayOf(0)))
        assertFalse(cameraGranted(intArrayOf(-1)))
        assertFalse(cameraGranted(intArrayOf(0, -1)))
        // The question dropped (the window went while it was up): not given.
        assertFalse(cameraGranted(intArrayOf()))
        assertEquals(7103, Files.ASK_CAMERA)
    }
}
