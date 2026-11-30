package com.rapphub.rapp_rime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class KeyRouteTest {
  @Test fun releaseFollowsItsPress() {
    val r = KeyRoute()
    r.pressed(1, Way.ENGINE)
    r.pressed(2, Way.FLUTTER)
    assertEquals(Way.FLUTTER, r.released(2))
    assertEquals(Way.ENGINE, r.released(1))
  }

  @Test fun releaseWithoutPressTakesTheNormalPath() {
    assertEquals(Way.SYSTEM, KeyRoute().released(7))
  }

  @Test fun releaseIsForgotten() {
    val r = KeyRoute()
    r.pressed(1, Way.ENGINE)
    r.released(1)
    assertEquals(Way.SYSTEM, r.released(1))
    assertNull(r.held(1))
  }

  @Test fun repeatsSeeTheFirstPress() {
    val r = KeyRoute()
    r.pressed(1, Way.FLUTTER)
    assertEquals(Way.FLUTTER, r.held(1))
  }

  @Test fun aNewPressReplacesALostRelease() {
    val r = KeyRoute()
    r.pressed(1, Way.ENGINE) // its release never came
    r.pressed(1, Way.SYSTEM)
    assertEquals(Way.SYSTEM, r.released(1))
  }

  @Test fun swallowedPressStaysSwallowedWhateverHappensBetween() {
    // Dart deactivating in between does not touch the route: the release is still swallowed.
    val r = KeyRoute()
    r.pressed(1, Way.ENGINE)
    assertEquals(Way.ENGINE, r.released(1))
  }

  @Test fun clearForgetsEverything() {
    val r = KeyRoute()
    r.pressed(1, Way.ENGINE)
    r.clear()
    assertEquals(Way.SYSTEM, r.released(1))
  }
}
