import 'dart:async';
import 'dart:convert';

import 'package:flutter/widgets.dart';
import 'package:rapp/embed/composer_editor.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/state/state_link.dart';
import 'package:rapp/state/state_out.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/term/term_model.dart';
import 'package:rapp/term/term_session_port.dart';
import 'package:rapp/term/term_wire.dart';

/// In-memory [ComposerEditor]: the text is [value]; [inserted] logs every `insert`.
class FakeEditor implements ComposerEditor {
  String value = '';
  final inserted = <String>[];
  bool focused = false;

  /// The maxHeight the last [view] was handed.
  double? lastMaxHeight;

  /// A view that is as tall as the maxHeight it is handed (what a native editor does).
  bool selfSizing = false;

  @override
  EditorHandlers? handlers;

  @override
  Widget view(BuildContext context, {required EditorStyle style, required String hint, required double maxHeight}) {
    lastMaxHeight = maxHeight;
    return selfSizing ? SizedBox(key: const Key('fake-editor'), height: maxHeight) : const SizedBox();
  }

  @override
  void focus() => focused = true;

  @override
  void unfocus() => focused = false;

  /// The last [chips] labels.
  Map<int, String> labels = {};

  /// Where [insert] puts text (and moves on past it); null: at the end.
  int? caret;

  @override
  void chips(Map<int, String> labels) => this.labels = Map.of(labels);

  /// What one undo after the last [replaceAll] gives back; null once something else set the text.
  String? undoTo;

  @override
  void setText(String text) {
    value = text;
    undoTo = null;
  }

  @override
  void replaceAll(String text) {
    undoTo = value;
    value = text;
  }

  @override
  void insert(String text) {
    inserted.add(text);
    final at = caret;
    if (at == null) {
      value += text;
    } else {
      value = value.replaceRange(at, at, text);
      caret = at + text.length;
    }
  }

  @override
  void removeMark(int mark) {
    final at = value.indexOf(String.fromCharCode(mark));
    if (at < 0) return;
    undoTo = value;
    value = value.replaceRange(at, at + 1, '');
    if (caret case final c? when c > at) caret = c - 1;
  }

  /// [value] with each labelled mark shown as `[label]`.
  String get shown => String.fromCharCodes(value.codeUnits.expand((u) {
        final l = labels[u];
        return l == null ? [u] : '[$l]'.codeUnits;
      }));

  @override
  Future<String> read() async => value;

  @override
  bool get isEmpty => value.isEmpty;

  @override
  Future<String> take() async {
    final v = value;
    value = '';
    return v;
  }

  @override
  void dispose() {}
}

/// In-memory stand-in for the rapp-hub process.
class FakeTransport implements HubTransport {
  final _out = StreamController<String>();
  final sent = <Map<String, dynamic>>[];
  final rawSent = <String>[];
  void Function(Map<String, dynamic> cmd)? onSend;
  bool closed = false;

  @override
  Stream<String> get lines => _out.stream;

  @override
  void send(String line) {
    rawSent.add(line);
    final m = jsonDecode(line) as Map<String, dynamic>;
    sent.add(m);
    onSend?.call(m);
  }

  /// Pretend the hub wrote [m] to stdout.
  void emit(Map<String, dynamic> m) => _out.add(jsonEncode(m));

  void emitRaw(String line) => _out.add(line);

  /// Pretend the hub process exited.
  Future<void> die() => _out.close();

  @override
  Future<void> close() async {
    closed = true;
  }
}

/// The in-app hub's one slot (rust/hub-ffi `start_hub`): a start while the last hub is still open is refused,
/// like rapp_hub_start's -1. [fail] makes every start throw.
class FakeHubSlot {
  final started = <FakeTransport>[];
  Object? fail;

  FakeTransport start() {
    if (fail case final e?) throw e;
    if (started.isNotEmpty && !started.last.closed) throw HubException('hub 已经在运行');
    final t = FakeTransport();
    started.add(t);
    return t;
  }
}

