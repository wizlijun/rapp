// Whether anything gets out of this phone or tablet (phone-offline spec). The app no longer waits for it at launch:
// it opens on the home page with the devices it knows, and this says whether to show 「没有网络」.
import 'dart:async';

import '../mobile_channel.dart' show MobileNet;

class NetWatch {
  NetWatch({required this.net, required this.events, required this.onChange, this.again = const Duration(seconds: 15)});

  /// One system request (the runner's `net`).
  final Future<MobileNet> Function() net;

  /// The runner's events: `pathChanged` looks again.
  final Stream<String> events;

  /// Told the first answer, then each change: true while nothing gets out.
  final void Function(bool noNetwork) onChange;

  /// While nothing gets out, how often it looks again.
  final Duration again;

  StreamSubscription<String>? _sub;
  Timer? _timer;
  bool? _last;
  bool _checking = false, _disposed = false;

  void start() {
    _sub ??= events.where((e) => e == 'pathChanged').listen((_) => unawaited(check()));
    unawaited(check());
  }

  /// Looks now (a change of network, back from Settings): one look at a time.
  Future<void> check() async {
    if (_checking || _disposed) return;
    _checking = true;
    bool blocked;
    try {
      // Only "nothing can get out" (MobileNet.blocked) counts; a timeout or an HTTP error is left to the hub.
      blocked = (await net()).blocked;
    } catch (_) {
      blocked = false; // No answer from the runner: let the hub try for itself.
    } finally {
      _checking = false;
    }
    if (_disposed) return;
    _timer?.cancel();
    _timer = blocked ? Timer(again, () => unawaited(check())) : null;
    if (_last != blocked) {
      _last = blocked;
      onChange(blocked);
    }
  }

  void dispose() {
    _disposed = true;
    _timer?.cancel();
    unawaited(_sub?.cancel());
  }
}
