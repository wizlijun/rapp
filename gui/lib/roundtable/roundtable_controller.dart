// The round table's data (round-table spec §5, §13; plan Task 16; S4 contract §1–§4): every 3 s the Hosts (chat_ls) and
// the bars (metric_ls); a round that fails keeps what the last one drew. The records go to the hub's canvas_derive, which
// lays the seats out (template roundtable); rapp.seat goes on after; the page gets the difference. Taps and holds on the
// page come back to the page that owns this, never to the page's own words: what a seat is comes from the app's data.
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart' show PlatformException;

import '../canvas/canvas_link.dart';
import '../canvas/canvas_pane.dart';
import '../chat/chat_model.dart';
import '../chat/chat_source.dart';
import '../chat/metric_bar.dart';
import '../l10n/chat/chat_l10n.dart';
import '../l10n/language.dart';
import 'roundtable_scene.dart';
import 'rt_line.dart';
import 'rt_spots.dart';
import 'rt_avatars.dart' show RtPicture;

/// Where the bars over the avatars come from (metric_ls).
typedef RtMetrics = Future<MetricBoard> Function();

ChatL10n _wordsNow() => lookupChatL10n(currentLanguage.locale);

String? _noCall(String _) => null;

bool _no() => false;

Map<String, RtSpot> _noSpots() => const {};

String? _noName(String _) => null;

class RoundtableController extends ChangeNotifier {
  RoundtableController({
    required this.source,
    required this.metrics,
    required this.link,
    required this.pane,
    required this.me,
    required this.theme,
    this.touch = false,
    this.callOf = _noCall,
    this.avatarOf,
    this.ownerFace,
    this.honorRight = _no,
    this.spotsOf = _noSpots,
    this.projectName = _noName,
    this.words = _wordsNow,
    this.clock = DateTime.now,
    this.poll = const Duration(seconds: 3),
    this.timeout = const Duration(seconds: 10),
    this.sourceText = rtSourceText,
    this.onRound,
    this.decorate,
  }) {
    _events = pane.events.listen(_onEvent);
  }

  final ChatSource source;
  final RtMetrics metrics;
  final CanvasLink link;
  final CanvasPane pane;

  /// This device's id: the records are its program's.
  final String me;
  final Map<String, String> Function() theme;
  final bool touch;

  /// How device's Host calls the owner (its profile.call); null when not known.
  final String? Function(String device) callOf;

  /// Each Host's avatar (rt_avatars.dart), by its device and name; null while it is not drawn yet. Null: the seats have
  /// the ring and the mark only.
  final RtPicture? Function(String device, String name)? avatarOf;

  /// The owner's picture (你的头像, rt_avatars.dart rtOwnerPicture), read every draw; null, or none: the owner's seat
  /// has its initial.
  final RtPicture? Function()? ownerFace;
  /// 上位在右手 (prefs.rtHonorRight, spec §5.1), read every draw: the derived ring is mirrored ([rtMirrored]).
  final bool Function() honorRight;

  /// Where the owner put seats by hand (rt-spots), read every draw: those seats are moved there ([rtPlaced]) before the
  /// right hand mirrors the table.
  final Map<String, RtSpot> Function() spotsOf;

  /// A project's name by its id: what a PM's tag on its seat says (PM · rApp); none named, 「PM」.
  final String? Function(String project) projectName;

  /// The scene as derived, before any spot or the right hand: where each seat number sits (排整齐).
  Map<String, Object?>? get laidOut => _base;
  final ChatL10n Function() words;
  final DateTime Function() clock;
  final Duration poll, timeout;

  /// The round table's source (contract §6) when this computer's own files cannot be had (a Pad, an older service).
  final String sourceText;

  /// Called as each round starts: what goes with the table's own refresh (the desk's bubbles, rt_feed.dart), no polling of
  /// its own.
  final void Function()? onRound;

  /// What is put on the scene after rapp.seat, every draw (the desk's bubbles on the summary, rtWithFeed).
  final Map<String, Object?> Function(Map<String, Object?> scene, ChatL10n w)? decorate;

  /// How often the round table's files on this computer (`~roundtable`: the source and templates the person may have
  /// changed, canvas spec §8) are looked at again.
  static const filesEvery = Duration(seconds: 15);

  /// A tap on the page: the rapp.key of what was tapped (`seat:<device>`, `me`, `summary`, `line:<a>:<b>`).
  void Function(String key)? onOpen;

  /// A tap on a faint line between two Hosts (`line:<a>:<b>`), and where the page says it was tapped (rt-line); null: it
  /// goes to [onOpen] like any other.
  void Function(String key, CanvasRect? at)? onLine;

  /// The line whose card is open (its key): drawn plainer than the others while it is (rt-line).
  String? get lineOn => _lineOn;
  set lineOn(String? key) {
    if (_lineOn == key) return;
    _lineOn = key;
    refresh();
  }

  String? _lineOn;

  /// A press held on [key]'s avatar, where the page says it is in its view.
  void Function(String key, CanvasRect r)? onHold;

