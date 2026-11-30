package com.rapphub.rapp_rime

import android.view.KeyEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class RimeKeysTest {
  @Test fun letter() {
    assertEquals(RimeKey('n'.code, 0), RimeKeys.map(KeyEvent.KEYCODE_N, 0, 'n'.code, 'n'.code))
  }

  @Test fun shiftLetter() {
    assertEquals(
      RimeKey('N'.code, RimeKeys.SHIFT),
      RimeKeys.map(KeyEvent.KEYCODE_N, KeyEvent.META_SHIFT_ON or KeyEvent.META_SHIFT_LEFT_ON, 'N'.code, 'N'.code),
    )
  }

  @Test fun controlTakesThePlainCharacter() {
    val meta = KeyEvent.META_CTRL_ON or KeyEvent.META_CTRL_LEFT_ON
    assertEquals(RimeKey('c'.code, RimeKeys.CONTROL), RimeKeys.map(KeyEvent.KEYCODE_C, meta, 0, 'c'.code))
    assertNull(RimeKeys.typedText(meta, 'c'.code))
  }

  @Test fun metaIsSuper() {
    assertEquals(RimeKeys.SUPER, RimeKeys.mask(KeyEvent.META_META_ON))
    assertEquals(RimeKeys.ALT or RimeKeys.LOCK, RimeKeys.mask(KeyEvent.META_ALT_ON or KeyEvent.META_CAPS_LOCK_ON))
  }

  @Test fun specials() {
    fun sym(code: Int) = RimeKeys.map(code, 0, 0, 0)?.keysym
    assertEquals(0xff08, sym(KeyEvent.KEYCODE_DEL))
    assertEquals(0xff0d, sym(KeyEvent.KEYCODE_ENTER))
    assertEquals(0xff8d, sym(KeyEvent.KEYCODE_NUMPAD_ENTER))
    assertEquals(0xff09, sym(KeyEvent.KEYCODE_TAB))
    assertEquals(0xff1b, sym(KeyEvent.KEYCODE_ESCAPE))
    assertEquals(0xffff, sym(KeyEvent.KEYCODE_FORWARD_DEL))
    assertEquals(0xff51, sym(KeyEvent.KEYCODE_DPAD_LEFT))
    assertEquals(0xff52, sym(KeyEvent.KEYCODE_DPAD_UP))
    assertEquals(0xff53, sym(KeyEvent.KEYCODE_DPAD_RIGHT))
    assertEquals(0xff54, sym(KeyEvent.KEYCODE_DPAD_DOWN))
    assertEquals(0xff55, sym(KeyEvent.KEYCODE_PAGE_UP))
    assertEquals(0xff56, sym(KeyEvent.KEYCODE_PAGE_DOWN))
    assertEquals(0xff50, sym(KeyEvent.KEYCODE_MOVE_HOME))
    assertEquals(0xff57, sym(KeyEvent.KEYCODE_MOVE_END))
    assertEquals(0x20, RimeKeys.map(KeyEvent.KEYCODE_SPACE, 0, ' '.code, ' '.code)?.keysym)
  }

  @Test fun modifiers() {
    assertEquals(0xffe1, RimeKeys.map(KeyEvent.KEYCODE_SHIFT_LEFT, 0, 0, 0)?.keysym)
    assertEquals(0xffe2, RimeKeys.map(KeyEvent.KEYCODE_SHIFT_RIGHT, 0, 0, 0)?.keysym)
    assertEquals(0xffe3, RimeKeys.map(KeyEvent.KEYCODE_CTRL_LEFT, 0, 0, 0)?.keysym)
    assertEquals(0xffe5, RimeKeys.map(KeyEvent.KEYCODE_CAPS_LOCK, 0, 0, 0)?.keysym)
    assertEquals(0xffeb, RimeKeys.map(KeyEvent.KEYCODE_META_LEFT, 0, 0, 0)?.keysym)
    assertTrue(RimeKeys.isModifier(KeyEvent.KEYCODE_SHIFT_LEFT))
    assertFalse(RimeKeys.isModifier(KeyEvent.KEYCODE_A))
  }

  @Test fun unmappedKeys() {
    assertNull(RimeKeys.map(KeyEvent.KEYCODE_F1, 0, 0, 0))
    assertNull(RimeKeys.map(KeyEvent.KEYCODE_A, 0, 'é'.code, 'é'.code))
  }

  @Test fun typedText() {
    assertEquals("n", RimeKeys.typedText(0, 'n'.code))
    assertEquals("1", RimeKeys.typedText(KeyEvent.META_SHIFT_ON, '1'.code))
    assertNull(RimeKeys.typedText(KeyEvent.META_ALT_ON, 'n'.code))
    assertNull(RimeKeys.typedText(0, 0))
  }

  @Test fun forChar() {
    assertEquals(RimeKey('n'.code, 0), RimeKeys.forChar('n'))
    assertEquals(RimeKey('N'.code, RimeKeys.SHIFT), RimeKeys.forChar('N'))
    assertNull(RimeKeys.forChar('你'))
  }
}
