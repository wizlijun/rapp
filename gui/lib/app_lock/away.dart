// When the app counts as gone away for the app lock (spec §5 离开), and the cover phones and tablets put over the app
// while it is not in front.
import 'dart:async';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../ui/tokens.dart';
import 'app_lock.dart';

/// Tells [AppLock] when the app goes away and when it is back, and runs its wall-clock check.
///
/// Away has reasons, each on or off ([set]): on phones and tablets the app in the background ([lifecycle]); on
/// computers the window minimized or hidden, and the runners' `rapp/system_lock` calls ([listen]): the screen locked,
/// the session switched to another user, the display or the system asleep. The time away runs from the first reason
/// coming on to the last one going off. Every [every] the lock checks the wall clock too (a sleep nobody reported), and
/// asks the hub again while it has had no answer.
class AwayWatch {
  /// [onBack]: called when the last reason goes off (the window restored, the screen or the system awake, the app back
  /// in front), after the lock had its say; the devices are connected again then (SF-261213-25).
  AwayWatch(this.lock, {Duration every = const Duration(seconds: 10), this.onBack}) {
    lock.tick();
    _timer = Timer.periodic(every, (_) {
      lock.tick();
      if (lock.status == null) unawaited(lock.refresh());
    });
  }

  final AppLock lock;
  final VoidCallback? onBack;
  late final Timer _timer;
  final _why = <String>{};

  /// Some reason keeps the app away now (the screen locked, the window out of sight, asleep…).
  bool get away => _why.isNotEmpty;

  /// Whether reason [why] keeps the app away now.
  void set(String why, bool on) {
    final was = _why.isNotEmpty;
    on ? _why.add(why) : _why.remove(why);
    if (!was && _why.isNotEmpty) lock.away();
    if (was && _why.isEmpty) {
      lock.back();
      onBack?.call();
    }
  }

  /// Phones and tablets: hidden or paused is away. Inactive (the app switcher's first touch, a call banner) is not.
  void lifecycle(AppLifecycleState s) => set(
    'app',
    s == AppLifecycleState.hidden ||
        s == AppLifecycleState.paused ||
        s == AppLifecycleState.detached,
  );

  /// Computers: the runner's `away` calls, `{why, on}`.
  void listen([
    MethodChannel channel = const MethodChannel('rapp/system_lock'),
  ]) => channel.setMethodCallHandler((call) async {
    final a = call.arguments;
    if (call.method == 'away' &&
        a is Map &&
        a['why'] is String &&
        a['on'] is bool) {
      set(a['why'] as String, a['on'] as bool);
    }
    return null;
  });

  void dispose() => _timer.cancel();
}

/// Phones and tablets: while the app is not in front its screen is covered in the background colour, so the app
/// switcher never shows a remote screen. Not on a computer ([AppLock.touch] false), where leaving the window in the
/// back is ordinary, nor when the owner chose no lock (「以后再说」).
class AwayCover extends StatefulWidget {
  const AwayCover({super.key, required this.lock, required this.child});

  final AppLock lock;
  final Widget child;

  @override
  State<AwayCover> createState() => _AwayCoverState();
}

class _AwayCoverState extends State<AwayCover> with WidgetsBindingObserver {
  late bool _out = _isOut(WidgetsBinding.instance.lifecycleState);

  static bool _isOut(AppLifecycleState? s) =>
      s != null && s != AppLifecycleState.resumed;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    final out = _isOut(state);
    if (out != _out) setState(() => _out = out);
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.lock,
    child: widget.child,
    builder: (context, child) => Stack(
      fit: StackFit.expand,
      children: [
        child!,
        if (_out && widget.lock.touch && widget.lock.status?.state != 'skipped')
          ColoredBox(
            key: const ValueKey('away-cover'),
            color: RappTokens.of(context).bg,
          ),
      ],
    ),
  );
}
