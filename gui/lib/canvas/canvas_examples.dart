// The example canvases (SF-261214-05): three pictures a project with no canvas content shows on its canvas page, to open
// and look at, each marked 示例. They are made here from the canvas's own node kinds (containers, lane heads, cards, what
// people write, edges) and drawn by the same page; nothing is written to the repo or sent to the center, so they stay on
// this device. One that is deleted is remembered in this device's canvas cache and does not come back.
import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../ui/workspace_store.dart' show Project;

/// One example: [id] is what a deletion remembers.
typedef CanvasExample = ({String id, String name, String about});

/// The examples, their words in [words] (the app's language when not given).
List<CanvasExample> canvasExamplesIn([PhoneL10n? words]) {
  final w = words ?? phoneWordsNow;
  return [
    (id: 'board', name: w.canvasExampleBoardName, about: w.canvasExampleBoardAbout),
    (id: 'devices', name: w.canvasExampleDevicesName, about: w.canvasExampleDevicesAbout),
    (id: 'week', name: w.canvasExampleWeekName, about: w.canvasExampleWeekAbout),
  ];
}

/// The examples in the app's language.
List<CanvasExample> get canvasExamples => canvasExamplesIn();

/// Example [id]'s name; null for one that is not an example.
CanvasExample? canvasExample(String id, [PhoneL10n? words]) =>
    canvasExamplesIn(words).where((e) => e.id == id).firstOrNull;

/// The words on every example's frame and in its note, in the app's language.
String get exampleMark => phoneWordsNow.canvasExampleMark;

/// The scene's `rapp.from`: what the page compares to know a new picture came (it fits the view then). Not shown, so not
/// translated.
const _fromMark = '示例';

// The page's geometry (gui/pages/src/canvas/layout.ts, rust/canvas/src/derive.rs).
const _pad = 20, _label = 40, _headH = 32, _gap = 12, _cardW = 200, _cardH = 56;

int _secs(DateTime t) => t.millisecondsSinceEpoch ~/ 1000;

Map<String, Object?> _text(String id, int x, int y, int w, int h, String text, {String? color}) => {
      'id': id,
      'type': 'text',
      'x': x,
      'y': y,
      'width': w,
      'height': h,
      'text': text,
      'color': ?color,
    };

Map<String, Object?> _edge(String id, String from, String to, {String? label, String fromSide = 'right', String toSide = 'left'}) =>
    {
      'id': id,
      'fromNode': from,
      'fromSide': fromSide,
      'toNode': to,
      'toSide': toSide,
      'toEnd': 'arrow',
      'label': ?label,
    };

/// A card as derivation draws one: [tone] ok, warn, bad or none.
Map<String, Object?> _card(String frame, String id, int x, int y, String title,
    {String? sub, String? badge, String? tone, int? at}) {
  final words = [?sub, ?badge].join(' · ');
  return {
    'id': '$frame/r/$id',
    'type': 'text',
    'x': x,
    'y': y,
    'width': _cardW,
    'height': _cardH,
    'text': words.isEmpty ? '**$title**' : '**$title**\n$words',
    'color': ?switch (tone) { 'ok' => '4', 'warn' => '3', 'bad' => '1', _ => null },
    'rapp': {
      'v': 1,
      'role': 'card',
      'frame': frame,
      'record': 'example-$id',
      'data': {'title': title, 'sub': ?sub, 'badge': ?badge, 'at': ?at},
      'style': {'tone': ?tone},
    },
  };
}

Map<String, Object?> _scene(String id, int now, List<Map<String, Object?>> nodes, List<Map<String, Object?>> edges) => {
      'rapp': {'v': 1, 'kind': 'scene', 'from': '$_fromMark/$id', 'at': now},
      'nodes': nodes,
      'edges': edges,
    };

