// The character table's data (iOS spec §6, §7, §12, §14; plan Task 12): every 3 s, while the page is on top and rApp in
// front, the Hosts (`chat ls`) and the bars (`metric ls`) as the hub gives them go to the page as one `rt.feed`; a round
// that fails feeds the last board with what went wrong. Every minute the pictures are asked for again ([CharTableSync]);
// new ones are `rt.packs()`. A tap on a seat opens that Host's chat; the summary goes to the next one waiting.
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart' show PlatformException;

import '../chat/chat_model.dart';
import '../chat/chat_source.dart';
import '../chat/metric_bar.dart';
import '../roundtable/roundtable_controller.dart' show RtMetrics;
import '../roundtable/roundtable_next.dart';
import 'char_table_pane.dart';
import 'feed.dart';
import 'power.dart';
import 'sync.dart';

bool _yes() => true;

String _nothing() => '';

class CharTableController extends ChangeNotifier {
  CharTableController({
    required this.source,
    required this.metrics,
    required this.pane,
    required this.sync,
    required this.pad,
    this.poll = const Duration(seconds: 3),
    this.syncEvery = const Duration(seconds: 60),
    this.timeout = const Duration(seconds: 10),
    this.layWait = const Duration(seconds: 2),
    this.hubUp = _yes,
    this.hubWhy = _nothing,
  }) {
    _events = pane.events.listen(_onEvent);
  }

  final ChatSource source;
  final RtMetrics metrics;
  final CharTablePane pane;
  final CharTableSync sync;

  /// An iPad: more Hosts may move at once.
  final bool pad;
  final Duration poll, syncEvery, timeout;

  /// How long after the page is ready the stand-in table stays at most when no feed has gone yet ([laid]).
  final Duration layWait;

  /// Whether rApp reaches the hub's relay now, and why not: a round that fails says `hub` first.
  final bool Function() hubUp;
  final String Function() hubWhy;

  /// A tap on [device]'s seat, or the summary's next one: its chat opens. Null: nothing opens.
  void Function(String device)? onSeat;

  late final StreamSubscription<CharTableEvent> _events;
  Timer? _timer, _syncTimer, _layTimer;
  bool _opened = false, _disposed = false, _ready = false, _shown = true, _inRound = false, _failed = false;
  bool _laid = false;
  (double, double)? _bar;
  ChatBoard? _board;
  MetricBoard? _metric;
  CharTableError? _error;
  String _message = '';
  String? _focus;
  bool _lowPower = false;
  String _thermal = 'nominal';

  /// The Hosts as last fetched; null until a round came back.
  ChatBoard? get board => _board;

  /// What the last round could not do; null when it went through.
  CharTableError? get error => _error;

  /// The page broke and the shell does not load it again: the page says so until [reopen].
  bool get failed => _failed;

  /// The computer the pictures came from; null: none found yet.
  String? get from => sync.from;

  /// The device whose chat is open over the table.
  String? get focused => _focus;

  bool get isShown => _shown;

  /// The page has drawn the table: it is ready and has had its first feed, or [layWait] went by since it was ready.
  /// Until then the page shows a stand-in table, not a black screen. The probe page counts as laid.
  bool get laid => _laid;

  /// The title's corner reaches [right], [bottom] in the view: told to the page now and each time it is ready.
  void bar(double right, double bottom) {
    if (_disposed || _bar == (right, bottom)) return;
    _bar = (right, bottom);
    if (_ready) _call(() => pane.bar(right, bottom));
  }

  /// Starts: the pictures asked for once, one round now, then every [poll] while shown.
  Future<void> open() async {
    if (_opened || _disposed) return;
    _opened = true;
    _syncTimer = Timer.periodic(syncEvery, (_) {
      if (_shown) unawaited(_sync());
    });
    unawaited(_sync());
    await round();
  }

  /// One round: the Hosts and the bars, then the page fed. Tests call it directly.
  Future<void> round() async {
    if (_disposed || _inRound) return;
    _inRound = true;
    _timer?.cancel();
    _timer = null;
    try {
      CharTableError? error;
      var message = '';
      try {
        _board = await source.ls().timeout(timeout);
      } catch (e) {
        (error, message) = _why(e);
      }
      if (_disposed) return;
      try {
        _metric = await metrics().timeout(timeout);
      } catch (_) {
        // The last bars stay.
      }
      if (_disposed) return;
      _error = error;
      _message = message;
      await _feed();
      _notify();
    } finally {
      _inRound = false;
    }
    if (_disposed || !_opened || !_shown) return;
    _timer = Timer(poll, () => unawaited(round()));
  }

