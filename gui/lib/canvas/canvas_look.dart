// How the canvas page looks (canvas spec §18 U22): in the app's theme, or in the system's light or dark look. One choice
// for every canvas, kept in the app's prefs (`canvas_look` in gui.json).

/// The canvas's look: [rapp] follows the app's theme; [light] and [dark] are the system's standard looks.
enum CanvasLook {
  rapp('rApp'),
  light('浅色'),
  dark('深色');

  const CanvasLook(this.label);

  /// Its words in the menu.
  final String label;

  /// The saved name; anything else is [rapp].
  static CanvasLook fromJson(Object? name) => values.firstWhere((l) => l.name == name, orElse: () => rapp);
}
