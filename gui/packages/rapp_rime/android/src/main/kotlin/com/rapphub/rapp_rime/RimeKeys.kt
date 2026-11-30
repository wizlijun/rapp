package com.rapphub.rapp_rime

import android.view.KeyEvent

/// Pure key translation (Android key code + meta state → X11 keysym + Rime mask), the same table as iOS's
/// `RimeKeyMap`. Only compile-time constants of `KeyEvent` are used, so it runs in JVM unit tests.
data class RimeKey(val keysym: Int, val mask: Int)

object RimeKeys {
  const val SHIFT = 1 shl 0
  const val LOCK = 1 shl 1
  const val CONTROL = 1 shl 2
  const val ALT = 1 shl 3
  const val SUPER = 1 shl 26
  const val RELEASE = 1 shl 30

  /// X11 `XK_VoidSymbol`: a key no processor binds (`ChordPolicy`).
  const val VOID_SYMBOL = 0xffffff

  /// Modifiers that make a press a shortcut, not text.
  private const val CHORD_META = KeyEvent.META_CTRL_ON or KeyEvent.META_ALT_ON or KeyEvent.META_META_ON

  private val modifierKeys = mapOf(
    KeyEvent.KEYCODE_SHIFT_LEFT to 0xffe1, KeyEvent.KEYCODE_SHIFT_RIGHT to 0xffe2,
    KeyEvent.KEYCODE_CTRL_LEFT to 0xffe3, KeyEvent.KEYCODE_CTRL_RIGHT to 0xffe4,
    KeyEvent.KEYCODE_CAPS_LOCK to 0xffe5,
    KeyEvent.KEYCODE_ALT_LEFT to 0xffe9, KeyEvent.KEYCODE_ALT_RIGHT to 0xffea,
    KeyEvent.KEYCODE_META_LEFT to 0xffeb, KeyEvent.KEYCODE_META_RIGHT to 0xffec,
  )

  private val specials = mapOf(
    KeyEvent.KEYCODE_DEL to 0xff08, KeyEvent.KEYCODE_TAB to 0xff09, KeyEvent.KEYCODE_ENTER to 0xff0d,
    KeyEvent.KEYCODE_NUMPAD_ENTER to 0xff8d, KeyEvent.KEYCODE_ESCAPE to 0xff1b,
    KeyEvent.KEYCODE_FORWARD_DEL to 0xffff, KeyEvent.KEYCODE_MOVE_HOME to 0xff50,
    KeyEvent.KEYCODE_DPAD_LEFT to 0xff51, KeyEvent.KEYCODE_DPAD_UP to 0xff52,
    KeyEvent.KEYCODE_DPAD_RIGHT to 0xff53, KeyEvent.KEYCODE_DPAD_DOWN to 0xff54,
    KeyEvent.KEYCODE_PAGE_UP to 0xff55, KeyEvent.KEYCODE_PAGE_DOWN to 0xff56,
    KeyEvent.KEYCODE_MOVE_END to 0xff57, KeyEvent.KEYCODE_SPACE to 0x20,
  )

  fun mask(meta: Int): Int {
    var r = 0
    if (meta and KeyEvent.META_SHIFT_ON != 0) r = r or SHIFT
    if (meta and KeyEvent.META_CAPS_LOCK_ON != 0) r = r or LOCK
    if (meta and KeyEvent.META_CTRL_ON != 0) r = r or CONTROL
    if (meta and KeyEvent.META_ALT_ON != 0) r = r or ALT
    if (meta and KeyEvent.META_META_ON != 0) r = r or SUPER
    return r
  }

  /// [unicode]: `KeyEvent.getUnicodeChar(meta)`; [plainUnicode]: the same with only Shift and Caps Lock kept,
  /// used while Control, Alt or Meta is held (they turn most letters into nothing).
  fun map(keyCode: Int, meta: Int, unicode: Int, plainUnicode: Int): RimeKey? {
    val m = mask(meta)
    (modifierKeys[keyCode] ?: specials[keyCode])?.let { return RimeKey(it, m) }
    val chord = meta and CHORD_META != 0
    val sym = printable(if (chord) plainUnicode else unicode) ?: return null
    return RimeKey(sym, m)
  }

  fun isModifier(keyCode: Int): Boolean = keyCode in modifierKeys

  /// The text a press types, when it types plain printable ASCII; null with Control, Alt or Meta held.
  fun typedText(meta: Int, unicode: Int): String? {
    if (meta and CHORD_META != 0) return null
    return printable(unicode)?.toChar()?.toString()
  }

  /// The key for one character type-to-compose held back (no key code, only the text): printable ASCII,
  /// upper case with Shift.
  fun forChar(c: Char): RimeKey? {
    val code = printable(c.code) ?: return null
    return RimeKey(code, if (c in 'A'..'Z') SHIFT else 0)
  }

  private fun printable(unicode: Int): Int? {
    val u = unicode and COMBINING_ACCENT.inv()
    return u.takeIf { it in 0x20..0x7e }
  }

  /// `KeyCharacterMap.COMBINING_ACCENT` (a constant; the class itself is not available in unit tests).
  private const val COMBINING_ACCENT = 0x80000000.toInt()
}
