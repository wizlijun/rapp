package com.rapphub.rapp_rime

/// Where a press went. Its release (and its repeats) go the same way, so Flutter never sees half a key (a
/// modifier stuck down, ⌘/Ctrl shortcuts dead) and the system input method never gets a release on its own.
enum class Way {
  /// Swallowed: the engine took it, or its text was committed through Dart.
  ENGINE,

  /// Handed straight to the Flutter view, past the system input method.
  FLUTTER,

  /// Left to the normal path (system input method, then the view).
  SYSTEM,
}

/// Keeps each key's latest press, by Android key code (`PressLedger` on iOS).
class KeyRoute {
  private val ways = HashMap<Int, Way>()

  /// The way the key's press went, while it is down.
  fun held(code: Int): Way? = ways[code]

  /// A new press of [code] went [way]; replaces whatever an earlier press whose release never came left.
  fun pressed(code: Int, way: Way) {
    ways[code] = way
  }

  /// The way the release goes: its press's, else the normal path. Forgets the key.
  fun released(code: Int): Way = ways.remove(code) ?: Way.SYSTEM

  /// The keyboard went away: no key that is down will come up.
  fun clear() = ways.clear()
}
