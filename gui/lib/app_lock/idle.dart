// The app lock's idle count (spec §5 没操作): what counts as input, and the notice before it locks.
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../l10n/pages/pages_l10n.dart';
import '../l10n/pages/pages_now.dart';
import '../l10n/words.dart';
import '../ui/tokens.dart';
import '../user_input.dart';
import 'app_lock.dart';

/// Tells [lock] about every pointer event (mouse, touch, trackpad, wheel) and key the app gets, and about the input
/// [userInput] reports. Nothing is taken: every event goes on where it went. Returns the undo (once is enough).
VoidCallback watchInput(AppLock lock) {
  void pointer(PointerEvent _) => lock.touched();
  bool key(KeyEvent _) {
    lock.touched();
    return false;
  }

  GestureBinding.instance.pointerRouter.addGlobalRoute(pointer);
  HardwareKeyboard.instance.addHandler(key);
  onUserInput = lock.touched;
  var on = true;
  return () {
    if (!on) return;
    on = false;
    GestureBinding.instance.pointerRouter.removeGlobalRoute(pointer);
    HardwareKeyboard.instance.removeHandler(key);
    if (onUserInput == lock.touched) onUserInput = null;
  };
}

/// The words of the notice; [secs] counts down. In [words]; the app's language now if none.
String idleNoticeText(int secs, [PagesL10n? words]) =>
    (words ?? pagesNow).idleNotice(secs);

/// Over the app while [AppLock.idleNotice] counts down: the screen dims and a box in the middle says when it locks.
/// Only to look at: taps, keys and focus go to the app as before.
class IdleNotice extends StatelessWidget {
  const IdleNotice({super.key, required this.lock});

  final AppLock lock;

  @override
  Widget build(BuildContext context) => ValueListenableBuilder<int?>(
    valueListenable: lock.idleNotice,
    builder: (context, secs, _) {
      if (secs == null) return const SizedBox.shrink();
      final t = RappTokens.of(context);
      final w = context.pagesWords;
      return IgnorePointer(
        key: const ValueKey('idle-notice'),
        child: ColoredBox(
          color: const Color(0x99000000),
          child: Center(
            // Said once as it comes up: the label stays put while the number on screen counts down.
            child: Semantics(
              container: true,
              liveRegion: true,
              label: idleNoticeText(idleWarnLead.inSeconds, w),
              child: ExcludeSemantics(
                child: DecoratedBox(
                  decoration: BoxDecoration(
                    color: t.bg,
                    border: Border.all(color: t.on, width: 2),
                    borderRadius: BorderRadius.circular(8),
                  ),
                  child: Padding(
                    padding: const EdgeInsets.symmetric(horizontal: 28, vertical: 18),
                    child: Text(
                      idleNoticeText(secs, w),
                      textAlign: TextAlign.center,
                      style: TextStyle(color: t.text, fontSize: 18, decoration: TextDecoration.none),
                    ),
                  ),
                ),
              ),
            ),
          ),
        ),
      );
    },
  );
}
