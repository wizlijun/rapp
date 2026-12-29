// How hard the character table may work (iOS spec §12): its frame rate, how many of its Hosts move at once, and whether
// everything stands still. From what the phone says of its power and heat, and whether the page is on top. Pure Dart.

/// `rt.power`'s argument: [fps] the frame-rate cap (0: the loop stops), [liveMax] how many Hosts move at once, [still]
/// the breathing and the shadows stop.
typedef CharPower = ({int fps, int liveMax, bool still});

/// How many Hosts move at once, as usual (until the numbers measured in I3 change them).
const charLivePhone = 3, charLivePad = 6;

/// [thermal]: `nominal`, `fair`, `serious` or `critical` (`ProcessInfo.thermalState`), as the shell says it.
/// Not [shown] (another page over it, rApp in the background, the screen locked): the loop stops, the live ones are kept
/// so that nothing has to start again.
CharPower charTablePower({required bool pad, required bool lowPower, required String thermal, required bool shown}) {
  final usual = pad ? charLivePad : charLivePhone;
  final hot = thermal == 'serious' || thermal == 'critical';
  return (
    fps: !shown ? 0 : (lowPower ? 15 : 30),
    liveMax: hot ? 0 : (lowPower ? usual ~/ 2 : usual),
    still: hot,
  );
}

Map<String, Object?> charPowerJson(CharPower p) => {'fps': p.fps, 'liveMax': p.liveMax, 'still': p.still};
