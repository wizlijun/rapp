// Session labels (spec 2026-11-26-rapp-session-labels-design.md): a title and note a host keeps for its sessions,
// shown on every card of that session, changed from the card's menu, and the labelled sessions not open standing at
// the end of their device's column ready to open or start again.
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show LogicalKeyboardKey;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/labels.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/lamp.dart' show Lamp;
import 'package:rapp/ui/sessions_tab.dart';
import 'package:rapp/ui/card_lines.dart' show programPart;

import '../fakes.dart';
import 'helpers.dart';
import 'platform_helpers.dart';
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/ui/os_mark.dart';

/// A monitor that never connects: the test sets its status and labels, and records the label changes.
class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);
  final sets = <List<String>>[];
  final resets = <String>[];

  void put({List<ServiceSession> sessions = const [], LabelTable? table}) {
    status = ServiceStatus(sessions: sessions);
    labels = table;
    notifyListeners();
  }

  @override
  Future<void> setLabel(String app, {required String title, required String note}) async {
    sets.add([app, title, note]);
    labels = LabelTable((labels?.rev ?? 0) + 1, {...?labels?.labels, app: SessionLabel(title: title, note: note)});
    notifyListeners();
  }

  @override
  Future<void> resetLabel(String app) async {
    resets.add(app);
    labels = LabelTable((labels?.rev ?? 0) + 1, {...?labels?.labels}..remove(app));
    notifyListeners();
  }
}