  /// Why a round failed, as the page says it (spec §14): the hub not reached first, then no computer online.
  (CharTableError, String) _why(Object e) {
    if (!hubUp()) return (CharTableError.hub, hubWhy());
    if (sync.online().isEmpty) return (CharTableError.noneOnline, '');
    if (e is TimeoutException) return (CharTableError.timeout, '');
    return (CharTableError.failed, e is ChatException ? e.code : '$e');
  }

  /// The page on top and rApp in front ([on]), or not: rounds and the loop only while it is.
  void shown(bool on) {
    if (_shown == on || _disposed) return;
    _shown = on;
    _pushPower();
    if (_ready) _call(() => pane.visible(on));
    if (!on) {
      _timer?.cancel();
      _timer = null;
    } else if (_opened) {
      unawaited(round());
    }
  }

  /// [device]'s chat is open over the table (null: none): the others dim.
  void focus(String? device) {
    if (_focus == device) return;
    _focus = device;
    if (_ready) _call(() => pane.focus(device));
  }

  /// The page made again after it broke; it is sent everything once it is ready.
  void reopen() {
    if (_disposed) return;
    _failed = false;
    _ready = false;
    _unlay();
    _call(pane.reopen);
    _notify();
  }

  /// The probe page in the same view ([query]: `gl=32`, `wasm=1`, `live=3`), for I0 inside rApp. Debug builds only.
  void probe(String query) {
    if (_disposed) return;
    _ready = false;
    _layTimer?.cancel();
    _laid = true;
    _call(() => pane.probe(query));
    _notify();
  }

  Future<void> _sync() async {
    final SyncResult r;
    try {
      r = await sync.once();
    } catch (_) {
      return;
    }
    if (_disposed) return;
    if (r == SyncResult.updated && _ready) _call(pane.packs);
    _notify();
  }

  Future<void> _feed() async {
    if (!_ready || _disposed) return;
    final b = _board;
    if (b == null && _error == null) return;
    final feed = charTableFeed(board: b ?? const ChatBoard(), metric: _metric, error: _error, message: _message);
    await _callAsync(() => pane.feed(feed));
    if (!_laid && _ready && !_disposed) _lay();
  }

  void _lay() {
    _layTimer?.cancel();
    _laid = true;
    _notify();
  }

  void _unlay() {
    _layTimer?.cancel();
    _laid = false;
  }

  void _pushPower() {
    if (!_ready) return;
    final p = charTablePower(pad: pad, lowPower: _lowPower, thermal: _thermal, shown: _shown);
    _call(() => pane.power(p));
  }

  void _onEvent(CharTableEvent e) {
    if (_disposed) return;
    switch (e) {
      case CharTableReady():
        _ready = true;
        _failed = false;
        _unlay();
        _layTimer = Timer(layWait, _lay);
        if (_bar case (final r, final b)) _call(() => pane.bar(r, b));
        unawaited(_feed());
        _pushPower();
        _call(() => pane.visible(_shown));
        if (_focus case final f?) _call(() => pane.focus(f));
        _notify();
      case CharTableFailed():
        _ready = false;
        _failed = true;
        _unlay();
        _notify();
      case CharTablePowerChanged(:final lowPower, :final thermal):
        _lowPower = lowPower;
        _thermal = thermal;
        _pushPower();
      case CharTableOpen(:final key):
        _open(key);
    }
  }

  /// `seat:<device>`: that Host, if it is at the table; `summary`: the next one waiting, then the ones with news
  /// ([rtNext], as on the round table); anything else, nothing.
  void _open(String key) {
    final b = _board, seat = onSeat;
    if (b == null || seat == null) return;
    if (key == 'summary') {
      if (rtNext(b, after: _focus) case final h?) seat(h.device);
      return;
    }
    if (!key.startsWith('seat:')) return;
    final device = key.substring('seat:'.length);
    if (b.hosts.any((h) => h.device == device)) seat(device);
  }

  void _call(Future<void> Function() f) => unawaited(_callAsync(f));

  Future<void> _callAsync(Future<void> Function() f) async {
    if (_disposed) return;
    try {
      await f();
    } on PlatformException catch (e) {
      debugPrint('rapp: char table: $e');
    }
  }

  void _notify() {
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    _timer?.cancel();
    _syncTimer?.cancel();
    _layTimer?.cancel();
    unawaited(_events.cancel());
    onSeat = null;
    super.dispose();
  }
}
