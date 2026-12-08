// Whether a press on the main window is the one that brings it to the front: it is not meant for what is under it.
import 'package:clock/clock.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart';
import 'package:window_manager/window_manager.dart';

/// The press that brings the window comes before the focus is told, or at most this long after it.
const _withFocus = Duration(milliseconds: 300);

/// Follows the focus of the main window on a computer, where Flutter's view also gets the press that only brings the
/// window to the front.
class WindowFront with WidgetsBindingObserver, WindowListener {
  WindowFront() {
    final s = WidgetsBinding.instance.lifecycleState;
    _active = s == null || _inFront(s);
    WidgetsBinding.instance.addObserver(this);
    windowManager.addListener(this);
  }

  /// The window has the focus, as far as window_manager tells: on macOS it is the app's main window, so a detached
  /// session's window takes it away.
  var _focused = true;

  /// macOS: the app is the active one.
  late bool _active;

  /// When the window last came to the front.
  DateTime? _since;

  /// A press now may only be meant to bring the window to the front.
  bool get pressBrings {
    final since = _since;
    return !(_focused && _active) || (since != null && clock.now().difference(since) < _withFocus);
  }

  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    windowManager.removeListener(this);
  }

  // Elsewhere the state says no more than the window's own events; on Windows it also follows which child window has the
  // keys.
  bool _inFront(AppLifecycleState s) =>
      defaultTargetPlatform != TargetPlatform.macOS || s == AppLifecycleState.resumed;

  void _set({bool? focused, bool? active}) {
    final was = _focused && _active;
    _focused = focused ?? _focused;
    _active = active ?? _active;
    if (!was && _focused && _active) _since = clock.now();
  }

  @override
  void onWindowFocus() => _set(focused: true);

  @override
  void onWindowBlur() => _set(focused: false);

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) => _set(active: _inFront(state));
}