  /// That press ended (the shell says so).
  void Function(CanvasHoldEnded e)? onHoldEnd;

  /// A press held on [key]'s seat off its avatar (the page's `menu=1`): its menu, where the page says the seat is.
  void Function(String key, CanvasRect r)? onMenu;

  /// [key]'s seat dragged and let go at [r], in the scene's units as shown (mirrored when on the right hand).
  void Function(String key, CanvasRect r)? onPlace;

  late final StreamSubscription<CanvasEvent> _events;
  Timer? _timer;
  bool _opened = false, _disposed = false, _ready = false, _painted = false;
  ChatBoard? _board;
  MetricBoard _metrics = const MetricBoard();
  String? _error;
  String? _holding;
  Map<String, Object?>? _base, _shown;
  String? _sig;

  /// The avatars the seats shown name, by key, and the keys the page has been given (images, kept by the page across
  /// patches): each is sent once, and all again with every set.
  Map<String, RtPicture> _pictures = const {};
  final _sentPictures = <String>{};
  Future<void> _chain = Future.value();

  /// The package of this computer's `~roundtable` files as last read, its digest and when; null: the built-in source.
  Map<String, Object?>? _files;
  String? _digest;
  DateTime? _filesAt;

  /// The Hosts as last fetched; null until one round came back.
  ChatBoard? get board => _board;
  MetricBoard get metricBoard => _metrics;

  /// Why nothing could be fetched yet (the first rounds failed); null once something came.
  String? get error => _error;

  /// What the page shows now, rapp.seat included.
  Map<String, Object?>? get shown => _shown;

  ChatHost? hostOf(String device) => _board?.hosts.where((h) => h.device == device).firstOrNull;

  /// The device whose avatar is held: the other seats are dimmed.
  String? get holding => _holding;
  set holding(String? device) => hold(device);

  /// [device]'s avatar is held ([me]: the owner's own seat was, said to the group with [device] taking it up), or none is.
  void hold(String? device, {bool me = false}) {
    me = me && device != null;
    if (_holding == device && _holdingMe == me) return;
    _holding = device;
    _holdingMe = me;
    refresh();
  }

  bool _holdingMe = false;

  /// Where the card of what a Host asks is in the page's window (the page joins it to the seat); null: no card out, or
  /// not over the page.
  RtCardAt? get card => _card;
  set card(RtCardAt? c) {
    if (_card == c) return;
    _card = c;
    refresh();
  }

  RtCardAt? _card;

  /// Whether [key]'s seat is right of the table's middle; null when it is not drawn.
  bool? onRight(String key) => rtOnRight(_shown, key);

  /// Starts: one round now, then every [poll].
  Future<void> open() async {
    if (_opened || _disposed) return;
    _opened = true;
    await round();
  }

  /// One round: the Hosts and the bars, then what to draw. Tests call it directly.
  Future<void> round() async {
    if (_disposed) return;
    _timer?.cancel();
    onRound?.call();
    try {
      _board = await source.ls().timeout(timeout);
      _error = null;
    } catch (e) {
      if (_board == null) _error = e is ChatException ? e.code : (e is TimeoutException ? 'offline' : '$e');
    }
    if (_disposed) return;
    try {
      _metrics = await metrics().timeout(timeout);
    } catch (_) {
      // The last bars stay.
    }
    if (_disposed) return;
    await _readFiles();
    if (_disposed) return;
    await _draw(derive: true);
    if (_disposed || !_opened) return;
    _timer = Timer(poll, () => unawaited(round()));
  }

  /// Puts rapp.seat on again (the held seat, a profile's call came) without asking anyone.
  void refresh() => unawaited(_draw(derive: true));

  int get _now => clock().millisecondsSinceEpoch ~/ 1000;

  /// This computer's round-table files (canvas_files of `~roundtable`), every [filesEvery]: a source or template the
  /// person changed draws at once. No local service (a Pad), or one that does not know `~roundtable`: the built-in one.
  Future<void> _readFiles() async {
    final local = link.localId;
    final at = _filesAt;
    if (local == null || (at != null && clock().difference(at) < filesEvery)) return;
    _filesAt = clock();
    try {
      final r = await link.files(local, rtScope, rtLocalFile, digest: _digest).timeout(timeout);
      final b = r.bundle;
      if (b != null) {
        _files = b;
        _sig = null;
      }
      _digest = r.digest;
    } catch (_) {
      // What was read before (or the built-in source) stays.
    }
  }

  Future<void> _draw({required bool derive}) => _chain = _chain.then((_) => _drawOnce(derive)).catchError((Object e) {
        debugPrint('rapp: roundtable: $e');
      });

