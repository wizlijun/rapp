import 'dart:io';

import 'package:flutter/foundation.dart' show debugDefaultTargetPlatformOverride;
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/controls.dart' show DashedOutline;
import 'package:rapp/ui/host_settings_page.dart' show HostSettingsPage;
import 'package:rapp/ui/host_slot.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/overview_model.dart' show WallFilter;
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/workspace_store.dart' show AppRef;

import '../fakes.dart';
import 'helpers.dart';

/// Presence by hand; the opens a tap asks for, recorded.
class _State extends MainState {
  _State({required super.hub, required super.data, required super.prefs, super.port, super.monitor});
  final presence = <String, HostPresence>{};
  final opened = <String>[];

  @override
  HostPresence? hostPresenceOf(String deviceId) => presence[deviceId];

  @override
  Future<void> openOrSwitch(String id, String app, String appName, {bool tagCurrentProject = true}) {
    opened.add('$id/$app');
    return super.openOrSwitch(id, app, appName, tagCurrentProject: tagCurrentProject);
  }
}

class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);
  final fronted = <String>[];

  void setTerms(TermList l) {
    status = const ServiceStatus(id: 'L1', name: 'Studio', sessions: []);
    localTerms = l;
    notifyListeners();
  }

  @override
  Future<void> termFront(String term) async => fronted.add(term);
}

TermRow _row(String id, {bool host = false, bool waiting = false}) => TermRow(id, id.substring(9), 'zsh', null, 1, 0, 1, false, false,
    hostAgent: host, ps: waiting ? const TermPs('blocked', kind: 'permission', msg: 'ok?', since: 1, seq: 1) : null);

