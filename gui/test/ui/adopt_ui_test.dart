// 交给 Host（接管规格 2026-12-18 §2.1.3、§2.2、§4 第 3 段）：「Host 的人」用同一份样例；接管的卡片挂在 Host 下、标「接管」；
// 卡片「⋯」→「交给 Host」/「从 Host 收回」，灰着带原因；Host 卡片「⋯」→「接管终端…」勾选；没有 adopt 的设备灰着「这台要先升级」；
// 「需要你」不滤掉接管终端的 blocked；停了的出「恢复」；手机首页同样挂在 Host 下。
import 'dart:convert';
import 'dart:io';

import 'package:flutter/gestures.dart' show kSecondaryButton;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/home_model.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/adopt_menu.dart';
import 'package:rapp/ui/crew.dart';
import 'package:rapp/ui/keep_mark.dart' show AdoptMark;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import 'helpers.dart';

/// A row of the shared cases, as `rapp term ls --json` has it.
TermRow _caseRow(Map<String, dynamic> v) => TermRow('${v['id']}', '${v['id']}', 'zsh', null, 1, 0, 1, v['dead'] == true, false,
    by: switch (v['by']) { {'dev': final String d, 'term': final String t} => TermBy(d, t, t), _ => null },
    hostAgent: v['host_agent'] == true,
    adopted: v['adopted'] == true);

/// Presence by hand.
class _State extends MainState {
  _State({required super.hub, required super.data, required super.prefs, super.monitor, super.clock});
  final presence = <String, HostPresence>{};

  @override
  HostPresence? hostPresenceOf(String deviceId) => presence[deviceId];
}

class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);

  void setTerms(TermList l) {
    status = const ServiceStatus(id: 'L1', name: 'Studio', sessions: []);
    localTerms = l;
    notifyListeners();
  }
}

/// One terminal of the fake device: [by] the one that opened it, on [byDev].
class _T {
  _T(this.key, {this.by, this.byDev = 'm1', this.host = false, this.risk = false, this.adopted = false, this.ps});
  final String key;
  final String? by;
  final String byDev;
  final bool host, risk;
  bool adopted;
  final Map<String, dynamic>? ps;
  String get id => 'term:pty:$key';
  Map<String, dynamic> json() => {
        'id': id,
        'name': key,
        'command': 'zsh',
        'panes': 1,
        'attached': 0,
        'activity': 1,
        'shell': true,
        if (by != null) 'by': {'dev': byDev, 'term': 'term:pty:$by', 'name': by},
        if (host) 'host_agent': true,
        if (risk) 'risk': true,
        if (adopted) 'adopted': true,
        'ps': ?ps,
      };
}

