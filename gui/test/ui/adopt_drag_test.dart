// 拖到 Host 卡片上交给 Host、拖回「终端」卡片收回（接管规格 §2.2.1、§4 第 4 段）。鼠标：移动过一指距离才拖，点一下照旧；
// 只认同一栏的 Host 卡片；没有 adopt 的设备、Host 的人拖不起来。触屏：长按不动出菜单；长按后移动变拖、菜单收起；一按就滑是滚动。
// widget 测试只证明手势分支走对，证明不了真机上「做得稳」：那要真机验收。
import 'dart:io';

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/adopt_drag.dart';
import 'package:rapp/ui/adopt_menu.dart' show adoptMenuKey;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import 'helpers.dart';

class _State extends MainState {
  _State({required super.hub, required super.data, required super.prefs, super.clock});
  final presence = <String, HostPresence>{};

  @override
  HostPresence? hostPresenceOf(String deviceId) => presence[deviceId];
}

class _T {
  _T(this.key, {this.by, this.host = false, this.adopted = false});
  final String key;
  final String? by;
  final bool host;
  bool adopted;
  String get id => 'term:pty:$key';
}

void main() {
  late FakeTransport t;
  late _State s;
  late Directory tmp;
  late WidgetTester tt;
  var devices = <String, List<_T>>{};
  var supported = true;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('adopt_drag_test');
    supported = true;
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> settle() async {
    await tt.runAsync(() async {
      for (var i = 0; i < 10; i++) {
        await flush();
      }
    });
    await tt.pump();
  }

  Map<String, dynamic> termsEvent(String id, Object? req) => {
        'event': 'terms',
        'req': req,
        'id': id,
        'terms': [
          for (final x in devices[id] ?? const <_T>[])
            {
              'id': x.id,
              'name': x.key,
              'command': 'zsh',
              'panes': 1,
              'attached': 0,
              'activity': 1,
              'shell': true,
              if (x.by != null) 'by': {'dev': id, 'term': 'term:pty:${x.by}', 'name': x.by},
              if (x.host) 'host_agent': true,
              if (x.adopted) 'adopted': true,
            },
        ],
        'hosts': [
          {'host': null, 'launchers': ['Terminal'], if (supported) 'adopt': true},
        ],
      };

  /// [list] by device, each with its Host on; the overview [size] big.
  Future<void> boot(WidgetTester tester, Map<String, List<_T>> list, {Size size = const Size(1194, 1400)}) async {
    tt = tester;
    devices = list;
    tester.view.physicalSize = size;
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
              for (final id in devices.keys) {'id': id, 'name': 'dev-$id'},
            ],
          });
        case 'apps':
          t.emit({'event': 'apps', 'req': msg['req'], 'id': msg['id'], 'path': 'lan', 'apps': []});
        case 'terms':
          t.emit(termsEvent(msg['id'] as String, msg['req']));
        case 'adopt_term':
          for (final x in devices[msg['id']] ?? const <_T>[]) {
            if (x.id == msg['term']) x.adopted = msg['off'] != true;
          }
          t.emit({'event': 'term_adopt', 'req': msg['req'], 'id': msg['id'], 'term': msg['term'], 'adopted': msg['off'] != true});
      }
    };
    s = _State(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => DateTime(2026, 12, 18, 12));
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
      for (final id in devices.keys) {
        s.prefs.termOpen[id] = 'text';
        await s.hub!.terms(id);
      }
    });
    for (final id in devices.keys) {
      s.presence[id] = HostPresence(HostKind.on, 'Host-$id', termId: 'term:pty:h');
    }
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: size.width, height: size.height, child: Overview(state: s))));
    await tester.pump();
  }

  Finder block(String dev, String key) => find.byKey(Key('block-$dev/term:pty:$key'));
  Finder slot(String dev) => find.byKey(Key('host-slot-$dev'));
  Finder termCard(String dev) => find.byKey(Key('ov-default-$dev/terms:'));
  Finder lit(String dev) => find.byKey(Key('adopt-drop-$dev'));
  Finder back(String dev) => find.byKey(Key('adopt-back-$dev'));
  List<Map<String, dynamic>> adoptCmds() => [for (final x in t.sent) if (x['cmd'] == 'adopt_term') x];

  Future<void> frames([int n = 3]) async {
    for (var i = 0; i < n; i++) {
      await tt.pump(const Duration(milliseconds: 50));
    }
  }

  /// A mouse drag from [from] to [to], in steps; [during] looks while it is held over [to].
  Future<void> mouseDrag(Finder from, Finder to, {void Function()? during}) async {
    final g = await tt.startGesture(tt.getCenter(from), kind: PointerDeviceKind.mouse);
    await g.moveBy(const Offset(0, 12));
    await frames(1);
    await g.moveBy(const Offset(0, 12));
    await frames(1);
    await g.moveTo(tt.getCenter(to));
    await frames();
    during?.call();
    await g.up();
    await settle();
    await frames();
  }

  testWidgets('鼠标拖「终端」组的卡片到同一栏 Host 卡片：拿起时 Host 卡片亮，放下发 adopt_term、出「已交给 … · 撤销」', (tester) async {
    await boot(tester, {
      'm1': [_T('h', host: true), _T('p')],
    });
    expect(lit('m1'), findsNothing);
    await mouseDrag(block('m1', 'p'), slot('m1'), during: () {
      expect(lit('m1'), findsOneWidget);
      expect(find.text(AdoptDropTarget.hostWords), findsOneWidget);
      expect(back('m1'), findsNothing, reason: '没接管的拖回「终端」不算');
      expect(s.adoptDrag.over('m1', AdoptDropKind.host), isTrue);
      expect(find.byKey(const Key('adopt-drag-feedback')), findsOneWidget);
    });
    expect(adoptCmds(), [
      {'cmd': 'adopt_term', 'id': 'm1', 'term': 'term:pty:p', 'off': false, 'req': anything},
    ]);
    expect(lit('m1'), findsNothing);
    expect(find.byKey(const Key('adopt-drag-feedback')), findsNothing);
    expect(s.toast?.text, '已交给 Host-m1');
    expect(tester.getRect(block('m1', 'p')).top, lessThan(tester.getRect(termCard('m1')).top));
    await tester.pump(const Duration(seconds: 6));
  });

  testWidgets('拖到别的栏的 Host 卡片上：不亮、不发', (tester) async {
    await boot(tester, {
      'm1': [_T('h', host: true), _T('p')],
      'm2': [_T('h', host: true)],
    });
    await mouseDrag(block('m1', 'p'), slot('m2'), during: () {
      expect(lit('m1'), findsOneWidget);
      expect(lit('m2'), findsNothing);
      expect(s.adoptDrag.over('m2', AdoptDropKind.host), isFalse);
    });
    expect(adoptCmds(), isEmpty);
  });

  testWidgets('拖接管的卡片回「终端」卡片：「终端」亮「放到这里收回」，放下发 off', (tester) async {
    await boot(tester, {
      'm1': [_T('h', host: true), _T('a', adopted: true)],
    });
    expect(tester.getRect(block('m1', 'a')).top, lessThan(tester.getRect(termCard('m1')).top));
    await mouseDrag(block('m1', 'a'), termCard('m1'), during: () {
      expect(back('m1'), findsOneWidget);
      expect(find.text(AdoptDropTarget.backWords), findsOneWidget);
      expect(lit('m1'), findsNothing, reason: '已经接管的不再亮 Host 卡片');
    });
    expect(adoptCmds().single['off'], isTrue);
    expect(tester.getRect(block('m1', 'a')).top, greaterThan(tester.getRect(termCard('m1')).top));
  });

  testWidgets('点一下照旧进会话，不拖；动一点点（一指以内）也不算拖', (tester) async {
    await boot(tester, {
      'm1': [_T('h', host: true), _T('p')],
    });
    final g = await tester.startGesture(tester.getCenter(block('m1', 'p')), kind: PointerDeviceKind.mouse);
    await g.moveBy(const Offset(0, 4));
    await frames(1);
    expect(lit('m1'), findsNothing);
    await g.up();
    await settle();
    await frames();
    expect(adoptCmds(), isEmpty);
    expect([for (final x in t.sent) if (x['cmd'] == 'open') x['app']], contains('term:pty:p'));
  });

  testWidgets('没有 adopt 的设备、Host 的人：拖不起来', (tester) async {
    supported = false;
    await boot(tester, {
      'm1': [_T('h', host: true), _T('p'), _T('c', by: 'h')],
    });
    await mouseDrag(block('m1', 'p'), slot('m1'), during: () => expect(lit('m1'), findsNothing));
    expect(adoptCmds(), isEmpty);
    supported = true;
    await tester.runAsync(() => s.hub!.terms('m1'));
    await tester.pump();
    await mouseDrag(block('m1', 'c'), slot('m1'), during: () => expect(lit('m1'), findsNothing));
    expect(adoptCmds(), isEmpty);
  });

  testWidgets('触屏：长按不动松手是菜单', (tester) async {
    await boot(tester, {
      'm1': [_T('h', host: true), _T('p')],
    });
    final g = await tester.startGesture(tester.getCenter(block('m1', 'p')), kind: PointerDeviceKind.touch);
    await tester.pump(kLongPressTimeout + const Duration(milliseconds: 100));
    await frames();
    // 能拖的卡片：手指还按着时不出菜单（一出菜单手指就被系统取消，拖不起来），松手才出。
    expect(find.byKey(adoptMenuKey), findsNothing);
    await g.up();
    await frames();
    expect(find.byKey(adoptMenuKey), findsOneWidget, reason: '松手出菜单');
    expect(lit('m1'), findsNothing);
    expect(adoptCmds(), isEmpty);
  });

  testWidgets('触屏：长按后移动变拖、不出菜单，放到 Host 卡片上交出去', (tester) async {
    await boot(tester, {
      'm1': [_T('h', host: true), _T('p')],
    });
    final g = await tester.startGesture(tester.getCenter(block('m1', 'p')), kind: PointerDeviceKind.touch);
    await tester.pump(kLongPressTimeout + const Duration(milliseconds: 100));
    await frames();
    await g.moveBy(const Offset(0, -30));
    await frames();
    expect(find.byKey(adoptMenuKey), findsNothing);
    expect(lit('m1'), findsOneWidget);
    await g.moveTo(tester.getCenter(slot('m1')));
    await frames();
    expect(s.adoptDrag.over('m1', AdoptDropKind.host), isTrue);
    await g.up();
    await settle();
    await frames();
    expect(adoptCmds().single['term'], 'term:pty:p');
    expect(adoptCmds().single['off'], isFalse);
    expect(find.byKey(adoptMenuKey), findsNothing, reason: '拖过的松手不出菜单');
    await tester.pump(const Duration(seconds: 6));
  });

  testWidgets('触屏：拖不起来的卡片（Host 的小弟）长按照旧立刻出菜单', (tester) async {
    await boot(tester, {
      'm1': [_T('h', host: true), _T('c', by: 'h')],
    });
    final g = await tester.startGesture(tester.getCenter(block('m1', 'c')), kind: PointerDeviceKind.touch);
    await tester.pump(kLongPressTimeout + const Duration(milliseconds: 100));
    await frames();
    expect(find.byKey(adoptMenuKey), findsOneWidget);
    await g.up();
    await frames();
  });

  testWidgets('触屏：一按就上下滑是滚动，不拖、不出菜单', (tester) async {
    await boot(tester, {
      'm1': [_T('h', host: true), for (var i = 0; i < 14; i++) _T('p$i')],
    }, size: const Size(1194, 700));
    ScrollableState vertical() => tester
        .stateList<ScrollableState>(find.byType(Scrollable))
        .firstWhere((s) => s.position.axis == Axis.vertical && s.position.maxScrollExtent > 0);
    final before = vertical().position.pixels;
    final from = tester.getCenter(block('m1', 'p0'));
    final g = await tester.startGesture(from, kind: PointerDeviceKind.touch);
    for (var i = 0; i < 6; i++) {
      await g.moveBy(const Offset(0, -40));
      await tester.pump(const Duration(milliseconds: 16));
      expect(lit('m1'), findsNothing);
    }
    await g.up();
    await frames(10);
    expect(vertical().position.pixels, greaterThan(before));
    expect(find.byKey(adoptMenuKey), findsNothing);
    expect(adoptCmds(), isEmpty);
  });
}
