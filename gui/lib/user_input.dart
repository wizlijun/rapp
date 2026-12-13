import 'package:flutter/foundation.dart';

/// Somebody used the app in a way Flutter's own pointer and keyboard events may not carry: input a native window or
/// the runner sent to a remote, the runner's `activity` call, typing on an on-screen keyboard. The app lock's idle
/// count listens ([AppLock.touched]); null when there is no lock.
VoidCallback? onUserInput;

void userInput() => onUserInput?.call();
