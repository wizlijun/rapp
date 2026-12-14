// The example canvases (SF-261214-05): three pictures a project with no canvas content shows on its canvas page, to open
// and look at, each marked 示例. They are made here from the canvas's own node kinds (containers, lane heads, cards, what
// people write, edges) and drawn by the same page; nothing is written to the repo or sent to the center, so they stay on
// this device. One that is deleted is remembered in this device's canvas cache and does not come back.
import '../ui/workspace_store.dart' show Project;

/// One example: [id] is what a deletion remembers.
typedef CanvasExample = ({String id, String name, String about});

const canvasExamples = <CanvasExample>[
  (id: 'board', name: '项目看板', about: '待办、在做、做完三列，每张卡片是一件事'),
  (id: 'devices', name: '设备和终端', about: '这个项目用到哪些设备和终端，它们怎么连'),
  (id: 'week', name: '本周计划', about: '一条时间线排这周的事，旁边贴几张便签'),
];

/// Example [id]'s name; null for one that is not an example.
CanvasExample? canvasExample(String id) => canvasExamples.where((e) => e.id == id).firstOrNull;

/// The words on every example's frame and in its note.
const exampleMark = '示例';
const _note = '**这是示例**\n不是你项目里的数据，只在这台设备上看得到。不想要了，回到列表点「删除」。';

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
      'rapp': {'v': 1, 'kind': 'scene', 'from': '$exampleMark/$id', 'at': now},
      'nodes': nodes,
      'edges': edges,
    };

/// Example [id]'s scene for project [project], its times around [now]; null for an id that is not an example.
Map<String, Object?>? exampleScene(String id, {required Project? project, required DateTime now}) => switch (id) {
      'board' => _board(now),
      'devices' => _devices(project),
      'week' => _week(now),
      _ => null,
    };

/// 待办 / 在做 / 做完 with a few cards each.
Map<String, Object?> _board(DateTime now) {
  const f = 'board';
  const lanes = [('todo', '待办'), ('doing', '在做'), ('done', '做完')];
  const cards = {
    'todo': [('写画布的使用说明', '你', null), ('手机上试一遍', 'Host', null)],
    'doing': [('项目里加画布入口', 'Host', 'warn'), ('修登录超时', '你', 'bad')],
    'done': [('定本周目标', '你', 'ok'), ('跑完全量测试', 'Host', 'ok'), ('合进 main', 'Host', 'ok')],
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
      'label': '$exampleMark · 项目看板',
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
    _text('board/note', col * lanes.length + 40, 0, 260, 120, _note, color: '5'),
  ], const []);
}

/// The devices of a project and its terminals, as boxes and lines.
Map<String, Object?> _devices(Project? project) {
  const f = 'devices';
  final name = project?.name ?? '这个项目';
  final nodes = <Map<String, Object?>>[
    {
      'id': f,
      'type': 'group',
      'x': 0,
      'y': 0,
      'width': 900,
      'height': 420,
      'label': '$exampleMark · 设备和终端',
    },
    _text('mac', 40, 60, 220, 80, '**这台电脑**\n$name 的仓库在这里', color: '4'),
    _text('term-code', 340, 40, 220, 70, '**终端 · Claude Code**\n写代码'),
    _text('term-test', 340, 140, 220, 70, '**终端 · 跑测试**\n测试和门禁'),
    _text('center', 40, 260, 220, 80, '**中心服务**\n收 Host 推来的记录', color: '6'),
    _text('phone', 640, 260, 220, 80, '**手机**\n看画布，点卡片进终端', color: '5'),
    _text('pc', 640, 60, 220, 80, '**另一台电脑**\n跑别的系统的门禁'),
    _text('devices/note', 940, 0, 260, 120, _note, color: '5'),
  ];
  final edges = [
    _edge('e1', 'mac', 'term-code', label: '开'),
    _edge('e2', 'mac', 'term-test', label: '开'),
    _edge('e3', 'term-code', 'center', label: '推记录', fromSide: 'bottom', toSide: 'right'),
    _edge('e4', 'phone', 'center', label: '取记录', fromSide: 'left', toSide: 'right'),
    _edge('e5', 'phone', 'term-test', label: '点进终端', fromSide: 'top', toSide: 'right'),
    _edge('e6', 'pc', 'mac', label: '同一个仓库', fromSide: 'bottom', toSide: 'right'),
  ];
  return _scene(f, 0, nodes, edges);
}

/// This week, Monday to Sunday, on a time line; notes beside it.
Map<String, Object?> _week(DateTime now) {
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
    (at(0, 10), '定本周目标', 'ok'),
    (at(1, 15), '画布入口做完', 'ok'),
    (at(2, 11), '真机验收', null),
    (at(3, 16), '发版', null),
    (at(4, 17), '周结', null),
  ];
  return _scene(f, _secs(now), [
    {
      'id': f,
      'type': 'group',
      'x': 0,
      'y': 0,
      'width': width,
      'height': height,
      'label': '$exampleMark · 本周计划',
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
    _text('week/n1', 0, height + 40, 240, 110, '**别忘了**\n周四发版前把全量测试跑完', color: '3'),
    _text('week/n2', 280, height + 40, 240, 110, '**要问的**\n示例画布要不要多几个？', color: '6'),
    _text('week/n3', 560, height + 40, 240, 110, '**下周**\nWindows 上也能看画布', color: '4'),
    _text('week/note', 840, height + 40, 260, 120, _note, color: '5'),
  ], const []);
}
