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
        // A system screen this app opened itself (file picker, share sheet) is not leaving the app: keep the
        // sessions, but not forever (the user may have wandered off).
        if (channel.systemUiActive) {
          _cap?.cancel();
          _cap = Timer(systemUiCap, _goBackground);
        } else {
          _goBackground();
        }
      },
      onShow: () {
        _cap?.cancel();
        _cap = null;
        if (!_away) return;
        _away = false;
        if (_backgrounded) {
          _backgrounded = false;
          unawaited(state.enterForeground());
        }
      },
    );
    // Startup (hub, data dir, assets) takes a while and the lifecycle listener sees only later changes: an app
    // already hidden or paused by now must go to the background at once, or it stays fully online there.
    final now = initial ?? WidgetsBinding.instance.lifecycleState;
    if (now == AppLifecycleState.hidden || now == AppLifecycleState.paused) {
      _away = true;
      _goBackground();
    }
    // The result is back but the app is still hidden (the Activity did not resume): nothing keeps the sessions.
    // On Android onActivityResult runs before onResume, so the reply can reach Dart a moment before the show:
    // wait a short grace for it, and only then go to the background.
    _ui = channel.systemUiEnded.listen((_) {
      if (!_away || _cap == null) return;
      _cap?.cancel();
      _cap = Timer(systemUiGrace, _goBackground);
    });
    _events = channel.events.listen((e) {
      if (e == 'memoryWarning') state.memoryWarning();
      if (e == 'pathChanged') state.netChanged();
    });
    state.addListener(_sync);
    _sync();
  }

  /// How long a hidden app keeps its sessions for a system screen it opened.
  static const systemUiCap = Duration(minutes: 2);

  /// How long a hidden app waits for the show after the system screen's result is back.
  static const systemUiGrace = Duration(seconds: 2);

  final MainState state;
  final MobileChannel channel;
  AppLifecycleListener? _listener;
  StreamSubscription<String>? _events;
  bool? _awake, _active;
  bool _away = false, _backgrounded = false;
  Timer? _cap;
  StreamSubscription<void>? _ui;

  void _goBackground() {
    _cap?.cancel();
    _cap = null;
    _backgrounded = true;
    unawaited(state.enterBackground(begin: channel.beginBackground, end: channel.endBackground));
  }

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
    _cap?.cancel();
    _cap = null;
    unawaited(_ui?.cancel());
    _ui = null;
    _listener?.dispose();
    _listener = null;
    unawaited(_events?.cancel());
    _events = null;
  }
}