void main() {
  late FakeTransport t;
  late _State s;
  late _Mon m;
  late Directory tmp;
  var sid = 0;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() => tmp = Directory.systemTemp.createTempSync('host_slot_test'));
  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> boot(WidgetTester tester, {List<String> apps = const []}) async {
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    t = FakeTransport();
    sid = 0;
    t.onSend = (msg) {
      if (msg['cmd'] == 'hosts') {
        t.emit({
          'event': 'hosts', 'req': msg['req'],
          'hosts': [
            {'id': 'm1', 'name': 'mini'},
          ],
        });
      } else if (msg['cmd'] == 'apps') {
        t.emit({'event': 'apps', 'req': msg['req'], 'id': msg['id'], 'path': 'lan', 'apps': []});
      } else if (msg['cmd'] == 'open') {
        t.emit({'event': 'opened', 'sid': ++sid, 'id': msg['id'], 'app': msg['app'], 'path': 'lan', 'port': 5000 + sid, 'token': 'tk', 'req': msg['req']});
      }
    };
    m = _Mon();
    s = _State(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), monitor: m);
    addTearDown(() {
      s.dispose();
      m.dispose();
    });
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
      s.hub!.termLists['m1'] = TermList('m1',
          hosts: const [TermHost(null, launchers: ['Terminal'])],
          terms: [_row('term:pty:a'), _row('term:pty:h', host: true)]);
      for (final a in apps) {
        final p = a.split('/');
        s.openOrSwitch(p[0], p[1], p[1]);
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      }
    });
    s.opened.clear();
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 700, child: Overview(state: s, monitor: m))));
    await tester.pump();
  }

  void localTerms({bool waiting = false}) {
    // Ten here, the Host the 7th.
    m.setTerms(TermList('local', terms: [for (var i = 1; i <= 10; i++) _row('term:pty:l$i', host: i == 7, waiting: waiting && i == 7)]));
    s.presence['L1'] = const HostPresence(HostKind.on, '小明', termId: 'term:pty:l7');
  }

  Finder slot(String id) => find.byKey(Key('host-slot-$id'));
  // The open card menu's rows, top to bottom.
  List<Key?> menuRows(WidgetTester tester) => [
        for (final w in tester.widgetList<InkWell>(
            find.descendant(of: find.byKey(const Key('card-menu')), matching: find.byType(InkWell))))
          w.key,
      ];
  // Over the Host's avatar: 17.5 in from the card's left edge, half way down.
  Offset avatarOf(WidgetTester tester, String id) {
    final r = tester.getRect(slot(id));
    return Offset(r.left + 17.5, r.center.dy);
  }
  Finder inSlot(String id, Finder f) => find.descendant(of: slot(id), matching: f);

  test('pick_host_keeps_order', () {
    final got = pickHost(['a', 'H', 'b', 'c'], (x) => x == 'H');
    expect(got.host, 'H');
    expect(got.rest, ['a', 'b', 'c']);
    final none = pickHost(['a', 'b'], (x) => x == 'H');
    expect(none.host, isNull);
    expect(none.rest, ['a', 'b']);
  });

  testWidgets('local_host_first', (tester) async {
    await boot(tester);
    localTerms();
    s.notifyListeners();
    await tester.pump();
    expect(slot('L1'), findsOneWidget);
    expect(inSlot('L1', find.text('小明')), findsOneWidget);
    expect(tester.getTopLeft(slot('L1')).dy,
        lessThan(tester.getTopLeft(find.byKey(const Key('local-term-term:pty:l1'))).dy));
    // Nine left: six show, three fold, and the Host is in none of them.
    final more = find.byKey(const Key('column-local-more'));
    expect(find.descendant(of: more, matching: find.text('还有 3 个')), findsOneWidget);
    s.openColumnMore('local', true);
    await tester.pump();
    expect(find.byKey(const Key('local-term-term:pty:l10')), findsOneWidget, reason: 'unfolded');
    expect(find.byKey(const Key('local-term-term:pty:l7')), findsNothing);
    expect(find.text('l7'), findsNothing);
    // Asked for, the slot takes it (it scrolls there and clears the ask).
    s.revealCard('host-slot-L1', device: 'L1');
    await tester.pump();
    await tester.pump();
    expect(s.revealing.value, isNull);
    await tester.pump(const Duration(seconds: 2));
  });

  testWidgets('local_host_tap_fronts', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    try {
      await boot(tester);
      localTerms();
      s.notifyListeners();
      await tester.pump();
      await tester.tap(slot('L1'));
      await tester.pump();
      expect(m.fronted, ['term:pty:l7']);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  testWidgets('host_first_in_scope', (tester) async {
    await boot(tester);
    localTerms();
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('L1', 'term:pty:l1', 'l1'));
    s.switchProject(a.id);
    await tester.pump();
    expect(slot('L1'), findsOneWidget);
    expect(find.byKey(const Key('local-term-term:pty:l1')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('column-local-other')), matching: find.text('其他 8')), findsOneWidget);
  });

  testWidgets('host_hidden_by_count_filter', (tester) async {
    await boot(tester);
    localTerms();
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    s.notifyListeners();
    await tester.pump();
    expect(slot('L1'), findsOneWidget);
    expect(slot('m1'), findsOneWidget);
    s.toggleWallFilter(WallFilter.streaming);
    await tester.pump();
    expect(find.byWidgetPredicate((w) => '${w.key}'.contains('host-slot-')), findsNothing);
  });

  testWidgets('remote_host_before_defaults', (tester) async {
    await boot(tester);
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    s.notifyListeners();
    await tester.pump();
    expect(slot('m1'), findsOneWidget);
    expect(inSlot('m1', find.text('阿远')), findsOneWidget);
    expect(tester.getTopLeft(slot('m1')).dy,
        lessThan(tester.getTopLeft(find.byKey(const Key('ov-default-m1/terms:'))).dy));
    await tester.tap(slot('m1'));
    await tester.pump();
    expect(s.opened, ['m1/term:pty:h']);
  });

  testWidgets('remote_open_host_entry_moves', (tester) async {
    await boot(tester, apps: ['m1/term:pty:a', 'm1/term:pty:h']);
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    s.notifyListeners();
    await tester.pump();
    expect(find.byKey(const Key('block-m1/term:pty:h')), findsOneWidget);
    expect(inSlot('m1', find.byKey(const Key('block-m1/term:pty:h'))), findsOneWidget);
    expect(find.byKey(const Key('block-m1/term:pty:a')), findsOneWidget);
    expect(inSlot('m1', find.byKey(const Key('block-m1/term:pty:a'))), findsNothing);
    // Its 「⋯」: 设置… first, 下岗… last, and no projects part (it follows its device's column) even with a project.
    s.createProject('甲');
    await tester.pump();
    await tester.tap(find.byKey(const Key('more-block-m1/term:pty:h')));
    await tester.pumpAndSettle();
    expect(menuRows(tester).first, const Key('host-menu-settings'));
    // 下岗…, then 退出 last as on every card (SF-261215-01).
    expect([...menuRows(tester)].sublist([...menuRows(tester)].length - 2), const [Key('host-menu-retire'), Key('menu-quit')]);
    expect(find.text('设置…'), findsOneWidget);
    expect(find.text('下岗…'), findsOneWidget);
    expect(find.text('显示在'), findsNothing);
  });

  // The card's frame colour: its border, or the dashed outline of a card not open here.
  Color frame(WidgetTester tester, String id) {
    final dashed = find.descendant(
        of: slot(id),
        matchRoot: true,
        matching: find.byWidgetPredicate((w) => w is CustomPaint && w.foregroundPainter is DashedOutline));
    if (dashed.evaluate().isNotEmpty) {
      return ((tester.widget<CustomPaint>(dashed.first)).foregroundPainter! as DashedOutline).color;
    }
    final box = find.descendant(
        of: slot(id),
        matchRoot: true,
        matching: find.byWidgetPredicate(
            (w) => w is Container && w.decoration is BoxDecoration && (w.decoration! as BoxDecoration).border is Border));
    return ((tester.widget<Container>(box.first).decoration! as BoxDecoration).border! as Border).top.color;
  }

  testWidgets('waiting_host_frame_accent_local_and_remote_rows', (tester) async {
    await boot(tester);
    localTerms();
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    s.notifyListeners();
    await tester.pump();
    final tk = RappTokens.of(tester.element(slot('L1')));
    expect(inSlot('L1', find.byKey(const Key('host-card-bar'))), findsNothing);
    expect(inSlot('m1', find.byKey(const Key('host-card-bar'))), findsNothing);
    expect(frame(tester, 'L1'), tk.line);
    expect(frame(tester, 'm1'), tk.line);
    // 等你: the border takes the warning colour, on 本机's row card and on another device's card not open here.
    localTerms(waiting: true);
    s.hub!.termLists['m1'] = TermList('m1',
        hosts: const [TermHost(null, launchers: ['Terminal'])],
        terms: [_row('term:pty:a'), _row('term:pty:h', host: true, waiting: true)]);
    s.notifyListeners();
    await tester.pump();
    expect(frame(tester, 'L1'), tk.accent);
    expect(frame(tester, 'm1'), tk.accent);
    // The 本机 column's other rows keep their plain frame.
    final plain = tester.widget<Container>(find.byKey(const Key('local-term-term:pty:l1')));
    expect(((plain.decoration! as BoxDecoration).border! as Border).top.color, tk.line);
  });

  testWidgets('avatar_opens_the_terminal', (tester) async {
    await boot(tester);
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    s.notifyListeners();
    await tester.pump();
    expect(find.byKey(const Key('host-card-avatar-m1')), findsNothing);
    expect(find.bySemanticsLabel('阿远 的设置'), findsNothing);
    await tester.tapAt(avatarOf(tester, 'm1'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(s.opened, ['m1/term:pty:h'], reason: 'the avatar is the card: the terminal opens');
    expect(find.byType(HostSettingsPage), findsNothing);
  });

  testWidgets('avatar_on_open_host_entry', (tester) async {
    await boot(tester, apps: ['m1/term:pty:h', 'm1/term:pty:a']);
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    s.notifyListeners();
    await tester.pump();
    expect(s.currentKey, isNot('m1/term:pty:h'));
    await tester.tapAt(avatarOf(tester, 'm1'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    expect(s.currentKey, 'm1/term:pty:h');
    expect(find.byType(HostSettingsPage), findsNothing);
  });

  testWidgets('long_press_host_menu_settings_first', (tester) async {
    await boot(tester);
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    s.notifyListeners();
    await tester.pump();
    await tester.longPress(slot('m1'));
    await tester.pumpAndSettle();
    expect(menuRows(tester).first, const Key('host-menu-settings'));
    // 下岗…, then 退出 last as on every card (SF-261215-01).
    expect([...menuRows(tester)].sublist([...menuRows(tester)].length - 2), const [Key('host-menu-retire'), Key('menu-quit')]);
    expect(s.opened, isEmpty);
    await tester.tap(find.byKey(const Key('host-menu-settings')));
    await tester.pumpAndSettle();
    expect(find.byType(HostSettingsPage), findsOneWidget);
  });

  testWidgets('local_row_menu_detail_only', (tester) async {
    await boot(tester);
    localTerms();
    s.createProject('甲');
    s.notifyListeners();
    await tester.pump();
    await tester.longPress(find.byKey(const Key('local-term-term:pty:l1')));
    await tester.pumpAndSettle();
    expect(menuRows(tester).first, const Key('menu-detail'));
    expect(find.text('详情…'), findsOneWidget);
    expect(find.text('改标题和备注…'), findsNothing);
    expect(find.text('显示在'), findsNothing);
  });

  testWidgets('host_only_in_other_taps_as_in_scope', (tester) async {
    // Not open here: its card is the terminal's standing one, found only in 「其他」.
    await boot(tester);
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'term:pty:a', 'a'));
    s.switchProject(a.id);
    await tester.pump();
    expect(slot('m1'), findsOneWidget);
    await tester.tap(slot('m1'));
    await tester.runAsync(() async {
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    await tester.pump();
    expect(s.opened, ['m1/term:pty:h']);
    // It belongs to no project: opening it does not put it in this one.
    expect(s.projects.single.members.map((m) => m.key), ['m1/term:pty:a']);
  });

  testWidgets('open_host_only_in_other_selects', (tester) async {
    await boot(tester, apps: ['m1/term:pty:a', 'm1/term:pty:h']);
    s.presence['m1'] = const HostPresence(HostKind.on, '阿远', termId: 'term:pty:h');
    final a = s.createProject('甲')!;
    s.addMember(a.id, const AppRef('m1', 'term:pty:a', 'a'));
    s.switchProject(a.id);
    await tester.pump();
    expect(inSlot('m1', find.byKey(const Key('block-m1/term:pty:h'))), findsOneWidget);
    await tester.tap(slot('m1'));
    await tester.pump();
    expect(s.currentKey, 'm1/term:pty:h');
    expect(s.projects.single.members.map((m) => m.key), ['m1/term:pty:a']);
  });

  testWidgets('no_slot_unless_on', (tester) async {
    await boot(tester);
    localTerms();
    for (final p in [
      const HostPresence(HostKind.off, '阿远'),
      const HostPresence(HostKind.starting, '阿远'),
    ]) {
      s.presence['m1'] = p;
      s.presence['L1'] = HostPresence(p.kind, '小明');
      s.notifyListeners();
      await tester.pump();
      expect(slot('m1'), findsNothing);
      expect(slot('L1'), findsNothing);
      // An ordinary card then: ten in the list, four folded.
      expect(find.descendant(of: find.byKey(const Key('column-local-more')), matching: find.text('还有 4 个')), findsOneWidget);
    }
  });
}
