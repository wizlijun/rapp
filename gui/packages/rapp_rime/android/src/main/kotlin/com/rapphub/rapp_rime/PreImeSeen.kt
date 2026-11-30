package com.rapphub.rapp_rime

/// The key event the pre-IME pass last saw. Android runs that pass only down the focus chain, so a key that comes
/// while nothing in the window has focus (the first one after the app starts, in touch mode) skips it and reaches
/// the normal pass unseen; [PreImeFrame] hands such a key to the built-in input method there.
internal class PreImeSeen {
  private data class Stamp(val time: Long, val code: Int, val action: Int, val repeat: Int)

  private var last: Stamp? = null

  fun saw(time: Long, code: Int, action: Int, repeat: Int) {
    last = Stamp(time, code, action, repeat)
  }

  /// True when this is the event the pre-IME pass saw; it is then forgotten (each event comes this way once).
  fun take(time: Long, code: Int, action: Int, repeat: Int): Boolean {
    val hit = last == Stamp(time, code, action, repeat)
    if (hit) last = null
    return hit
  }
}
