// Whether something the app draws over everything (the lock screen, the countdown before the idle lock) covers the
// window now (canvas plan D, DD2). A native view that sits on top of Flutter (the Windows and Linux canvas) hides
// while it does, or it would show through the lock.
import 'package:flutter/widgets.dart';

class NativeCover extends InheritedWidget {
  const NativeCover({super.key, required this.covered, required super.child});

  final bool covered;

  /// False where there is no [NativeCover] above [context].
  static bool of(BuildContext context) => context.dependOnInheritedWidgetOfExactType<NativeCover>()?.covered ?? false;

  /// Covers [child] while [covered], and while anything above covers it: an inner [NativeCover] on its own would
  /// uncover what an outer one (the lock) covers.
  static Widget also({Key? key, required bool covered, required Widget child}) => Builder(
        key: key,
        builder: (context) => NativeCover(covered: covered || of(context), child: child),
      );

  @override
  bool updateShouldNotify(NativeCover old) => old.covered != covered;
}
