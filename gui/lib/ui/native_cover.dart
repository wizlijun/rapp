// Whether something the app draws over everything (the lock screen, the countdown before the idle lock) covers the
// window now (canvas plan D, DD2). A native view that sits on top of Flutter (the Windows and Linux canvas) hides
// while it does, or it would show through the lock.
import 'package:flutter/widgets.dart';

class NativeCover extends InheritedWidget {
  const NativeCover({super.key, required this.covered, required super.child});

  final bool covered;

  /// False where there is no [NativeCover] above [context].
  static bool of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<NativeCover>()?.covered ?? false;

  @override
  bool updateShouldNotify(NativeCover old) => old.covered != covered;
}
