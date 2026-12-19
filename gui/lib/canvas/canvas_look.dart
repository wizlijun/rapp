// How the canvas page looks (canvas spec §18 U22): in the app's theme, or in the system's light or dark look. One choice
// for every canvas, kept in the app's prefs (`canvas_look` in gui.json).
import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';

/// The canvas's look: [rapp] follows the app's theme; [light] and [dark] are the system's standard looks.
enum CanvasLook {
  rapp,
  light,
  dark;

  /// Its words in the menu, in [words] (the app's language when not given). rApp is a name and stays as it is.
  String label([PhoneL10n? words]) {
    final w = words ?? phoneWordsNow;
    return switch (this) {
      CanvasLook.rapp => 'rApp',
      CanvasLook.light => w.canvasLookLight,
      CanvasLook.dark => w.canvasLookDark,
    };
  }

  /// The saved name; anything else is [rapp].
  static CanvasLook fromJson(Object? name) => values.firstWhere((l) => l.name == name, orElse: () => rapp);
}