/// In-memory stand-in for the runner's `rapp/session` channel: records every call with its
/// channel arguments and lets a test play runner events.
class FakeSessionPort extends SessionPort {
  /// What `clipboard_active` said, in order.
  final clipboardCalls = <Map<String, Object?>>[];
  bool inlineNative = false;
  final nativeCalls = <(String, Map<String, Object?>)>[];
  @override
  bool get supportsInlineNativeComposer => inlineNative;
  @override
  void nativeHostNotice(Object sid, {required int epoch, required String text,
      required List<Map<String, String>> actions}) =>
      nativeCalls.add(('host_notice', {'sid': sid, 'epoch': epoch, 'text': text, 'actions': actions}));
  @override
  void nativeComposerInsert(Object sid, String? text, List<BlockChip> blocks) =>
      nativeCalls.add(('composer_insert', {'sid': sid, 'text': text, 'blocks': blocks}));
  @override
  void nativeComposerOptions(Object sid, {required bool allowed, required bool compose,
      required double scale, Map<String, Object> style = const {}}) =>
      nativeCalls.add(('composer_options', {'sid': sid, 'allowed': allowed, 'compose': compose, 'scale': scale, ...style}));
  final calls = <(String, Map<String, Object?>)>[];
  final _events = StreamController<SessionEvent>.broadcast(sync: true);

  /// When set, `start` throws it.
  Object? startError;

  /// When set, `start` waits for it to complete first.
  Completer<void>? startGate;
  int doubleClickMs = 500;

  /// What `composer_paste` and `composer_attach` answer (a runner `PasteResult` map).
  Map<String, Object?>? pasteReply;

  /// What `fetch_clip` answers; null means `{copy: <next number>}`. [fetchError] is thrown instead.
  Map<String, Object?>? fetchReply;
  Object? fetchError;
  bool copyLocalReply = true;

  /// What `pin_save` and `pin_load` answer; null means null.
  Map<String, Object?>? pinSaveReply;
  Map<String, Object?>? pinLoadReply;
  bool revealReply = true;
  int _nextCopy = 1;

  @override
  Stream<SessionEvent> get events => _events.stream;

  /// Pretend the runner sent [e].
  void emit(SessionEvent e) => _events.add(e);

  @override
  Future<Object?> invoke(String method, Map<String, Object?> args) async {
    // Which session is in use goes to its own list: it follows every change of the stage (SF-261212-04).
    if (method == 'clipboard_active') {
      clipboardCalls.add(args);
      return null;
    }
    calls.add((method, args));
    if (method == 'init') return {'doubleClickMs': doubleClickMs};
    if (method == 'start' && startGate != null) await startGate!.future;
    if (method == 'start' && startError != null) throw startError!;
    if (method == 'composer_paste' || method == 'composer_attach') return pasteReply;
    if (method == 'fetch_clip') {
      if (fetchError != null) throw fetchError!;
      return fetchReply ?? {'copy': _nextCopy++};
    }
    if (method == 'pin_save') return pinSaveReply;
    if (method == 'pin_load') return pinLoadReply;
    if (method == 'copy_local') return copyLocalReply;
    if (method == 'reveal') return revealReply;
    return null;
  }
}

/// A terminal port that never touches the network: records calls, and the test sets the model and panes.
class FakeTermSessionPort extends TermSessionPort {
  FakeTermSessionPort({super.source, super.pasted});

  final calls = <(String, Map<String, Object?>)>[];
  final models = <Object, TermModel>{};
  final paneLists = <Object, List<TermPane>>{};
  final _owned = <Object>{};

  /// Pretend the worker made [sid] a terminal session with [panes].
  void seed(Object sid, {List<TermPane> panes = const [], TermModel? model}) {
    _owned.add(sid);
    paneLists[sid] = panes;
    models[sid] = model ?? TermModel();
  }

  /// Pretend a runner event.
  void play(SessionEvent e) => emit(e);

  /// The port's own writing-panel events go into [calls] too, as `composer`, in the order they are made.
  @override
  void emit(SessionEvent e) {
    if (e is ComposerStateEvent) {
      calls.add(('composer', {'sid': e.sid, 'sending': e.sending, 'sent': e.done?.sent, 'failure': e.done?.failure}));
    }
    super.emit(e);
  }

  @override
  Future<Object?> invoke(String method, Map<String, Object?> args) async {
    calls.add((method, args));
    final sid = args['sid'];
    if (sid == null) return null;
    if (method == 'start') seed(sid, panes: paneLists[sid] ?? const [], model: models[sid]);
    if (method == 'close') _owned.remove(sid);
    return null;
  }