  Future<void> _drawOnce(bool derive) async {
    final b = _board;
    if (b == null || _disposed) {
      _notify();
      return;
    }
    final w = words();
    final call = rtCall(b, callOf, w.rtYou);
    if (derive) {
      final recs = rtRecords(board: b, me: me, call: call, summary: rtSummary(w, b).text, now: _now);
      final sig = rtRecordsSig(recs);
      if (sig != _sig || _base == null) {
        try {
          final r = await link
              .derive(bundle: _files ?? rtBundle(sourceText), records: recs, scope: rtScope, now: _now)
              .timeout(timeout);
          if (_disposed) return;
          _base = r.scene;
          _sig = sig;
        } catch (e) {
          // The last scene stays; the next round tries again.
          debugPrint('rapp: roundtable derive: $e');
        }
      }
    }
    final derived = _base;
    if (derived == null || _disposed) {
      _notify();
      return;
    }
    final placed = rtPlaced(derived, spotsOf());
    final base = honorRight() ? rtMirrored(placed) : placed;
    final pictures = <String, RtPicture>{};
    final pick = avatarOf;
    final owner = ownerFace?.call();
    if (owner != null) pictures[owner.key] = owner;
    var next = rtWithSeats(base, w: w, board: b, metrics: _metrics, call: call, now: clock(), holding: _holding,
        holdingMe: _holdingMe,
        card: _card,
        projectName: projectName,
        owner: owner,
        avatarOf: pick == null
            ? null
            : (h) {
                final p = pick(h.device, h.name);
                if (p != null) pictures[p.key] = p;
                return p;
              });
    // How faint each line between two Hosts is by now (rt-line): again every round, from when its words were sent. Then
    // what the page puts on after (the desk's bubbles, rt-feed). What is shown and what is patched are the same scene.
    next = rtWithLines(next, board: b, now: _now, on: _lineOn);
    if (decorate case final d?) next = d(next, w);
    final prev = _shown;
    _shown = next;
    _pictures = pictures;
    _notify();
    if (!_ready) return;
    if (prev == null || !_painted) return _set();
    final Map<String, Object?> patch;
    try {
      patch = await link.diff(prev, next).timeout(timeout);
    } catch (e) {
      if (_disposed) return;
      return _set();
    }
    if (_disposed) return;
    final images = _unsentPictures();
    if (_emptyPatch(patch) && images.isEmpty) return;
    // The pictures in the same patch as the seats that name them: the page has them when it draws the seats.
    await _call(() => pane.patch(images.isEmpty ? patch : {...patch, 'images': images}));
  }

  /// The avatars the page has not been given yet, as a patch's `images`; taken as given.
  Map<String, Object?> _unsentPictures() {
    final out = <String, Object?>{};
    for (final p in _pictures.values) {
      if (_sentPictures.add(p.key)) out[p.key] = p.answer;
    }
    return out;
  }

  Future<void> _set() async {
    final s = _shown;
    if (s == null || !_ready || _disposed) return;
    _painted = true;
    // The pictures first, all of them (a set of another canvas drops the page's): the page keeps them through the set,
    // which draws the seats with them.
    _sentPictures.clear();
    final images = _unsentPictures();
    if (images.isNotEmpty) {
      final seq = (s['rapp'] as Map?)?['seq'];
      await _call(() => pane.patch({'v': 1, 'seq': seq is int ? seq : 0, 'images': images}));
    }
    await _call(() => pane.set(s, CanvasOpts(theme: theme(), drag: false, touch: touch)));
  }

  /// The app's colours changed.
  Future<void> themeChanged() => _call(() => pane.theme(theme()));

  Future<void> _call(Future<void> Function() f) async {
    if (_disposed) return;
    try {
      await f();
    } on PlatformException catch (e) {
      debugPrint('rapp: roundtable pane: $e');
    }
  }

  void _onEvent(CanvasEvent e) {
    if (_disposed) return;
    switch (e) {
      case CanvasReady():
        _ready = true;
        _painted = false;
        unawaited(_chain = _chain.then((_) => _set()));
      case CanvasDoUrl(:final url):
        switch (CanvasDo.parse(url)) {
          case CanvasDoOpen(:final node, :final at):
            final key = rtKeyOf(_shown, node);
            final line = onLine;
            if (line != null && key.startsWith('line:')) {
              line(key, at);
            } else {
              onOpen?.call(key);
            }
          case CanvasDoHold(:final node, :final r, menu: true):
            onMenu?.call(rtKeyOf(_shown, node), r);
          case CanvasDoHold(:final node, :final r):
            onHold?.call(rtKeyOf(_shown, node), r);
          case CanvasDoPlace(:final node, :final r):
            onPlace?.call(rtKeyOf(_shown, node), r);
          case null:
            break;
        }
      case CanvasHoldEnded():
        onHoldEnd?.call(e);
      default:
        break;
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
    unawaited(_events.cancel());
    onOpen = null;
    onLine = null;
    onHold = null;
    onHoldEnd = null;
    onMenu = null;
    onPlace = null;
    super.dispose();
  }
}

bool _emptyPatch(Map<String, Object?> patch) {
  for (final part in [patch['upsert'], patch['remove']]) {
    if (part is! Map) continue;
    for (final l in part.values) {
      if (l is List && l.isNotEmpty) return false;
    }
  }
  return true;
}
