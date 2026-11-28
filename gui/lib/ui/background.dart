// The iPad app going to the background and coming back (iPad spec §9), the screen kept awake while a session
// is live (§9.5) and the system's memory warning. Installed only by main_ios.dart and main_android.dart: desktop never builds one.
import 'dart:async';

import 'package:flutter/widgets.dart';

import '../mobile_channel.dart';
import 'main_state.dart';

/// Makes the lifecycle listener; tests pass one that makes none.
typedef LifecycleListen = AppLifecycleListener? Function({required VoidCallback onHide, required VoidCallback onShow});

/// `onResume` too: an Android Activity rebuilt over the same engine goes from detached straight to resumed,
/// with no `onShow`. [BackgroundWatch] counts a show only after a hide, so the usual hidden → inactive →
/// resumed is still one.
AppLifecycleListener? _listen({required VoidCallback onHide, required VoidCallback onShow}) =>
    AppLifecycleListener(onHide: onHide, onShow: onShow, onResume: onShow);

class BackgroundWatch {
  /// [initial] is for tests; the real one is the binding's current state. Only `hidden` is the background: `inactive` (Control Center, the app switcher's first touch, a call
  /// banner) keeps every session.
  BackgroundWatch({required this.state, required this.channel, LifecycleListen? listen, AppLifecycleState? initial}) {
    _listener = (listen ?? _listen)(
      onHide: () {
        _away = true;
        unawaited(state.enterBackground(begin: channel.beginBackground, end: channel.endBackground));
      },
      onShow: () {
        if (!_away) return;
        _away = false;
        unawaited(state.enterForeground());
      },
    );
    // Startup (hub, data dir, assets) takes a while and the lifecycle listener sees only later changes: an app
    // already hidden or paused by now must go to the background at once, or it stays fully online there.
    final now = initial ?? WidgetsBinding.instance.lifecycleState;
    if (now == AppLifecycleState.hidden || now == AppLifecycleState.paused) {
      _away = true;
      unawaited(state.enterBackground(begin: channel.beginBackground, end: channel.endBackground));
    }
    _events = channel.events.listen((e) {
      if (e == 'memoryWarning') state.memoryWarning();
      if (e == 'pathChanged') state.netChanged();
    });
    state.addListener(_sync);
    _sync();
  }

  final MainState state;
  final MobileChannel channel;
  AppLifecycleListener? _listener;
  StreamSubscription<String>? _events;
  bool? _awake, _active;
  bool _away = false;

  /// The screen stays awake (if 屏幕常亮 is on) and the edge gestures are held while a session is live on
  /// the stage; each is sent only when it changes.
  void _sync() {
    final live = state.stageLive;
    final awake = state.prefs.keepAwake && live;
    if (awake != _awake) {
      _awake = awake;
      unawaited(channel.keepAwake(awake).catchError((Object _) {}));
    }
    if (live != _active) {
      _active = live;
      unawaited(channel.sessionActive(live).catchError((Object _) {}));
    }
  }

  void dispose() {
    state.removeListener(_sync);
    _listener?.dispose();
    _listener = null;
    unawaited(_events?.cancel());
    _events = null;
  }
}