void main() {
  test('「Host 的人」：和 Rust 同一份样例', () {
    final f = File('../rust/patrol/testdata/host_people.json');
    final cases = (jsonDecode(f.readAsStringSync()) as Map)['cases'] as List;
    expect(cases.length, greaterThanOrEqualTo(8));
    for (final c in cases.cast<Map<String, dynamic>>()) {
      List<TermRow> rows(String k) => [for (final v in (c[k] as List? ?? const [])) _caseRow(v as Map<String, dynamic>)];
      final got = {for (final e in hostPeople(c['dev'] as String?, rows('rows'), old: rows('old')).entries) e.key: e.value.name};
      final want = {for (final e in (c['want'] as Map).entries) '${e.key}': '${e.value}'};
      expect(got, want, reason: '${c['what']}');
      // One row at a time, with no earlier look: as the whole, for each row that is not only in `old`.
      if ((c['old'] as List? ?? const []).isEmpty) {
        final all = rows('rows');
        for (final r in all) {
          expect(hostWhoseOf(r, all, c['dev'] as String)?.name, want[r.id], reason: '${c['what']} ${r.id}');
          expect(isCrew(r, all, c['dev'] as String), want.containsKey(r.id), reason: '${c['what']} ${r.id}');
        }
      }
    }
  });

  test('列表行带 adopted；本机一行带 adopt，换终端 app 时留着', () {
    final l = termListFromJson({
      'terms': [
        {'id': 'term:pty:a', 'name': 'a', 'adopted': true},
        {'id': 'term:pty:b', 'name': 'b'},
      ],
      'hosts': [
        {'host': null, 'adopt': true},
      ],
    }, 'd1');
    expect([for (final r in l.terms) r.adopted], [true, false]);
    expect(l.own!.adopt, isTrue);
    expect(l.withApps(['Terminal']).own!.adopt, isTrue);
    expect(termListFromJson({'terms': [], 'hosts': [{'host': null}]}, 'd1').own!.adopt, isFalse);
  });

  group('总览', () {
    late FakeTransport t;
    late _State s;
    late _Mon m;
    late Directory tmp;
    late WidgetTester tt;
    var terms = <_T>[];
    var supported = true;
    var refuse = <String, String>{};

    Future<void> flush() => Future<void>.delayed(Duration.zero);

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('adopt_ui_test');
      supported = true;
      refuse = {};
    });
    tearDown(() => tmp.deleteSync(recursive: true));

    Future<void> settle(WidgetTester tester) async {
      await tester.runAsync(() async {
        for (var i = 0; i < 10; i++) {
          await flush();
        }
      });
      await tester.pump();
    }

    Future<void> pumps(WidgetTester tester) async {
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 100));
      }
    }

    Map<String, dynamic> termsEvent(Object? req) => {
          'event': 'terms',
          'req': req,
          'id': 'm1',
          'terms': [for (final x in terms) x.json()],
          'hosts': [
            {
              'host': null,
              'launchers': ['Terminal'],
              if (supported) 'adopt': true,
            },
          ],
        };

    /// m1 with [list], its Host 阿远 on (unless [host] false), its terminals standing as cards.
    Future<void> boot(WidgetTester tester, List<_T> list, {bool host = true}) async {
      tt = tester;
      terms = list;
      tester.view.physicalSize = const Size(1194, 2000);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.resetPhysicalSize);
      addTearDown(tester.view.resetDevicePixelRatio);
      t = FakeTransport();
      t.onSend = (msg) {
        switch (msg['cmd']) {
          case 'hosts':
            t.emit({
              'event': 'hosts',
              'req': msg['req'],
              'hosts': [
                {'id': 'm1', 'name': 'mini'},
              ],
            });
          case 'apps':
            t.emit({'event': 'apps', 'req': msg['req'], 'id': msg['id'], 'path': 'lan', 'apps': []});
          case 'terms':
            t.emit(termsEvent(msg['req']));
          case 'adopt_term':
            final why = refuse[msg['term']];
            if (why != null) {
              t.emit({'event': 'error', 'req': msg['req'], 'error': why});
            } else {
              for (final x in terms) {
                if (x.id == msg['term']) x.adopted = msg['off'] != true;
              }
              t.emit({'event': 'term_adopt', 'req': msg['req'], 'id': msg['id'], 'term': msg['term'], 'adopted': msg['off'] != true});
            }
        }
      };
      m = _Mon();
      s = _State(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), monitor: m, clock: () => DateTime(2026, 12, 18, 12));
      addTearDown(() {
        s.dispose();
        m.dispose();
      });
      await tester.runAsync(() async {
        for (var i = 0; i < 8; i++) {
          await flush();
        }
        s.prefs.termOpen['m1'] = 'text';
        await s.hub!.terms('m1');
      });
      if (host) s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
      s.toggleOverview();
      await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 2000, child: Overview(state: s, monitor: m))));
      await tester.pump();
    }

    Finder slot() => find.byKey(const Key('host-slot-m1'));
    Finder block(String key) => find.byKey(Key('block-m1/term:pty:$key'));
    Finder termCard() => find.byKey(const Key('ov-default-m1/terms:'));
    Rect at(Finder f) => tt.getRect(f);
    Finder markIn(Finder f) => find.descendant(of: f, matching: find.byKey(const Key('adopt-mark')));
    List<Map<String, dynamic>> adoptCmds() => [for (final x in t.sent) if (x['cmd'] == 'adopt_term') x];

    Future<void> openMenu(Finder card) async {
      await tt.tap(card, buttons: kSecondaryButton);
      await pumps(tt);
    }

    /// The menu row 交给 Host / 从 Host 收回 as it shows: its words, whether it takes a tap, its small words.
    (String, bool, String?) adoptRow() {
      final w = tt.widget<InkWell>(find.byKey(adoptMenuKey));
      final label = tt.widget<Text>(find.descendant(of: find.byKey(adoptMenuKey), matching: find.byType(Text)).first).data!;
      final note = find.byWidgetPredicate((x) => x.key is ValueKey<String> && '${(x.key as ValueKey<String>).value}'.startsWith('menu-note-'));
      final words = note.evaluate().isEmpty
          ? null
          : tt.widget<Text>(find.descendant(of: note.first, matching: find.byType(Text))).data;
      return (label, w.onTap != null, words);
    }

    Future<void> closeMenu() async {
      await tt.sendKeyEvent(LogicalKeyboardKey.escape);
      await pumps(tt);
    }

    testWidgets('接管的卡片在 Host 下、标「接管」；没接管的在「终端」下、不标', (tester) async {
      await boot(tester, [_T('h', host: true), _T('a', adopted: true), _T('c', by: 'h'), _T('p')]);
      final host = at(slot()), term = at(termCard());
      expect(at(block('a')).left, host.left + 16);
      expect(at(block('a')).top, lessThan(term.top));
      expect(markIn(block('a')), findsOneWidget);
      // Host 自己开的小弟也在 Host 下，但不标「接管」。
      expect(at(block('c')).top, lessThan(term.top));
      expect(markIn(block('c')), findsNothing);
      expect(at(block('p')).top, greaterThan(term.top));
      expect(markIn(block('p')), findsNothing);
    });

    testWidgets('Host 不在岗：接管的回「终端」组', (tester) async {
      await boot(tester, [_T('h', host: true), _T('a', adopted: true), _T('p')], host: false);
      expect(slot(), findsNothing);
      expect(at(block('a')).top, greaterThan(at(termCard()).top));
      expect(at(block('a')).left, at(termCard()).left + 16);
    });

    testWidgets('本机栏：接管的行从「终端」挪到 Host 下', (tester) async {
      await boot(tester, const []);
      m.setTerms(TermList('local', hosts: const [TermHost(null, adopt: true)], terms: [
        TermRow('term:pty:l7', 'l7', 'zsh', null, 1, 0, 2, false, false, hostAgent: true),
        const TermRow('term:pty:l1', 'l1', 'zsh', null, 1, 0, 1, false, false),
        const TermRow('term:pty:l2', 'l2', 'zsh', null, 1, 0, 3, false, false, adopted: true),
      ]));
      s.presence['L1'] = const HostPresence(HostKind.on, '小明', termId: 'term:pty:l7');
      s.notifyListeners();
      await tester.pump();
      Finder row(String id) => find.byKey(Key('local-term-term:pty:$id'));
      final local = find.byKey(const Key('local-terms'));
      expect(find.descendant(of: local, matching: row('l2')), findsNothing);
      expect(find.descendant(of: local, matching: row('l1')), findsOneWidget);
      expect(at(row('l2')).left, at(find.byKey(const Key('host-slot-L1'))).left + 16);
      expect(markIn(row('l2')), findsOneWidget);
      // 本机行的菜单也有「从 Host 收回」/「交给 Host」（这里的假 hub 不认本机，点不点得动照「外部风险」那一行的规矩，不在这里验）。
      await openMenu(row('l2'));
      expect(adoptRow().$1, '从 Host 收回');
      await closeMenu();
      await openMenu(row('l1'));
      expect((adoptRow().$1, adoptRow().$3), ('交给 Host', null));
    });

    testWidgets('「交给 Host」：发 adopt_term，卡片挂到 Host 下；底部「已交给 阿远 · 撤销」；第一次说关窗会回来', (tester) async {
      await boot(tester, [_T('h', host: true), _T('p')]);
      expect(s.prefs.adoptTold, isFalse);
      await openMenu(block('p'));
      expect(adoptRow(), ('交给 Host', true, null));
      await tester.tap(find.byKey(adoptMenuKey));
      await settle(tester);
      await pumps(tester);
      expect(adoptCmds(), [
        {'cmd': 'adopt_term', 'id': 'm1', 'term': 'term:pty:p', 'off': false, 'req': anything},
      ]);
      expect(at(block('p')).top, lessThan(at(termCard()).top));
      expect(markIn(block('p')), findsOneWidget);
      expect(s.toast?.text, '已交给 阿远');
      expect(s.hint, MainState.adoptCloseWords);
      expect(s.prefs.adoptTold, isTrue);
      // 撤销：发 off。
      s.toast!.undo();
      await settle(tester);
      await pumps(tester);
      expect(adoptCmds().last['off'], isTrue);
      expect(at(block('p')).top, greaterThan(at(termCard()).top));
      expect(s.hint, '已从 Host 收回');
    });

    testWidgets('第二次交不再说关窗', (tester) async {
      await boot(tester, [_T('h', host: true), _T('p'), _T('q')]);
      s.prefs.adoptTold = true;
      s.say('');
      await s.setTermAdopt('m1', 'term:pty:q', on: true);
      expect(s.hint, '');
      expect(s.toast?.text, '已交给 阿远');
      await tester.pump(const Duration(seconds: 6));
      expect(s.toast, isNull, reason: '撤销 lasts 5 seconds');
    });

    testWidgets('「从 Host 收回」发 off，卡片回「终端」', (tester) async {
      await boot(tester, [_T('h', host: true), _T('a', adopted: true)]);
      await openMenu(block('a'));
      expect(adoptRow(), ('从 Host 收回', true, null));
      await tester.tap(find.byKey(adoptMenuKey));
      await settle(tester);
      await pumps(tester);
      expect(adoptCmds().single['off'], isTrue);
      expect(at(block('a')).top, greaterThan(at(termCard()).top));
      expect(markIn(block('a')), findsNothing);
    });

    testWidgets('不能交的灰着带原因：Host 的人、外部风险、别的电脑开的', (tester) async {
      await boot(tester, [
        _T('h', host: true),
        _T('c', by: 'h'),
        _T('a', adopted: true),
        _T('k', by: 'a'),
        _T('r', risk: true),
        _T('f', by: 'x', byDev: 'm2'),
      ]);
      for (final (key, why) in [('c', adoptCrewWord), ('k', adoptCrewWord), ('r', adoptRiskWord), ('f', adoptFarWord)]) {
        await openMenu(block(key));
        expect(adoptRow(), ('交给 Host', false, why), reason: key);
        await closeMenu();
      }
      expect(adoptCmds(), isEmpty);
    });

    testWidgets('Host 不在岗：「交给 Host」灰着「这台的 Host 没在岗」', (tester) async {
      await boot(tester, [_T('h', host: true), _T('p')], host: false);
      await openMenu(block('p'));
      expect(adoptRow(), ('交给 Host', false, adoptNoHostWord));
    });

    testWidgets('设备一行没有 adopt：灰着「这台要先升级」，Host 卡的「接管终端…」也是', (tester) async {
      supported = false;
      await boot(tester, [_T('h', host: true), _T('p')]);
      await openMenu(block('p'));
      expect(adoptRow(), ('交给 Host', false, adoptOldWord));
      await closeMenu();
      await openMenu(slot());
      final row = tester.widget<InkWell>(find.byKey(hostAdoptMenuKey));
      expect(row.onTap, isNull);
      expect(find.text(adoptOldWord), findsOneWidget);
      expect(adoptCmds(), isEmpty);
    });

    testWidgets('服务拒绝：照它的话说；老服务说要先升级', (tester) async {
      await boot(tester, [_T('h', host: true), _T('p'), _T('o')]);
      refuse = {'term:pty:p': '这个终端太老，重启后回不来', 'term:pty:o': 'unknown op'};
      expect(await s.setTermAdopt('m1', 'term:pty:p', on: true), isFalse);
      expect(s.hint, '没交给 Host：这个终端太老，重启后回不来');
      expect(await s.setTermAdopt('m1', 'term:pty:o', on: true), isFalse);
      expect(s.hint, '这台要先升级');
      expect(s.toast, isNull);
      expect(MainState.adoptFailWords('adopt full', on: true), 'Host 已经管着 8 个交过来的终端，先收回一个');
      expect(MainState.adoptFailWords('no host', on: true), '这台的 Host 没在岗');
    });

    testWidgets('Host 卡片「接管终端…」：接管的打勾，能交的可勾，不能交的灰着带原因；勾、取消勾立刻发', (tester) async {
      await boot(tester, [_T('h', host: true), _T('a', adopted: true), _T('p'), _T('c', by: 'h'), _T('r', risk: true)]);
      await openMenu(slot());
      expect(find.descendant(of: find.byKey(hostAdoptMenuKey), matching: find.text('接管终端…')), findsOneWidget);
      await tester.tap(find.byKey(hostAdoptMenuKey));
      await settle(tester);
      await pumps(tester);
      expect(find.byKey(const Key('adopt-picker')), findsOneWidget);
      expect(find.text('交给 阿远 的终端'), findsOneWidget);
      CheckboxListTile tile(String key) => tester.widget<CheckboxListTile>(find.byKey(Key('adopt-pick-term:pty:$key')));
      expect(find.byKey(const Key('adopt-pick-term:pty:h')), findsNothing, reason: 'Host 自己不在列表里');
      expect((tile('a').value, tile('a').onChanged != null), (true, true));
      expect((tile('p').value, tile('p').onChanged != null), (false, true));
      expect((tile('c').value, tile('c').onChanged != null), (false, false));
      expect((tile('r').value, tile('r').onChanged != null), (false, false));
      expect(find.descendant(of: find.byKey(const Key('adopt-pick-term:pty:c')), matching: find.text(adoptCrewWord)), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('adopt-pick-term:pty:r')), matching: find.text(adoptRiskWord)), findsOneWidget);
      await tester.tap(find.byKey(const Key('adopt-pick-term:pty:p')));
      await settle(tester);
      await pumps(tester);
      await tester.tap(find.byKey(const Key('adopt-pick-term:pty:a')));
      await settle(tester);
      await pumps(tester);
      expect([for (final x in adoptCmds()) (x['term'], x['off'])], [('term:pty:p', false), ('term:pty:a', true)]);
      expect((tile('p').value, tile('a').value), (true, false));
      // 在列表里勾的不出「撤销」：列表就是撤销的地方。
      expect(s.toast, isNull);
      await tester.tap(find.byKey(const Key('adopt-picker-done')));
      await pumps(tester);
      expect(find.byKey(const Key('adopt-picker')), findsNothing);
    });
  });

  group('需要你', () {
    late FakeTransport t;
    late HubClient hub;
    late MainState st;

    Future<void> boot() async {
      final tmp = Directory.systemTemp.createTempSync('adopt_needs');
      addTearDown(() => tmp.deleteSync(recursive: true));
      t = FakeTransport();
      hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'm1', 'name': 'mini'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
      addTearDown(st.dispose);
    }

    TermRow r(String id, {String? by, bool host = false, bool adopted = false, String? kind}) => TermRow(
        'term:pty:$id', id, 'zsh', null, 1, 0, 1, false, false,
        hostAgent: host,
        adopted: adopted,
        by: by == null ? null : TermBy('m1', 'term:pty:$by', by),
        ps: host ? null : TermPs('blocked', kind: kind, msg: 'ok?', since: 1, seq: 1));

    Set<String> blockedNeeds() => {for (final n in st.needs) if (n.kind == NeedKind.terminal) n.target};

    test('接管的终端 blocked（哪怕不是要人回答的）进；Host 开的小弟照旧不进', () async {
      await boot();
      hub.termLists['m1'] = TermList('m1', terms: [
        r('h', host: true),
        r('a', adopted: true, kind: 'other'),
        r('k', by: 'a', kind: 'other'),
        r('c', by: 'h', kind: 'other'),
        r('cq', by: 'h', kind: 'permission'),
        r('p', kind: 'other'),
      ]);
      expect(blockedNeeds(), {'term:pty:a', 'term:pty:k', 'term:pty:cq', 'term:pty:p'});
    });

    test('接管的终端停了：出「恢复」那一条', () async {
      await boot();
      hub.termLists['m1'] = TermList('m1', hosts: const [
        TermHost(null, adopt: true, stopped: [TermStopped('term:pty:a', '跑测试', at: 1797526600, n: 3)]),
      ]);
      final n = st.needs.where((n) => n.kind == NeedKind.keptStop).single;
      expect((n.target, n.title), ('term:pty:a', '跑测试'));
      expect(n.text, contains('再点「恢复」'));
    });
  });

  test('手机首页：在干活的接管终端挂在 Host 卡下；它做完、出错不进首页', () {
    TermRow r(String id, String state, {bool host = false, bool adopted = false, bool unread = true}) => TermRow(
        id, id, 'zsh', null, 1, 0, 100, false, unread,
        ps: TermPs(state, since: 1, seq: 1), fg: 'codex', hostAgent: host, adopted: adopted);
    HomeModel build(List<TermRow> rows) => buildHome(
          needs: const [],
          lists: {'A': TermList('A', terms: rows)},
          serviceSessions: const [],
          serviceRows: const [],
          fromService: false,
          offline: const {},
          gotIt: const {},
          deviceName: (id) => 'name-$id',
          sessionKeyOf: (d, t) => '$d/$t',
          termByOf: (d, t) => null,
          parentLives: (_) => true,
          hostCards: const {'A'},
        );
    final m = build([r('h', 'working', host: true), r('a', 'working', adopted: true), r('x', 'working')]);
    expect([for (final w in m.crew['A']!) w.id.split('\n').last], ['a']);
    expect([for (final w in m.working) w.id.split('\n').last], ['x']);
    final done = build([r('h', 'working', host: true), r('a', 'done', adopted: true), r('e', 'error', adopted: true), r('p', 'done')]);
    expect({for (final i in done.items) if (i.termAt != null) i.termAt!.term}, {'p'});
  });
}
