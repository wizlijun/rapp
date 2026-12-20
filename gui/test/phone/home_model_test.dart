import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/ui/main_state.dart';

TermRow row(String id, String state,
        {bool unread = false, bool dead = false, int since = 1, int seq = 1, String? kind, String? msg, int? progress, TermBy? by}) =>
    TermRow(id, id, 'zsh', null, 1, 0, 100, dead, unread,
        ps: TermPs(state, kind: kind, msg: msg, since: since, seq: seq, progress: progress), fg: 'codex', by: by);

NeedItem blocked(String dev, String term, int at) =>
    NeedItem(NeedKind.terminal, term, '$term @ $dev：等确认', 1, device: dev, title: term, at: at, askKind: 'permission');

HomeModel build({
  List<NeedItem> needs = const [],
  Map<String, TermList> lists = const {},
  List<(String, Map<String, Object?>)> sessions = const [],
  List<Map<String, Object?>> rows = const [],
  bool fromService = false,
  Set<String> offline = const {},
  Set<String> gotIt = const {},
  TermBy? Function(String device, String term)? termByOf,
  bool? Function(TermBy)? parentLives,
  Set<String> hostCards = const {},
}) =>
    buildHome(
      needs: needs,
      lists: lists,
      serviceSessions: sessions,
      serviceRows: rows,
      fromService: fromService,
      offline: offline,
      gotIt: gotIt,
      deviceName: (id) => 'name-$id',
      sessionKeyOf: (d, t) => '$d/$t',
      termByOf: termByOf ?? (d, t) => lists[d]?.terms.where((r) => r.id == t).firstOrNull?.by,
      parentLives: parentLives ?? (by) => lists[by.dev]?.terms.any((r) => r.id == by.term && !r.dead),
      hostCards: hostCards,
    );

