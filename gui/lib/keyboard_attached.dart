// Whether a hardware keyboard is attached to this iPad / Android device, and from that whether the on-screen
// keyboard is what is up. 直打 (folding the writing panel but keeping the soft keyboard) only applies to the latter.
import 'package:flutter/widgets.dart';

import 'mobile_channel.dart';

/// False until the platform first answers.
final ValueNotifier<bool> keyboardAttached = ValueNotifier(false);

final _watched = Expando<bool>('keyboardAttached');

/// Asks once, then again on every `keyboardChanged`. Idempotent per channel.
Future<void> watchKeyboardAttached(MobileChannel ch) async {
  if (_watched[ch] == true) return;
  _watched[ch] = true;
  Future<void> ask() async {
    try {
      keyboardAttached.value = await ch.hardwareKeyboardAttached();
    } catch (_) {
      keyboardAttached.value = false;
    }
  }

  ch.events.listen((e) {
    if (e == 'keyboardChanged') ask();
  });
  await ask();
}

/// The on-screen keyboard is up: the view is inset at the bottom and no hardware keyboard is attached.
bool softKeyboardUp(BuildContext context) => MediaQuery.viewInsetsOf(context).bottom > 0 && !keyboardAttached.value;