void main() {
  late FakeTransport t;
  late MainState s;
  late Directory tmp;
  var sid = 0;
  late WidgetTester tt;
  final epoch = DateTime(2026, 11, 26, 12);

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('session_labels_test');
    sid = 0;
  });
  tearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> settle(WidgetTester tester) async {
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
    });
    await tester.pump();
  }

  /// m1 (mini) online with [apps] open; replies to label changes like a host would.
  Future<void> boot(WidgetTester tester, {List<String> apps = const [], DeviceOs? localOs, DateTime Function()? clock}) async {
    tt = tester;
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    t = FakeTransport();
    t.onSend = (m) {
      switch (m['cmd']) {
        case 'hosts':
          t.emit({
            'event': 'hosts',
            'req': m['req'],
            'hosts': [
              {'id': 'm1', 'name': 'mini'},
            ],
          });
        case 'apps':
          t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        case 'open':
          t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
        case 'set_label':
          t.emit({'event': 'label_set', 'req': m['req'], 'id': m['id'], 'rev': 9});
        case 'reset_label':
          t.emit({'event': 'label_reset', 'req': m['req'], 'id': m['id'], 'rev': 9});
      }
    };
    s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), clock: clock ?? () => epoch, localOs: localOs);
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
      for (final a in apps) {
        s.openOrSwitch('m1', a, a);
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      }
    });
  }

  /// m1's watch pushes its table [labels] at [rev]; the screen has it on return.
  Future<void> table(int rev, Map<String, Map<String, String>> labels) async {
    t.emit({'event': 'labels', 'id': 'm1', 'rev': rev, 'labels': labels});
    await settle(tt);
  }

  Future<void> showOverview(WidgetTester tester, {ServiceMonitor? monitor}) async {
    s.toggleOverview();
    await tester.pumpWidget(
      wrap(
        SizedBox(
          width: 1194,
          height: 700,
          child: Overview(state: s, monitor: monitor),
        ),
      ),
    );
    await tester.pump();
  }

  Finder inside(String key, Finder f) => find.descendant(of: find.byKey(Key(key)), matching: f);

  /// The key of the open menu's first row.
  Key? firstRow() => tt.widget<InkWell>(find.descendant(of: find.byKey(const Key('card-menu')), matching: find.byType(InkWell)).first).key;

  Future<void> rightClick(WidgetTester tester, String key) async {
    await tester.tap(find.byKey(Key(key)), buttons: kSecondaryButton);
    await tester.pumpAndSettle();
  }

  testWidgets('an open session shows its label; one not open stands at the end with 打开 and opens on tap', (
    tester,
  ) async {
    await boot(tester, apps: ['a', 'c']);
    await table(1, {
      'a': {'title': '写作', 'note': '长期写那本书'},
      'b': {'title': '查资料', 'note': ''},
    });
    await showOverview(tester);
    expect(inside('block-m1/a', find.text('写作')), findsOneWidget);
    expect(inside('block-m1/a', find.text('长期写那本书')), findsOneWidget);
    expect(tester.getSize(find.byKey(const Key('frame-block-m1/a'))).height, 72);
    expect(tester.getSize(find.byKey(const Key('frame-block-m1/c'))).height, 56);
    // b is not open: last in the column, said so, and not counted.
    final order = [
      for (final k in ['a', 'c', 'b']) tester.getTopLeft(find.byKey(Key('block-m1/$k'))).dy,
    ];
    expect(order, orderedEquals([...order]..sort()));
    expect(inside('block-m1/b', find.text('查资料')), findsOneWidget);
    expect(inside('block-m1/b', find.textContaining('没有打开')), findsOneWidget);
    expect(inside('block-m1/b', find.text('打开')), findsOneWidget);
    expect(s.entries.map((e) => e.app), ['a', 'c']);

    await tester.tap(find.byKey(const Key('block-m1/b')));
    await settle(tester);
    expect(t.sent.where((m) => m['cmd'] == 'open').map((m) => m['app']), ['a', 'c', 'b']);
    expect(s.entries.map((e) => e.app), containsAll(['a', 'b', 'c']));
    expect(s.listed.where((e) => e.app == 'b'), hasLength(1));
  });

  testWidgets('a labelled terminal that is gone stands as no card (SF-261215-01); 启动 of its entry takes its label', (
    tester,
  ) async {
    await boot(tester);
    s.hub!.termLists['m1'] = TermList(
      'm1',
      terms: const [],
      hosts: [
        TermHost(null, launchers: const ['Terminal']),
      ],
    );
    final inner = t.onSend!;
    t.onSend = (m) {
      if (m['cmd'] == 'open_term') {
        t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:new'});
      } else if (m['cmd'] == 'terms') {
        t.emit({
          'event': 'terms',
          'req': m['req'],
          'id': m['id'],
          'terms': [],
          'hosts': [
            {
              'host': null,
              'launchers': ['Terminal'],
            },
          ],
        });
      } else {
        inner(m);
      }
    };
    await table(1, {
      'term:pty:old': {'title': '后端', 'note': 'cargo watch'},
    });
    await showOverview(tester);
    const key = 'block-m1/term:pty:old';
    expect(find.byKey(const Key(key)), findsNothing);
    expect(find.textContaining('已停止'), findsNothing);

    // 重开 of a layout cell still starts one from it (layout_state_test), with its label.
    await tester.runAsync(() => s.openStandby(_stopped('m1', 'term:pty:old')));
    await settle(tester);
    final open = t.sent.singleWhere((m) => m['cmd'] == 'open_term');
    expect(open['label_from'], 'term:pty:old');
    expect(s.hint, contains('原来的目录没有记下，已在家目录新开'));
  });

  testWidgets('no_label_table_detail_first: before the table comes the menu leads with 详情…; edit checks what is '
      'typed; 还原 clears the label', (
    tester,
  ) async {
    await boot(tester, apps: ['a']);
    await showOverview(tester);
    await rightClick(tester, 'block-m1/a');
    // No label table yet: the menu still opens, 详情… first, nothing to change in it.
    expect(find.byKey(const Key('card-menu')), findsOneWidget);
    expect(find.byKey(const Key('label-edit')), findsNothing);
    expect(firstRow(), const Key('menu-detail'));
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();

    await table(1, {});
    await tester.pump();
    await rightClick(tester, 'block-m1/a');
    expect(find.byKey(const Key('label-reset')), findsNothing, reason: 'nothing to undo without a label');
    await tester.tap(find.byKey(const Key('label-edit')));
    await tester.pumpAndSettle();
    expect(find.textContaining('留空用默认'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('label-title')), 'x' * 65);
    await tester.tap(find.byKey(const Key('label-save')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('label-error')), findsOneWidget);
    expect(find.text('标题最多 64 个字'), findsOneWidget);
    expect(t.sent.where((m) => m['cmd'] == 'set_label'), isEmpty);

    await tester.enterText(find.byKey(const Key('label-title')), '写作');
    await tester.enterText(find.byKey(const Key('label-note')), '第二稿');
    await tester.tap(find.byKey(const Key('label-save')));
    await settle(tester);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('label-title')), findsNothing, reason: 'the dialog closes once saved');
    final set = t.sent.singleWhere((m) => m['cmd'] == 'set_label');
    expect((set['id'], set['app'], set['title'], set['note']), ('m1', 'a', '写作', '第二稿'));

    await table(2, {
      'a': {'title': '写作', 'note': '第二稿'},
    });
    await tester.pump();
    expect(inside('block-m1/a', find.text('写作')), findsOneWidget);
    await rightClick(tester, 'block-m1/a');
    await tester.tap(find.byKey(const Key('label-reset')));
    await settle(tester);
    expect(t.sent.singleWhere((m) => m['cmd'] == 'reset_label')['app'], 'a');
    expect(s.hint, contains('已还原'));
    await table(3, {});
    await tester.pump();
    expect(inside('block-m1/a', find.text('写作')), findsNothing);
  });

  testWidgets('a long-press opens the menu: the preview, 改标题和备注… first; 详情… shows it in full', (
    tester,
  ) async {
    await boot(tester, apps: ['a']);
    await table(1, {
      'a': {'title': '写作', 'note': '长期写那本书'},
    });
    await showOverview(tester);
    await tester.longPress(find.byKey(const Key('block-m1/a')));
    await tester.pumpAndSettle();
    expect(inside('card-menu-preview', find.text('写作')), findsOneWidget);
    expect(firstRow(), const Key('label-edit'));
    await tester.tap(find.byKey(const Key('menu-detail')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsNothing);
    final detail = find.byKey(const Key('card-detail'));
    expect(detail, findsOneWidget);
    expect(find.descendant(of: detail, matching: find.text('写作')), findsOneWidget);
    expect(find.descendant(of: detail, matching: find.text('长期写那本书')), findsOneWidget);
    expect(find.descendant(of: detail, matching: find.text('备注')), findsOneWidget);
    expect(find.descendant(of: detail, matching: find.text('设备')), findsOneWidget);
    await tester.tap(find.byKey(const Key('card-detail-close')));
    await tester.pumpAndSettle();

    await tester.longPress(find.byKey(const Key('block-m1/a')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('label-edit')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsNothing);
    expect(find.textContaining('留空用默认'), findsOneWidget);
  });

  testWidgets('standby_card_menu_order: a labelled card not open, with a project: 改标题和备注…, 打开, 还原, 详情…, 显示在', (
    tester,
  ) async {
    await boot(tester, apps: ['a']);
    await table(1, {
      'b': {'title': '查资料', 'note': ''},
    });
    s.createProject('A');
    await showOverview(tester);
    await tester.longPress(find.byKey(const Key('block-m1/b')));
    await tester.pumpAndSettle();
    final rows = [for (final k in ['label-edit', 'menu-open', 'label-reset', 'menu-detail', 'menu-projects-title']) find.byKey(Key(k))];
    for (final r in rows) {
      expect(r, findsOneWidget);
    }
    expect(firstRow(), const Key('label-edit'));
    final ys = [for (final r in rows) tester.getTopLeft(r).dy];
    expect(ys, orderedEquals([...ys]..sort()));
    expect(ys.toSet(), hasLength(ys.length));
    expect(inside('menu-open', find.text('打开')), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
  });

  testWidgets('a reset takes a labelled session that is not open off the list; a device without labels has 详情… first', (
    tester,
  ) async {
    await boot(tester, apps: ['a']);
    await table(1, {
      'b': {'title': '查资料', 'note': ''},
    });
    await showOverview(tester);
    expect(find.byKey(const Key('block-m1/b')), findsOneWidget);
    await table(2, {});
    await tester.pump();
    expect(find.byKey(const Key('block-m1/b')), findsNothing);
    t.emit({'event': 'labels', 'id': 'm1', 'unsupported': true});
    await settle(tester);
    await rightClick(tester, 'block-m1/a');
    expect(find.byKey(const Key('label-edit')), findsNothing);
    expect(find.byKey(const Key('menu-detail')), findsOneWidget, reason: 'the first menu row is 详情…');
  });

  testWidgets('the side panel shows the same title and note, and the label-less default name on standby', (
    tester,
  ) async {
    await boot(tester, apps: ['a']);
    await table(1, {
      'a': {'title': '写作', 'note': '长期写那本书'},
      'b': {'title': '', 'note': '只有备注'},
    });
    await tester.pumpWidget(wrap(SizedBox(width: 360, height: 700, child: SessionsTab(state: s))));
    await tester.pump();
    expect(inside('session-m1/a', find.text('写作')), findsOneWidget);
    expect(inside('session-m1/a', find.text('长期写那本书')), findsOneWidget);
    expect(inside('session-m1/b', find.text('只有备注')), findsOneWidget);
    expect(s.groups.last.entries.last.standby, Standby.open);
  });

  testWidgets(
    '本机: an inbound card shows this machine\'s label and edits it; labelled sessions nobody is in list below',
    (tester) async {
      await boot(tester);
      final m = _Mon()
        ..put(
          sessions: [ServiceSession(1, 'm1', 'term:pty:k', 'relay', epoch.millisecondsSinceEpoch ~/ 1000 - 5)],
          table: const LabelTable(1, {
            'term:pty:k': SessionLabel(title: '服务器', note: '别关'),
            'com.apple.Safari': SessionLabel(title: '查文档'),
          }),
        );
      await showOverview(tester, monitor: m);
      expect(inside('inbound-1', find.text('服务器')), findsOneWidget);
      expect(inside('inbound-1', find.text('别关')), findsOneWidget);
      expect(find.byKey(const Key('inbound-kick-1')), findsOneWidget);
      expect(inside('column-local', find.text('有标注的会话 · 1')), findsOneWidget);
      expect(inside('local-label-com.apple.Safari', find.text('查文档')), findsOneWidget);

      await rightClick(tester, 'inbound-1');
      await tester.tap(find.byKey(const Key('label-edit')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('label-title')), '跳板机');
      await tester.tap(find.byKey(const Key('label-save')));
      await settle(tester);
      await tester.pumpAndSettle();
      expect(m.sets.single, ['term:pty:k', '跳板机', '别关']);
      expect(inside('inbound-1', find.text('跳板机')), findsOneWidget);

      await rightClick(tester, 'local-label-com.apple.Safari');
      await tester.tap(find.byKey(const Key('label-reset')));
      await settle(tester);
      // The row runs once the menu is gone, so the column rebuilds a frame later.
      await tester.pumpAndSettle();
      expect(m.resets.single, 'com.apple.Safari');
      expect(find.byKey(const Key('local-label-com.apple.Safari')), findsNothing);
    },
  );

  testWidgets('ending the current session moves to the next open one, never to a card that is not open', (
    tester,
  ) async {
    await boot(tester, apps: ['a', 'c']);
    await table(1, {
      'b': {'title': '查资料', 'note': ''},
    });
    expect(s.currentKey, 'm1/c');
    // c is last of the open ones; b (not open) stands after it.
    await tester.runAsync(() async {
      t.emit({'event': 'closed', 'sid': 2, 'reason': 'app quit'});
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    expect(s.entries.map((e) => e.app), ['a']);
    expect(s.currentKey, 'm1/a');
  });

  testWidgets('a labelled favourite that is not open shows once: its card, not also under 常用', (tester) async {
    await boot(tester);
    s.toggleFavorite('m1', 'b', 'b');
    s.toggleFavorite('m1', 'd', 'd');
    await table(1, {
      'b': {'title': '查资料', 'note': ''},
    });
    expect(s.listed.map((e) => e.app), ['b']);
    expect(s.idleFavorites.map((f) => f.bundle), ['d']);
  });

  testWidgets('an older table is dropped, unless it is the first of a new watch (the device started over)', (
    tester,
  ) async {
    await boot(tester);
    await table(5, {
      'b': {'title': '旧', 'note': ''},
    });
    await table(0, {});
    expect(s.labelFor('m1', 'b')?.title, '旧');
    t.emit({'event': 'labels', 'id': 'm1', 'rev': 0, 'labels': <String, Object>{}, 'first': true});
    await settle(tester);
    expect(s.labelFor('m1', 'b'), isNull);
    await table(1, {
      'b': {'title': '新', 'note': ''},
    });
    expect(s.labelFor('m1', 'b')?.title, '新');
  });

  testWidgets('Linux: Omarchy host stopped terminal restarts via ghostty with label_from and active terminal keeps fg on line 2', (
    tester,
  ) async {
    await onPlatform(TargetPlatform.linux, () async {
      await boot(tester, apps: ['term:pty:live'], localOs: DeviceOs.omarchy);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'm1', 'name': 'omarchy-box', 'os': 'omarchy'},
        ],
      });
      final inner = t.onSend!;
      t.onSend = (m) {
        if (m['cmd'] == 'open_term') {
          t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:restarted'});
        } else if (m['cmd'] == 'terms') {
          t.emit({
            'event': 'terms',
            'req': m['req'],
            'id': m['id'],
            'terms': [
              {
                'id': 'term:pty:live',
                'name': 'zsh',
                'title': '~/git/rapp',
                'fg': 'claude',
                'shell': false,
                'command': 'zsh',
                'activity': 1,
                'dead': false,
                'ps': {'state': 'blocked', 'kind': 'permission', 'msg': 'approve cargo test', 'seq': 1},
              },
            ],
            'hosts': [
              {
                'host': null,
                'launchers': ['ghostty', 'alacritty'],
                'shells': [
                  {'name': 'zsh', 'path': '/bin/zsh', 'default': true},
                ],
              },
            ],
          });
        } else {
          inner(m);
        }
      };
      await tester.runAsync(() async {
        await s.hub!.terms('m1');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await table(1, {
        'term:pty:live': {'title': 'Linux 主仓', 'note': '对齐 0.15.44'},
        'term:pty:gone': {'title': '巡检脚本', 'note': '常驻'},
      });
      await showOverview(tester);

      expect(tester.widget<OsMark>(find.byKey(const Key('os-mark-local'))).os, DeviceOs.omarchy);
      expect(tester.widget<OsMark>(find.byKey(const Key('os-mark-m1'))).os, DeviceOs.omarchy);
      expect(inside('block-m1/term:pty:live', find.text('Linux 主仓')), findsOneWidget);
      expect(inside('block-m1/term:pty:live', find.textContaining('claude · 等确认')), findsOneWidget);
      expect(inside('block-m1/term:pty:live', find.byTooltip('approve cargo test')), findsOneWidget);
      expect(inside('block-m1/term:pty:live', find.text('对齐 0.15.44')), findsOneWidget);

      // Gone: no card (SF-261215-01); started again (重开 of a layout cell) it opens in ghostty with its label.
      const goneKey = 'block-m1/term:pty:gone';
      expect(find.byKey(const Key(goneKey)), findsNothing);
      await tester.runAsync(() => s.openStandby(_stopped('m1', 'term:pty:gone')));
      await settle(tester);
      final open = t.sent.singleWhere((m) => m['cmd'] == 'open_term');
      expect((open['app'], open['label_from']), ('ghostty', 'term:pty:gone'));
    });
  });

  testWidgets('opening the sessions list looks at streaming cards not open here: what each does, or who uses it', (
    tester,
  ) async {
    var now = epoch;
    await boot(tester, apps: ['a'], clock: () => now);
    final inner = t.onSend!;
    t.onSend = (m) {
      if (m['cmd'] != 'peek') return inner(m);
      final r = <String, dynamic>{'event': 'peek', 'req': m['req'], 'id': m['id'], 'app': m['app']};
      if (m['app'] == 'com.x.b') r['state'] = '{"state":"working"}';
      if (m['app'] == 'com.x.c') r['in_use'] = {'name': 'iPad', 'id': null};
      t.emit(r);
    };
    await table(1, {
      'a': {'title': '写作', 'note': ''},
      'com.x.b': {'title': '查资料', 'note': ''},
      'com.x.c': {'title': '画图', 'note': ''},
      'com.x.d': {'title': '记账', 'note': ''},
    });
    List<Map<String, dynamic>> peeks() => [for (final m in t.sent) if (m['cmd'] == 'peek') m];
    expect(peeks(), isEmpty, reason: 'nothing is looked at before the list opens');

    s.toggleCorner(Corner.sessions);
    await settle(tester);
    // One look per card not open here, never at an open one; the device gets them one after another.
    expect(peeks().map((m) => m['app']), ['com.x.b', 'com.x.c', 'com.x.d']);
    SessionEntry card(String app) => s.standbyEntries.singleWhere((e) => e.app == app);
    expect((card('com.x.b').ps?.state, card('com.x.b').inferred, card('com.x.b').openOn), ('working', true, null));
    expect((card('com.x.c').ps, card('com.x.c').openOn), (null, '在 iPad 上用着'));
    expect((card('com.x.d').ps, card('com.x.d').openOn), (null, null), reason: 'nothing learned: 没有打开 as before');

    await showOverview(tester);
    expect(inside('block-m1/com.x.b', find.textContaining('${programPart(card('com.x.b').ps!).text} · 推断')), findsOneWidget);
    expect(inside('block-m1/com.x.c', find.textContaining('在 iPad 上用着')), findsOneWidget);
    expect(inside('block-m1/com.x.d', find.textContaining('没有打开')), findsOneWidget);

    // Open again within a minute: no new looks. After it: looked at again.
    s.toggleCorner(Corner.sessions);
    s.toggleCorner(Corner.sessions);
    await settle(tester);
    expect(peeks(), hasLength(3));
    now = epoch.add(const Duration(seconds: 61));
    s.closeCorner();
    s.toggleCorner(Corner.sessions);
    await settle(tester);
    expect(peeks(), hasLength(6));
    // What a look learned stands five minutes.
    now = epoch.add(const Duration(minutes: 7));
    expect(card('com.x.b').ps, isNull);
  });

  testWidgets('a device older than peek is not asked again', (tester) async {
    await boot(tester);
    final inner = t.onSend!;
    t.onSend = (m) {
      if (m['cmd'] != 'peek') return inner(m);
      t.emit({'event': 'peek', 'req': m['req'], 'id': m['id'], 'app': m['app'], 'unsupported': true});
    };
    await table(1, {
      'com.x.b': {'title': '查资料', 'note': ''},
      'com.x.c': {'title': '画图', 'note': ''},
    });
    s.toggleCorner(Corner.sessions);
    await settle(tester);
    expect(t.sent.where((m) => m['cmd'] == 'peek'), hasLength(1));
    expect(s.standbyEntries.map((e) => e.openOn), [null, null]);
  });

}

/// A gone labelled terminal's entry, as 重开 of a layout cell goes by.
SessionEntry _stopped(String id, String app) => SessionEntry(
      sid: null,
      id: id,
      app: app,
      appName: app,
      device: id,
      path: '',
      lamp: Lamp.notOpened,
      standby: Standby.stopped,
    );