  @override
  bool owns(Object sid) => _owned.contains(sid);
  @override
  TermModel? model(Object sid) => models[sid];
  @override
  List<TermPane> panes(Object sid) => paneLists[sid] ?? const [];
  @override
  TermPane? pane(Object sid, int window) => panes(sid).where((p) => p.number == window).firstOrNull;
  @override
  void view(Object sid, int window, int cols, int rows, {bool fit = false}) {
    calls.add(('view', {'sid': sid, 'window': window, 'cols': cols, 'rows': rows, 'fit': fit}));
    lastCols = cols;
    lastRows = rows;
  }

  /// What [paste] answers (null: it went in).
  String? pasteReply;

  /// The pane in view; null: it is not told.
  String? inView;
  @override
  String? paneInView(Object sid) => inView;

  @override
  void sendKeys(Object sid, List<String> keys, {String? pane}) => calls.add(('keys', {'sid': sid, 'keys': keys}));
  @override
  void type(Object sid, String text) => calls.add(('type', {'sid': sid, 'text': text}));
  @override
  void wheel(Object sid, int x, int y, int lines) =>
      calls.add(('wheel', {'sid': sid, 'x': x, 'y': y, 'lines': lines}));
  /// When set, [paste] answers when it completes instead of with [pasteReply].
  Completer<String?>? pasteWait;

  @override
  Future<String?> paste(Object sid, String data, {bool enter = false, String? pane}) async {
    calls.add(('paste', {'sid': sid, 'data': data, 'enter': enter, 'pane': ?pane}));
    final w = pasteWait;
    return w == null ? pasteReply : w.future;
  }

  @override
  void fetchHistory(Object sid) => calls.add(('fetchHistory', {'sid': sid}));
}

/// A [StateSync] the test drives by hand: set the fields, then `notifyListeners()`. It never connects.
class FakeStateSync extends StateSync {
  FakeStateSync(String localDir) : super(localDir: localDir, find: () async => null, out: FakeStateOut());

  @override
  FakeStateOut get out => super.out as FakeStateOut;

  List<Map<String, Object?>> _desks = [];
  @override
  List<Map<String, Object?>> get desks => _desks;
  set desks(List<Map<String, Object?>> v) => _desks = v;

  /// The device names the center service gives, by device id.
  final centerNames = <String, String>{};
  @override
  String? deviceName(String id) => centerNames[id];

  /// The center service renamed device [id]: listeners hear of it, as a `device` push does.
  void rename(String id, String name) {
    centerNames[id] = name;
    notifyListeners();
  }

  @override
  String? fpOf(String deviceId) {
    for (final e in ids.entries) {
      if (e.value == deviceId) return e.key;
    }
    return null;
  }

  StateStatus _status = StateStatus.off;
  List<Map<String, Object?>> _rows = [];
  int _outage = 0;

  @override
  StateStatus get status => _status;
  @override
  set status(StateStatus v) => _status = v;
  @override
  List<Map<String, Object?>> get rows => _rows;
  @override
  set rows(List<Map<String, Object?>> v) => _rows = v;
  @override
  int get outage => _outage;
  @override
  set outage(int v) => _outage = v;

  /// Device ids by fingerprint.
  final Map<String, String> ids = {};

  /// Queue rows (by `eid`) that count as unseen.
  final Set<String> freshEids = {};

  @override
  String? idOf(String fp) => ids[fp];

  /// Session rows by `fp\nid`.
  final Map<String, Map<String, Object?>> sessions = {};

  /// What [sessionRows] gives: each session row with its device's id.
  List<(String, Map<String, Object?>)> sessionList = [];
  @override
  Iterable<(String, Map<String, Object?>)> get sessionRows => sessionList;

  @override
  Map<String, Object?>? session(String fp, String id) => sessions['$fp\n$id'];

  @override
  bool fresh(Map<String, Object?> row) => freshEids.contains(row['eid']);

  /// What the app told the service, without any network.
  final List<(String, String)> seenCalls = [];
  int pauseCalls = 0;
  int refreshCalls = 0;

  @override
  void markSeen(String deviceId, String session) => seenCalls.add((deviceId, session));
  @override
  void pause() => pauseCalls++;
  /// Runs inside [refresh], to see what had happened by then.
  void Function()? onRefresh;

