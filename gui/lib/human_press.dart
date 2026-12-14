// 「批准」「允许这一次」「放行」 act only on a person's press (SF-261213-08): rApp never takes a press another
// program made, so the Host cannot approve its own work by clicking for the owner. Where the app can tell (macOS,
// Windows), a press counts only when a pointer went up on the button itself ([HumanPressTarget]) in the last second,
// and the platform saw a real mouse button event in that second with no posted one after it. So an accessibility press
// (AXPress, UI Automation's Invoke), Return or Space on a focused button, and a posted click all count for nothing.
// Elsewhere (iOS, iPadOS, Android, Linux) the app cannot tell, and every press counts.
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

/// What a person reads when a press was not theirs.
const humanPressText = '这里要你亲手点，模拟的点击不算';

/// How recent the pointer up on the button, and the real mouse event behind it, must be.
const humanPressWindow = 1.0;

/// The platform saw a real mouse button event [realAgo] seconds ago, within [humanPressWindow], and no posted one after
/// it ([syntheticAgo], seconds since the last posted one; null for never).
bool isHumanPress({double? realAgo, double? syntheticAgo}) {
  if (realAgo == null || realAgo < 0 || realAgo > humanPressWindow) return false;
  return syntheticAgo == null || syntheticAgo > realAgo;
}

class HumanPress {
  static const _channel = MethodChannel('rapp/input_origin');
  static final _clock = Stopwatch()..start();
  static Duration? _upAt;

  /// Tests: what [check] answers, instead of asking.
  @visibleForTesting
  static Future<bool> Function()? debugCheck;

  /// A pointer went up on a guarded button ([HumanPressTarget]).
  static void notePointerUp() => _upAt = _clock.elapsed;

  /// Whether the press being handled was a person's. True where the platform cannot tell. Where the runner has no
  /// such channel yet (an engine without it, or a Windows build before its hooks), the pointer still has to have gone
  /// up on the button.
  static Future<bool> check() async {
    final override = debugCheck;
    if (override != null) return override();
    final p = defaultTargetPlatform;
    if (kIsWeb || (p != TargetPlatform.macOS && p != TargetPlatform.windows)) return true;
    final up = _upAt;
    _upAt = null;
    if (up == null || (_clock.elapsed - up).inMicroseconds > humanPressWindow * 1e6) return false;
    try {
      final r = await _channel.invokeMapMethod<String, Object?>('recent');
      double? n(Object? v) => v is num ? v.toDouble() : null;
      return isHumanPress(realAgo: n(r?['realAgo']), syntheticAgo: n(r?['syntheticAgo']));
    } on MissingPluginException {
      return true;
    } on PlatformException {
      return false;
    }
  }

  /// [action], only when the press was a person's; else [humanPressText] at the bottom of [context]'s screen.
  static Future<void> guard(BuildContext context, FutureOr<void> Function() action) async {
    final messenger = ScaffoldMessenger.maybeOf(context);
    if (!await check()) {
      messenger?.showSnackBar(const SnackBar(content: Text(humanPressText)));
      return;
    }
    await action();
  }

  /// [action] behind [guard], as a button's callback; null stays null (a disabled button).
  static VoidCallback? only(BuildContext context, FutureOr<void> Function()? action) =>
      action == null ? null : () => guard(context, action);
}

/// Around a guarded button: notes a pointer that went up on it, before the button acts on that up.
class HumanPressTarget extends StatelessWidget {
  const HumanPressTarget({super.key, required this.child});
  final Widget child;

  @override
  Widget build(BuildContext context) =>
      Listener(behavior: HitTestBehavior.translucent, onPointerUp: (_) => HumanPress.notePointerUp(), child: child);
}