void main() {
  test('a 小弟\'s done and error stay off the home page while the Host lives', () {
    TermRow t(String id, String state, {TermBy? by, bool host = false, bool dead = false}) => TermRow(id, id, 'zsh', null, 1, 0, 100, dead, true,
        ps: TermPs(state, since: 1, seq: 1), fg: 'codex', by: by, hostAgent: host);
    List<TermRow> rows({bool dead = false}) => [
          t('h', 'working', host: true, dead: dead),
          t('d', 'done', by: const TermBy('A', 'h', 'h')),
          t('e', 'error', by: const TermBy('A', 'h', 'h')),
          t('p', 'done'),
        ];
    Set<String> shown(List<TermRow> rs) => {
          for (final i in build(lists: {'A': TermList('A', terms: rs)}).items)
            if (i.termAt != null) i.termAt!.term,
        };
    expect(shown(rows()), {'p'});
    expect(shown(rows(dead: true)), {'d', 'e', 'p'});
  });

  test('an agent\'s words are cleaned and the original kept; a card of rapp is left alone', () {
    TermRow said(String id, String app, String state, String msg) => TermRow(id, id, 'zsh', null, 1, 0, 100, false, true,
        ps: TermPs(state, app: app, msg: msg, since: 1, seq: 1), fg: 'codex');
    final m = build(
      needs: [blocked('A', 'w', 1), blocked('A', 'r', 1)],
      lists: {
        'A': TermList('A', terms: [
          said('w', 'claude-code', 'blocked', '**要改** `/a/b/c/d.txt`'),
          said('r', 'rapp', 'blocked', '**要改** `/a/b/c/d.txt`'),
          said('d', 'claude-code', 'done', '**做完了**'),
          said('p', 'claude-code', 'done', '周报写好了'),
        ]),
      },
    );
    HomeItem of(String term) => m.items.where((i) => i.termAt?.term == term).single;
    expect(of('w').line, '要改 d.txt');
    expect(of('w').raw, '**要改** `/a/b/c/d.txt`');
    expect(of('r').line, '**要改** `/a/b/c/d.txt`');
    expect(of('r').raw, isNull);
    expect(of('d').line, '做完了');
    expect(of('d').raw, '**做完了**');
    expect(of('p').raw, isNull);
  });

  test('a command waiting for approval is shown exactly, never cleaned', () {
    const cmd = 'rm -rf `pwd`/a/b/c';
    TermRow asked(String id) => TermRow(id, id, 'zsh', null, 1, 0, 100, false, true,
        ps: TermPs('blocked', app: 'codex', kind: 'permission', msg: cmd, since: 1, seq: 1, ask: TermAsk('command', cmd, whole: true)), fg: 'codex');
    final m = build(needs: [blocked('A', 'q', 1)], lists: {'A': TermList('A', terms: [asked('q')])});
    final it = m.items.where((i) => i.termAt?.term == 'q').single;
    expect(it.line, cmd);
    expect(it.raw, isNull);
    final s = build(
      needs: [blocked('B', 'z', 1)],
      fromService: true,
      sessions: [
        ('B', {'session': 'z', 'state': 'blocked', 'kind': 'permission', 'app': 'codex', 'msg': cmd, 'seq': 1, 'since': 1, 'at': 1, 'ask': {'kind': 'command', 'text': cmd}}),
      ],
    );
    final sit = s.items.where((i) => i.line.contains('rm -rf')).single;
    expect(sit.line, cmd);
    expect(sit.raw, isNull);
  });

  test('outer spaces and a trailing newline alone give no original', () {
    final m = build(
      needs: [blocked('A', 'w', 1)],
      lists: {'A': TermList('A', terms: [TermRow('w', 'w', 'zsh', null, 1, 0, 100, false, true, ps: TermPs('blocked', app: 'claude-code', msg: '要改 d.txt \n', since: 1, seq: 1), fg: 'codex')])},
    );
    expect(m.items.where((i) => i.termAt?.term == 'w').single.raw, isNull);
  });

  test('the files a terminal handed over are on its waiting, error and done items', () {
    TermRow filed(String id, String state, int files) => TermRow(id, id, 'zsh', null, 1, 0, 100, false, true,
        ps: TermPs(state, since: 1, seq: 1), fg: 'codex', files: files);
    final m = build(
      needs: [blocked('A', 'w', 1)],
      lists: {
        'A': TermList('A', terms: [filed('w', 'blocked', 2), filed('e', 'error', 3), filed('d', 'done', 4), filed('n', 'done', 0)]),
      },
    );
    int? files(HomeKind k, String term) => m.items.where((i) => i.kind == k && i.termAt?.term == term).single.files;
    expect(files(HomeKind.waiting, 'w'), 2);
    expect(files(HomeKind.error, 'e'), 3);
    expect(files(HomeKind.done, 'd'), 4);
    expect(files(HomeKind.done, 'n'), 0);
    expect(m.items.firstWhere((i) => i.kind == HomeKind.waiting).termAt, (device: 'A', term: 'w'));
  });

  test('the Host Agent terminal is marked on its rows; its working row goes where its Host has a card', () {
    TermRow marked(String id, String state, {bool host = true}) => TermRow(id, id, 'zsh', null, 1, 0, 100, false, true,
        ps: TermPs(state, since: 1, seq: 1), fg: 'codex', hostAgent: host);
    HomeModel withCards(Set<String> cards) => build(
      needs: [blocked('A', 'w', 1)],
      hostCards: cards,
      lists: {
        'A': TermList('A', terms: [
          marked('w', 'blocked'),
          marked('e', 'error'),
          marked('d', 'done'),
          marked('k', 'working'),
          marked('o', 'done', host: false),
        ]),
      },
    );
    final m = withCards({'A'});
    bool host(HomeKind k, String term) => m.items.where((i) => i.kind == k && i.termAt?.term == term).single.hostAgent;
    expect([host(HomeKind.waiting, 'w'), host(HomeKind.error, 'e'), host(HomeKind.done, 'd'), host(HomeKind.done, 'o')],
        [true, true, true, false]);
    expect(m.working, isEmpty, reason: 'A\'s Host has its card');
    // No card for A's Host (another device's has one): its working row stays, marked.
    expect(withCards({'B'}).working.single.hostAgent, isTrue);
    expect(withCards({}).working.single.hostAgent, isTrue);
    // From the center service's rows, when there is no list of the device: no card can show for it.
    final s = build(fromService: true, hostCards: {'A'}, sessions: [
      ('B', {'session': 'term:pty:h', 'state': 'working', 'at': 1, 'host_agent': true}),
      ('B', {'session': 'term:pty:o', 'state': 'working', 'at': 1}),
    ]);
    expect(s.working.map((w) => w.hostAgent), unorderedEquals([true, false]));
  });

  test('card groups: a Host\'s crew that work go under its card, out of the working rows', () {
    TermRow t(String id, String state, {TermBy? by, bool host = false, int since = 1}) => TermRow(id, id, 'zsh', null, 1, 0, 100, false, false,
        ps: TermPs(state, since: since, seq: 1), fg: 'codex', by: by, hostAgent: host);
    TermBy of(String id) => TermBy('A', id, id);
    HomeModel at(Set<String> cards, {String c1 = 'working'}) => build(hostCards: cards, lists: {
          'A': TermList('A', terms: [
            t('h', 'working', host: true, since: 1),
            t('c1', c1, by: of('h'), since: 2),
            t('c2', 'working', by: of('c1'), since: 3),
            t('x', 'working', since: 4),
          ]),
        });
    List<(String, int, String?)> rows(List<WorkRow> l) => [for (final w in l) (w.id.split('\n').last, w.depth, w.by)];
    final m = at({'A'});
    expect(rows(m.working), [('x', 0, null)]);
    // One level in under the Host card, what a crew opened one more; no words: the card above says who.
    expect(rows(m.crew['A']!), [('c1', 1, null), ('c2', 2, null)]);
    expect(m.crew['A']!.first.sessionKey, 'A/c1');
    // c1 does not work: c2 is still the Host's (隔一层), one level in, and says who opened it.
    expect(rows(at({'A'}, c1: 'idle').crew['A']!), [('c2', 1, '由 c1 开的')]);
    // No card for A's Host: they work in the rows as before, under the Host's own row.
    final plain = at({});
    expect(plain.crew, isEmpty);
    expect(rows(plain.working), [('h', 0, null), ('c1', 1, null), ('c2', 2, null), ('x', 0, null)]);
  });

  test('order follows H5', () {
    final m = build(
      needs: [
        blocked('A', 't30', 30),
        blocked('A', 't5', 5),
        const NeedItem(NeedKind.device, 'B', 'B 离线', 1, at: 7),
      ],
      lists: {
        'A': TermList('A', terms: [
          row('t30', 'blocked', since: 30),
          row('t5', 'blocked', since: 5),
          row('d', 'done', unread: true, since: 10),
          row('e', 'error', unread: true, since: 20),
        ]),
      },
    );
    expect(m.items.map((i) => i.kind), [HomeKind.waiting, HomeKind.waiting, HomeKind.error, HomeKind.done, HomeKind.device]);
    expect(m.items.take(2).map((i) => i.since), [5, 30]);
  });

  test('a terminal says its name, unless that is only its program', () {
    TermRow named(String id, String name, String state, {String? host, String? app}) => TermRow(
        id, name, 'zsh', host, 1, 0, 100, false, true,
        ps: TermPs(state, since: 1, seq: 1, app: app), fg: 'claude');
    final m = build(
      needs: [blocked('A', 'w', 1), blocked('B', 's', 2)],
      lists: {
        'A': TermList('A', terms: [
          named('w', 'taichi-mori', 'blocked', app: 'claude-code'),
          named('e', 'build', 'error', host: 'box', app: 'claude-code'),
          named('d', 'claude', 'done', app: 'claude-code'),
          named('k', 'night', 'working'),
        ]),
      },
      sessions: [
        ('B', {'session': 's', 'name': 'far', 'app': 'codex', 'state': 'blocked', 'seq': 1, 'since': 2, 'at': 5}),
        ('B', {'session': 'x', 'name': 'codex', 'fg': 'codex', 'state': 'error', 'seq': 1, 'since': 2, 'at': 5}),
        ('B', {'session': 'g', 'name': 'Ghostty', 'app': 'codex', 'src': 'app', 'state': 'error', 'seq': 1, 'since': 3, 'at': 5}),
        ('B', {'session': 'y', 'name': 'long', 'fg': 'codex', 'state': 'working', 'seq': 1, 'since': 2, 'at': 5}),
      ],
      fromService: true,
    );
    expect({for (final i in m.items) i.id: (i.program, i.term)}, {
      'term\nA\nw': ('claude-code', 'taichi-mori'),
      'term\nB\ns': ('codex', 'far'),
      'term\nA\ne': ('claude-code', 'build @box'),
      'term\nB\nx': ('codex', ''),
      'app\nB/g': ('codex', ''),
      'term\nA\nd': ('claude-code', ''),
    });
    expect([for (final w in m.working) (w.program, w.term)], [('claude', 'night'), ('codex', 'long')]);
    expect(m.recentDone.single.term, '');
  });

  test('one terminal one item', () {
    final m = build(
      needs: [blocked('A', 't', 3)],
      lists: {
        'A': TermList('A', terms: [row('t', 'blocked', unread: true)]),
      },
    );
    expect(m.items.map((i) => i.kind), [HomeKind.waiting]);
    expect(m.items.single.id, 'term\nA\nt');
  });

  test('no service: local lists only', () {
    final m = build(
      sessions: [('B', {'session': 's', 'state': 'done', 'seq': 1, 'since': 1, 'at': 5})],
      rows: [
        {'t': 'emit', 'level': 'info', 'text': 'hi', 'eid': 'e1', 'at': 1},
      ],
      fromService: false,
    );
    expect(m.items, isEmpty);
    expect(m.doneUnseen, 0);
  });

  test('service fills devices without a list', () {
    final m = build(
      lists: {
        'A': TermList('A', terms: [row('t', 'idle')]),
      },
      sessions: [
        ('B', {'session': 's', 'state': 'error', 'seq': 2, 'since': 4, 'at': 5, 'msg': 'boom'}),
        ('A', {'session': 'x', 'state': 'done', 'seq': 2, 'since': 4, 'at': 5}),
      ],
      fromService: true,
    );
    expect(m.items.length, 1);
    expect(m.items.single.kind, HomeKind.error);
    expect(m.items.single.device, 'name-B');
    expect(m.items.single.line, 'boom');
  });

  test('the fixed words of opencode from an older device are no message', () {
    for (final (app, line) in [('opencode', goLookLine), ('other', 'Permission needs input')]) {
      final m = build(
        needs: [blocked('B', 's', 3)],
        sessions: [('B', {'session': 's', 'state': 'blocked', 'app': app, 'seq': 2, 'since': 4, 'at': 5, 'msg': 'Permission needs input'})],
        fromService: true,
      );
      expect(m.items.single.line, line);
    }
  });

  test('service session already seen is not shown', () {
    final m = build(
      sessions: [('B', {'session': 's', 'state': 'done', 'seq': 1, 'since': 1, 'at': 5, 'seen': 6})],
      fromService: true,
    );
    expect(m.items, isEmpty);
  });

  test('empty msg gets the go-look line', () {
    final m = build(
      needs: [blocked('A', 't', 3)],
      lists: {
        'A': TermList('A', terms: [row('t', 'blocked', kind: 'permission', msg: ''), row('d', 'done', unread: true, msg: '')]),
      },
    );
    final w = m.items.firstWhere((i) => i.kind == HomeKind.waiting);
    expect(w.line, '它没说要做什么。点上面的字进去看。');
    expect(w.what, '在等确认');
    final d = m.items.firstWhere((i) => i.kind == HomeKind.done);
    expect(d.line, '做完了');
  });

  test('got it hides until seq changes', () {
    TermList list(int seq) => TermList('A', terms: [row('d', 'done', unread: true, seq: seq)]);
    final key = {'term\nA\nd\n3'};
    expect(build(lists: {'A': list(3)}, gotIt: key).items, isEmpty);
    expect(build(lists: {'A': list(4)}, gotIt: key).items.length, 1);
    expect(build(lists: {'A': list(3)}).items.single.gotItKey, 'term\nA\nd\n3');
  });

  test('items without a seq are hidden by id alone', () {
    final m = build(
      needs: [const NeedItem(NeedKind.session, 'B/app', 'App @ B 已断开：网络', 1, at: 7, sessionApp: 'App', sessionWhy: '网络')],
      gotIt: {'session\nB/app'},
    );
    expect(m.items, isEmpty);
  });

  test('counts', () {
    final m = build(
      needs: [blocked('A', 'w1', 1), blocked('A', 'w2', 2), blocked('A', 'w3', 3)],
      lists: {
        'A': TermList('A', terms: [
          row('w1', 'blocked'),
          row('w2', 'blocked'),
          row('w3', 'blocked'),
          for (var i = 0; i < 5; i++) row('k$i', 'working', progress: 40),
          row('d1', 'done', unread: true, since: 100),
          row('d2', 'done', unread: true, since: 300),
          row('d3', 'done', since: 200),
          row('d4', 'done', since: 50),
        ]),
      },
    );
    expect(m.waiting, 3);
    expect(m.working.length, 5);
    expect(m.working.first.progress, 40);
    expect(m.doneUnseen, 2);
    expect(m.recentDone.map((d) => d.id), ['term\nA\nd2', 'term\nA\nd1']);
  });

  test('messages: newest first, after everything before them in H5', () {
    final m = build(
      needs: [blocked('A', 't30', 30), blocked('A', 't5', 5)],
      lists: {
        'A': TermList('A', terms: [row('t30', 'blocked', since: 30), row('t5', 'blocked', since: 5)]),
      },
      fromService: true,
      rows: [
        {'t': 'emit', 'level': 'info', 'text': 'old', 'at': 10, 'eid': 'e1'},
        {'t': 'emit', 'level': 'ask', 'text': 'new', 'at': 40, 'eid': 'e2'},
        {'t': 'emit', 'level': 'info', 'text': 'mid', 'at': 20, 'eid': 'e3'},
      ],
    );
    expect(m.items.map((i) => i.since), [5, 30, 40, 20, 10]);
    expect(m.items.skip(2).map((i) => i.line), ['new', 'mid', 'old']);
  });

  test('messages: only from service, cleared and handled ones leave', () {
    final m = build(
      fromService: true,
      rows: [
        {'t': 'emit', 'level': 'clear', 'key': 'k', 'at': 9, 'eid': 'c'},
        {'t': 'emit', 'level': 'ask', 'key': 'k', 'text': 'plan?', 'at': 5, 'eid': 'e1'},
        {'t': 'emit', 'level': 'info', 'text': 'hi', 'at': 6, 'eid': 'e2', 'handled': true},
        {'t': 'emit', 'level': 'done', 'text': '', 'at': 7, 'eid': 'e3'},
        {'t': 'emit', 'level': 'info', 'text': 'fyi', 'at': 8, 'eid': 'e4'},
      ],
    );
    expect(m.items.map((i) => i.id), ['msg\ne4', 'msg\ne3']);
    expect(m.items.last.line, '做完了');
    expect(m.items.every((i) => i.button == HomeButton.gotIt), isTrue);
  });

  test('seen error does not show', () {
    final m = build(
      lists: {
        'A': TermList('A', terms: [row('e', 'error', unread: false), row('e2', 'error', unread: true)]),
      },
      sessions: [('B', {'session': 's', 'state': 'error', 'seq': 1, 'since': 1, 'at': 5, 'seen': 6})],
      fromService: true,
    );
    expect(m.items.map((i) => i.id), ['term\nA\ne2']);
  });

  test('recent done is unseen only', () {
    final m = build(
      lists: {
        'A': TermList('A', terms: [
          row('d1', 'done', unread: true, since: 100),
          row('d2', 'done', since: 200),
          row('d3', 'done', unread: true, since: 300, seq: 9),
        ]),
      },
      sessions: [
        ('B', {'session': 's1', 'state': 'done', 'seq': 1, 'since': 150, 'at': 150}),
        ('B', {'session': 's2', 'state': 'done', 'seq': 1, 'since': 250, 'at': 250, 'seen': 260}),
      ],
      fromService: true,
      gotIt: {'term\nA\nd3\n9'},
    );
    expect(m.recentDone.map((d) => d.id), ['term\nB\ns1', 'term\nA\nd1']);
    expect(m.doneUnseen, 2);
  });

  test('waiting order uses ps.since, not the first-seen at', () {
    final m = build(
      needs: [blocked('A', 'late', 100), blocked('A', 'early', 100)],
      lists: {
        'A': TermList('A', terms: [row('late', 'blocked', since: 50), row('early', 'blocked', since: 10)]),
      },
    );
    expect(m.items.map((i) => i.id), ['term\nA\nearly', 'term\nA\nlate']);
  });

  test('got it on device and resource returns with a new seq', () {
    NeedItem dev(int seq) => NeedItem(NeedKind.device, 'B', 'B 离线', seq, at: 7);
    NeedItem res(int seq) => NeedItem(NeedKind.resource, 'B\ncpu', 'B cpu 高', seq, device: 'B', title: 'cpu', at: 7);
    final d = build(needs: [dev(1)]).items.single;
    expect(d.gotItKey, 'device\nB\n1');
    expect(build(needs: [dev(1)], gotIt: {d.gotItKey}).items, isEmpty);
    expect(build(needs: [dev(2)], gotIt: {d.gotItKey}).items.length, 1);
    final r = build(needs: [res(1)]).items.single;
    expect(build(needs: [res(1)], gotIt: {r.gotItKey}).items, isEmpty);
    expect(build(needs: [res(2)], gotIt: {r.gotItKey}).items.length, 1);
  });

  test('recent done keeps 3, newest first', () {
    final m = build(
      lists: {
        'A': TermList('A', terms: [for (var i = 1; i <= 5; i++) row('d$i', 'done', unread: true, since: i * 10)]),
      },
    );
    expect(m.doneUnseen, 5);
    expect(m.recentDone.map((d) => d.id), ['term\nA\nd5', 'term\nA\nd4', 'term\nA\nd3']);
  });

  test('buttons', () {
    final m = build(
      needs: [const NeedItem(NeedKind.session, 'B/app', 'App @ B 已断开：网络', 1, at: 3, sessionApp: 'App', sessionWhy: '网络')],
      lists: {
        'A': TermList('A', terms: [row('e', 'error', unread: true)]),
      },
      fromService: true,
      rows: [
        {'t': 'emit', 'level': 'ask', 'text': 'ok?', 'at': 5, 'eid': 'a1'},
        {'t': 'emit', 'level': 'clear', 'key': 'k', 'at': 4, 'eid': 'c'},
        {'t': 'emit', 'level': 'info', 'key': 'k', 'text': 'after', 'at': 6, 'eid': 'i1'},
      ],
    );
    HomeButton of(HomeKind k, [String? id]) => m.items.firstWhere((i) => i.kind == k && (id == null || i.id == id)).button;
    expect(of(HomeKind.error), HomeButton.goLook);
    expect(of(HomeKind.disconnected), HomeButton.reconnect);
    expect(of(HomeKind.message, 'msg\na1'), HomeButton.goLook);
    expect(of(HomeKind.message, 'msg\ni1'), HomeButton.gotIt);
  });

  group('terminals opened by a command', () {
    const boss = TermBy('A', 'boss', 'boss');

    test('what waits keeps its order, and one a command opened has the words', () {
      HomeModel waiting({required bool by}) => build(
            needs: [
              blocked('A', 'boss', 30),
              blocked('A', 'kid', 5),
              blocked('A', 'x', 10),
              const NeedItem(NeedKind.session, 'A/cut', 'cut @ A 已断开：网络', 1, at: 7, sessionApp: 'cut', sessionWhy: '网络'),
              const NeedItem(NeedKind.session, 'A/Safari', 'Safari @ A 已断开：网络', 1, at: 8, sessionApp: 'Safari', sessionWhy: '网络'),
            ],
            lists: {
              'A': TermList('A', terms: [
                row('boss', 'blocked', since: 30),
                row('kid', 'blocked', since: 5, by: by ? boss : null),
                row('x', 'blocked', since: 10),
                row('far', 'error', unread: true, since: 20, by: by ? const TermBy('B', 'boss', 'boss') : null),
                row('lost', 'done', unread: true, since: 15, by: by ? const TermBy('A', 'gone', 'gone') : null),
                row('cut', 'idle', by: by ? boss : null),
              ]),
            },
          );
      final plain = waiting(by: false), m = waiting(by: true);
      expect(m.items.map((i) => i.id), plain.items.map((i) => i.id));
      expect(plain.items.map((i) => i.by), everyElement(isNull));
      // Its parent is in the list too: nothing is nested here, so the words stay.
      expect([for (final i in m.items) (i.id, i.by)], [
        ('term\nA\nkid', '由 boss 开的'),
        ('term\nA\nx', null),
        ('term\nA\nboss', null),
        ('term\nA\nfar', '由 name-B 的 boss 开的'),
        ('term\nA\nlost', '原来由 gone 开的'),
        ('session\nA/cut', '由 boss 开的'),
        ('session\nA/Safari', null),
      ]);
      expect([for (final h in [plain, m]) h.recentDone.single.by], [null, '原来由 gone 开的']);
    });

    List<(String, int, String?)> working(HomeModel m) => [for (final w in m.working) (w.id.split('\n').last, w.depth, w.by)];

    test('one that works is right under the one that opened it', () {
      HomeModel at({required bool by}) => build(lists: {
            'A': TermList('A', terms: [
              row('kid', 'working', since: 1, progress: 40, by: by ? boss : null),
              row('x', 'working', since: 2),
              row('boss', 'working', since: 3),
              row('y', 'working', since: 4),
              row('grandkid', 'working', since: 5, by: by ? const TermBy('A', 'kid', 'kid') : null),
            ]),
          });
      expect(working(at(by: false)), [for (final n in ['kid', 'x', 'boss', 'y', 'grandkid']) (n, 0, null)]);
      final m = at(by: true);
      expect(working(m), [('x', 0, null), ('boss', 0, null), ('kid', 1, null), ('grandkid', 2, null), ('y', 0, null)]);
      final kid = m.working[2];
      expect((kid.program, kid.term, kid.device, kid.since, kid.progress, kid.sessionKey),
          ('codex', 'kid', 'name-A', 1, 40.0, 'A/kid'));
    });

    test('its parent does not work, is gone, or is on another device: in line, with the words', () {
      HomeModel m(List<TermRow> others, {TermBy by = boss, bool? Function(TermBy)? lives}) => build(
            lists: {
              'A': TermList('A', terms: [row('kid', 'working', since: 1, by: by), ...others]),
              'B': TermList('B', terms: [row('boss', 'working', since: 9)]),
            },
            parentLives: lives,
          );
      expect(working(m([row('boss', 'idle')])), [('kid', 0, '由 boss 开的'), ('boss', 0, null)]);
      expect(working(m([])), [('kid', 0, '原来由 boss 开的'), ('boss', 0, null)]);
      // The id is one of A's as well: only its own device's counts.
      expect(working(m([row('boss', 'working', since: 2)], by: const TermBy('B', 'boss', 'boss'))),
          [('kid', 0, '由 name-B 的 boss 开的'), ('boss', 0, null), ('boss', 0, null)]);
      // Known to be gone, though its row is still here.
      expect(working(m([row('boss', 'working', since: 2)], lives: (_) => false)),
          [('kid', 0, '原来由 boss 开的'), ('boss', 0, null), ('boss', 0, null)]);
    });

    test('the parent goes by the name it is handed with', () {
      final m = build(
        needs: [blocked('A', 'w', 1)],
        lists: {
          'A': TermList('A', terms: [
            row('w', 'blocked', by: boss),
            row('k', 'working', by: boss),
            row('boss', 'idle'),
          ]),
        },
        termByOf: (d, t) => t == 'boss' ? null : const TermBy('A', 'boss', '改过的名字'),
      );
      expect(m.items.single.by, '由 改过的名字 开的');
      expect(m.working.single.by, '由 改过的名字 开的');
    });

    test('only the center service knows the terminal: no words', () {
      final m = build(
        needs: [blocked('B', 'w', 1)],
        sessions: [
          ('B', {'session': 'w', 'state': 'blocked', 'seq': 1, 'since': 1, 'at': 5}),
          ('B', {'session': 'e', 'state': 'error', 'seq': 1, 'since': 2, 'at': 5}),
          ('B', {'session': 'k', 'state': 'working', 'seq': 1, 'since': 3, 'at': 5}),
          ('B', {'session': 'boss', 'state': 'working', 'seq': 1, 'since': 4, 'at': 5}),
        ],
        fromService: true,
        termByOf: (d, t) => t == 'boss' ? null : const TermBy('B', 'boss', 'boss'),
      );
      expect([for (final i in m.items) (i.id, i.by)], [('term\nB\nw', null), ('term\nB\ne', null)]);
      expect(working(m), [('k', 0, null), ('boss', 0, null)]);
    });
  });
}