  @override
  Future<void> refresh() async {
    refreshCalls++;
    onRefresh?.call();
  }

  void push() => notifyListeners();
}

/// A [StateOut] that records what it is told and sends nothing.
class FakeStateOut extends StateOut {
  final List<(String, String?, String, AppReport?)> reports = [];
  final List<List<Map<String, Object?>>> desksSet = [];
  final List<(String?, String?)> mes = [];
  int attaches = 0;
  int detaches = 0;

  @override
  void setMe(String? fp, String? device) => mes.add((fp, device));
  @override
  void report({required String fp, String? id, required String session, required AppReport? now}) =>
      reports.add((fp, id, session, now));
  @override
  void setDesk(List<Map<String, Object?>> sessions) => desksSet.add(sessions);
  @override
  void attach(StateLink link, Map<String, Object?> snapshot) => attaches++;
  @override
  void detach() => detaches++;
}

/// A device's empty text terminals as `clean_terms` and `clean_undo` answer them (term-clean spec §7.2), from the hub
/// or, as `term_clean_app` and `term_clean_undo_app`, from this machine's service. A look finds [terms] (live, by id)
/// and [saved] (by key); a close closes those asked for, leaving the ones in [busy] (ids or keys), which have work by
/// then; an undo brings back what was closed and taken. [error]: what every clean is refused with (`unknown op`: an
/// old device). Every clean and undo asked is in [asked].
class FakeClean {
  List<Map<String, Object?>> terms = [];
  List<Map<String, Object?>> saved = [];
  Set<String> busy = {};
  String? error;
  final asked = <Map<String, dynamic>>[];

  static const _cleans = {'clean_terms', 'term_clean_app'}, _undos = {'clean_undo', 'term_clean_undo_app'};

  /// The closes asked for (not the looks).
  List<Map<String, dynamic>> get closes => [for (final m in asked) if (_cleans.contains(m['cmd']) && m['dry'] != true) m];

  /// The undos asked for.
  List<Map<String, dynamic>> get undos => [for (final m in asked) if (_undos.contains(m['cmd'])) m];

  /// The answer to [m] (`{'error': …}` when refused), recorded; null when [m] is no clean or undo.
  Map<String, dynamic>? reply(Map<String, dynamic> m) {
    final cmd = m['cmd'];
    if (!_cleans.contains(cmd) && !_undos.contains(cmd)) return null;
    asked.add(m);
    if (error != null) return {'error': error};
    if (_undos.contains(cmd)) {
      final keys = {...(m['keys'] as List? ?? const [])};
      return {
        'reopened': [for (final f in terms) if (keys.contains(f['key'])) {'key': f['key'], 'id': f['id']}],
        'restored': [for (final f in saved) if (keys.contains(f['key'])) {'key': f['key']}],
        'failed': [],
      };
    }
    if (m['dry'] == true) return {'dry': true, 'terms': terms, 'saved': saved};
    final ids = {...(m['terms'] as List? ?? const [])}, keys = {...(m['keys'] as List? ?? const [])};
    final live = [for (final f in terms) if (ids.contains(f['id'])) f];
    final gone = [for (final f in saved) if (keys.contains(f['key'])) f];
    bool isBusy(Map<String, Object?> f) => busy.contains(f['id']) || busy.contains(f['key']);
    return {
      'dry': false,
      'closed': [for (final f in live) if (!isBusy(f)) f],
      'forgot': [for (final f in gone) if (!isBusy(f)) f],
      'skipped': [for (final f in [...live, ...gone]) if (isBusy(f)) {...f, 'why': 'busy'}],
    };
  }

  /// Answers [m] on [t] as the hub would when it is a clean or an undo; false for anything else.
  bool answer(FakeTransport t, Map<String, dynamic> m) {
    if (m['cmd'] != 'clean_terms' && m['cmd'] != 'clean_undo') return false;
    final r = reply(m)!;
    if (r['error'] != null) {
      t.emit({'event': 'error', 'req': m['req'], 'error': r['error']});
    } else {
      t.emit({...r, 'event': m['cmd'] == 'clean_undo' ? 'terms_unclean' : 'terms_clean', 'req': m['req'], 'id': m['id']});
    }
    return true;
  }
}