/// Example [id]'s scene for project [project], its times around [now], its words in [words] (the app's language when
/// not given); null for an id that is not an example.
Map<String, Object?>? exampleScene(String id, {required Project? project, required DateTime now, PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  return switch (id) {
    'board' => _board(now, w),
    'devices' => _devices(project, w),
    'week' => _week(now, w),
    _ => null,
  };
}

/// The note beside every example.
String _note(PhoneL10n w) => w.canvasExampleNote;

/// 待办 / 在做 / 做完 with a few cards each.
Map<String, Object?> _board(DateTime now, PhoneL10n w) {
  const f = 'board';
  final lanes = [('todo', w.canvasLaneTodo), ('doing', w.canvasLaneDoing), ('done', w.canvasLaneDone)];
  final you = w.canvasExampleYou;
  final cards = <String, List<(String, String, String?)>>{
    'todo': [(w.canvasExampleCardGuide, you, null), (w.canvasExampleCardPhone, 'Host', null)],
    'doing': [(w.canvasExampleCardEntry, 'Host', 'warn'), (w.canvasExampleCardLogin, you, 'bad')],
    'done': [(w.canvasExampleCardGoals, you, 'ok'), (w.canvasExampleCardTests, 'Host', 'ok'), (w.canvasExampleCardMerge, 'Host', 'ok')],
  };
  const col = 240, top = _label + _headH + _gap, step = _cardH + _gap;
  final rows = cards.values.map((l) => l.length).reduce((a, b) => a > b ? a : b);
  final height = top + rows * step + _pad;
  final at = _secs(now);
  final count = cards.values.fold<int>(0, (n, l) => n + l.length);
  return _scene(f, at, [
    {
      'id': f,
      'type': 'group',
      'x': 0,
      'y': 0,
      'width': col * lanes.length,
      'height': height,
      'label': '${w.canvasExampleMark} · ${w.canvasExampleBoardName}',
      'rapp': {
        'v': 1,
        'role': 'frame',
        'template': 'board',
        'data': {'count': count, 'latest': at},
      },
    },
    for (final (i, (v, label)) in lanes.indexed)
      _text('$f/x/$v', i * col, _label, col, _headH, '$label ${cards[v]!.length}')
        ..['rapp'] = {
          'v': 1,
          'role': 'lane',
          'frame': f,
          'axis': 'x',
          'value': v,
          'data': {'label': label, 'count': cards[v]!.length, if (v == 'doing') 'limit': 3},
        },
    for (final (i, (v, _)) in lanes.indexed)
      for (final (j, (title, who, tone)) in cards[v]!.indexed)
        _card(f, '$v-$j', i * col + _pad, top + j * step, title, sub: who, tone: tone),
    _text('board/note', col * lanes.length + 40, 0, 260, 120, _note(w), color: '5'),
  ], const []);
}

/// The devices of a project and its terminals, as boxes and lines.
Map<String, Object?> _devices(Project? project, PhoneL10n w) {
  const f = 'devices';
  final name = project?.name ?? w.canvasExampleThisProject;
  final nodes = <Map<String, Object?>>[
    {
      'id': f,
      'type': 'group',
      'x': 0,
      'y': 0,
      'width': 900,
      'height': 420,
      'label': '${w.canvasExampleMark} · ${w.canvasExampleDevicesName}',
    },
    _text('mac', 40, 60, 220, 80, w.canvasExampleThisComputer(name), color: '4'),
    _text('term-code', 340, 40, 220, 70, w.canvasExampleTermCode),
    _text('term-test', 340, 140, 220, 70, w.canvasExampleTermTest),
    _text('center', 340, 290, 220, 80, w.canvasExampleCenter, color: '6'),
    _text('phone', 640, 290, 220, 80, w.canvasExamplePhone, color: '5'),
    _text('pc', 40, 290, 220, 80, w.canvasExampleOtherComputer),
    _text('devices/note', 940, 0, 260, 120, _note(w), color: '5'),
  ];
  final edges = [
    _edge('e1', 'mac', 'term-code', label: w.canvasExampleEdgeOpens),
    _edge('e2', 'mac', 'term-test', label: w.canvasExampleEdgeOpens),
    _edge('e3', 'term-test', 'center', label: w.canvasExampleEdgeSends, fromSide: 'bottom', toSide: 'top'),
    _edge('e4', 'phone', 'center', label: w.canvasExampleEdgeGets, fromSide: 'left', toSide: 'right'),
    _edge('e5', 'phone', 'term-test', label: w.canvasExampleEdgeEnters, fromSide: 'top', toSide: 'right'),
    _edge('e6', 'pc', 'mac', label: w.canvasExampleEdgeSameRepo, fromSide: 'top', toSide: 'bottom'),
  ];
  return _scene(f, 0, nodes, edges);
}

/// This week, Monday to Sunday, on a time line; notes beside it.
Map<String, Object?> _week(DateTime now, PhoneL10n w) {
  const f = 'week';
  final day = DateTime(now.year, now.month, now.day);
  final monday = day.subtract(Duration(days: day.weekday - DateTime.monday));
  final from = _secs(monday), to = _secs(DateTime(monday.year, monday.month, monday.day + 7));
  const width = 1200, rows = 2;
  const height = _label + rows * (_cardH + _gap) + _pad + 24;
  const lo = _pad, hi = width - _pad - _cardW;
  int x(int t) => lo + ((t - from) * (hi - lo)) ~/ (to - from);
  int at(int d, int h) => _secs(DateTime(monday.year, monday.month, monday.day + d, h));
  final plan = [
    (at(0, 10), w.canvasExampleCardGoals, 'ok'),
    (at(1, 15), w.canvasExampleWeekEntry, 'ok'),
    (at(2, 11), w.canvasExampleWeekDevices, null),
    (at(3, 16), w.canvasExampleWeekRelease, null),
    (at(4, 17), w.canvasExampleWeekReview, null),
  ];
  return _scene(f, _secs(now), [
    {
      'id': f,
      'type': 'group',
      'x': 0,
      'y': 0,
      'width': width,
      'height': height,
      'label': '${w.canvasExampleMark} · ${w.canvasExampleWeekName}',
      'rapp': {
        'v': 1,
        'role': 'frame',
        'template': 'lanes',
        'data': {
          'count': plan.length,
          'latest': plan.last.$1,
          'x': {'axis': 'time', 'from': from, 'to': to, 'scale': 'day'},
        },
      },
    },
    for (final (i, (t, title, tone)) in plan.indexed)
      _card(f, 'w$i', x(t), _label + (i % rows) * (_cardH + _gap), title, tone: tone, at: t),
    _text('week/n1', 0, height + 40, 240, 110, w.canvasExampleNoteRemember, color: '3'),
    _text('week/n2', 280, height + 40, 240, 110, w.canvasExampleNoteAsk, color: '6'),
    _text('week/n3', 560, height + 40, 240, 110, w.canvasExampleNoteNext, color: '4'),
    _text('week/note', 840, height + 40, 260, 120, _note(w), color: '5'),
  ], const []);
}
