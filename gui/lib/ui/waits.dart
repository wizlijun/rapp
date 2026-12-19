import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show BuildContext;

import '../l10n/ui_m/ui_m_words.dart';

/// One slow thing being waited for: what it is (「正在新建终端…」), on what, since when.
class WaitItem {
  WaitItem._(this.what, this.detail, this.started, this._onCancel);
  final String what;
  final String? detail;
  final DateTime started;
  bool _visible = false;
  Timer? _timer;

  /// Told at once when 取消 gives it up; null for one that cannot be given up.
  final void Function()? _onCancel;
  final _cancel = Completer<void>();

  /// Whether 取消 can give it up.
  bool get cancellable => _onCancel != null;
}

/// A wait given up with 取消 (SF-261213-33): thrown to its caller instead of a result, and nothing is said of it.
class WaitCancelled implements Exception {
  const WaitCancelled();

  @override
  String toString() => uiMNow.waitsCancelled;
}

/// A next step a failure's words offer, as a button under them: 重试, 换一个终端 app, 看诊断.
class WaitAction {
  const WaitAction(this.label, this.run);
  final String label;
  final void Function(BuildContext context) run;
}

/// How the last slow thing that failed ended: its words, whether the device is asking for permission, and the next
/// steps it offers.
class WaitOutcome {
  const WaitOutcome(this.text, {this.asks = false, this.actions = const []});
  final String text;
  final bool asks;
  final List<WaitAction> actions;
}

/// What a wait was won by.
class _Got<T> {
  const _Got(this.value);
  final T value;
}

/// The slow things the app is waiting for, which the wait card shows. One waits only [showAfter] before it shows
/// (a quick one never flashes); a failure's words stay [failFor], a permission ask's [askFor].
class Waits extends ChangeNotifier {
  Waits({
    this.showAfter = const Duration(milliseconds: 300),
    this.failFor = const Duration(seconds: 4),
    this.askFor = const Duration(seconds: 8),
    DateTime Function()? now,
  }) : _now = now ?? clock.now;

  final Duration showAfter, failFor, askFor;
  final DateTime Function() _now;

  /// In the order they started.
  final _items = <WaitItem>[];
  WaitOutcome? _outcome;
  Timer? _outcomeTimer;
  bool _disposed = false;

  /// The ones waited for past [showAfter], oldest first.
  List<WaitItem> get shown => [for (final i in _items) if (i._visible) i];

  WaitOutcome? get outcome => _outcome;

  /// The line under the oldest shown one about the rest: 还有 N 个排队 when they are all the same kind, else
  /// 另有 N 件在等. With nothing shown but an outcome up, it speaks of everything still waiting.
  String? get moreLine {
    final first = shown.firstOrNull ?? (_outcome != null ? _items.firstOrNull : null);
    if (first == null) return null;
    final rest = [for (final i in _items) if (!identical(i, first)) i];
    if (rest.isEmpty) return null;
    final w = uiMNow;
    return rest.every((i) => i.what == first.what) ? w.waitsQueued(rest.length) : w.waitsOthers(rest.length);
  }

  /// Waits for [f] (called right away) under [what]. A failure shows [words] of it (else the error), with the
  /// buttons [next] gives, and is thrown on; [asks] says whether it is a permission prompt on the device.
  ///
  /// With [onCancel], 取消 ([cancelAll]) can give it up: [onCancel] is told at once, the wait ends with
  /// [WaitCancelled] and says nothing; what [f] gives after that is the caller's to deal with.
  Future<T> run<T>(String what, Future<T> Function() f,
      {String? detail,
      String Function(Object e)? words,
      bool Function(Object e)? asks,
      List<WaitAction> Function(Object e)? next,
      void Function()? onCancel}) async {
    final item = WaitItem._(what, detail, _now(), onCancel);
    _items.add(item);
    item._timer = Timer(showAfter, () {
      item._visible = true;
      _notify();
    });
    try {
      final work = f();
      if (onCancel == null) return await work;
      final won = await Future.any<Object?>([work.then<Object?>((v) => _Got<T>(v)), item._cancel.future]);
      if (won is _Got<T>) return won.value;
      unawaited(work.then((_) {}, onError: (Object _) {}));
      throw const WaitCancelled();
    } on WaitCancelled {
      rethrow;
    } catch (e) {
      _show(WaitOutcome(words?.call(e) ?? '$e', asks: asks?.call(e) ?? false, actions: next?.call(e) ?? const []));
      rethrow;
    } finally {
      item._timer?.cancel();
      _items.remove(item);
      _notify();
    }
  }

  /// How many waits 取消 gives up now.
  int get cancellable => _items.where((i) => i.cancellable && !i._cancel.isCompleted).length;

  /// 取消: gives up every wait that can be given up (queued ones too); how many.
  int cancelAll() {
    var n = 0;
    for (final i in [..._items]) {
      if (!i.cancellable || i._cancel.isCompleted) continue;
      i._onCancel!();
      i._cancel.complete();
      n++;
    }
    return n;
  }

  /// Takes the failure's words off the card (one of its buttons was used).
  void dismissOutcome() {
    _outcomeTimer?.cancel();
    _outcome = null;
    _notify();
  }

  void _show(WaitOutcome o) {
    if (_disposed) return;
    _outcome = o;
    _outcomeTimer?.cancel();
    _outcomeTimer = Timer(o.asks || o.actions.isNotEmpty ? askFor : failFor, () {
      _outcome = null;
      _notify();
    });
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    _outcomeTimer?.cancel();
    for (final i in _items) {
      i._timer?.cancel();
    }
    super.dispose();
  }
}
