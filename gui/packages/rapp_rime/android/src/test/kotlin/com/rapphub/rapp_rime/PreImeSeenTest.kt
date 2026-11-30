package com.rapphub.rapp_rime

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PreImeSeenTest {
  @Test fun theEventThePreImePassSawIsKnownAfter() {
    val s = PreImeSeen()
    s.saw(100, 42, 0, 0)
    assertTrue(s.take(100, 42, 0, 0))
  }

  // The first key after the app starts: nothing focused yet, so the pre-IME pass never ran for it.
  @Test fun anEventThePreImePassSkippedIsNotKnown() {
    assertFalse(PreImeSeen().take(100, 42, 0, 0))
  }

  @Test fun aPressAndItsReleaseAreDifferentEvents() {
    val s = PreImeSeen()
    s.saw(100, 42, 0, 0)
    assertFalse(s.take(100, 42, 1, 0))
  }

  @Test fun anOlderEventDoesNotStandInForANewOne() {
    val s = PreImeSeen()
    s.saw(100, 42, 0, 0) // taken pre-IME, so it never came this way
    assertFalse(s.take(130, 37, 0, 0))
  }

  @Test fun eachRepeatIsItsOwnEvent() {
    val s = PreImeSeen()
    s.saw(100, 67, 0, 1)
    assertFalse(s.take(150, 67, 0, 2))
  }

  @Test fun knownOnlyOnce() {
    val s = PreImeSeen()
    s.saw(100, 42, 0, 0)
    s.take(100, 42, 0, 0)
    assertFalse(s.take(100, 42, 0, 0))
  }
}
