import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_index.dart' show CanvasSummary, SummaryState;
import 'package:rapp/canvas/canvas_page.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/phone/home_screen.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/widgets.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/ui/host_onboard.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/qr_scan_page.dart';
import 'package:rapp/ui/tokens.dart';

import '../canvas/fake_canvas.dart' show FakePane;
import '../fakes.dart';
import '../ui/first_run_words.dart';
import '../term/open_file_test.dart' show FakeFiles;
import '../ui/host_settings_page_test.dart' show FakeComps, FakeLink;

class _Files extends FakeFiles {
  @override
  Future<FileList?> list(String device, String term) async =>
      const FileList([TermFile(addr: 'rapp://m1/t/w/a.mov', path: '/w/a.mov', how: 'said')], opens: true);
}

class _Sync extends FakeStateSync {
  _Sync(super.localDir);
  final handled = <String>[];
  @override
  Future<void> markHandled(String eid) async => handled.add(eid);
}

const _gb = 1000000000;

Map<String, dynamic> _load(String id) => {
      'event': 'load', 'id': id, 'at': 1764100000, 'headroom': 10, 'tightest': 'cpu', 'term': true,
      'items': {'cpu': {'pct': 95}},
      'disks': [
        {'mount': '/', 'total': 100 * _gb, 'avail': 6 * _gb, 'level': 'warn', 'paths': []},
      ],
      'warnings': [
        {'item': 'cpu', 'level': 'warn', 'text': 'CPU 持续 90% 以上'},
      ],
      'history': [],
    };

void main() {
  late Directory tmp;
  late FakeTransport t;
  late MainState s;
  late PhoneNav nav;
  late FakeSessionPort port;
  var sid = 0;

  /// An open is not answered, but kept in [held].
  var holdOpen = false;
  Map<String, dynamic>? held;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    sid = 0;
    holdOpen = false;
    held = null;
    tmp = Directory.systemTemp.createTempSync('home_screen_test');
  });
  tearDown(() {
    nav.dispose();
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Map<String, Object?> term(String id, String state,
          {String? kind, String msg = '', bool unread = false, int? progress, String? by}) =>
      {
        'id': 'term:pty:$id',
        'name': id,
        'command': 'zsh',
        'activity': 1,
        'unread': unread,
        'fg': 'codex',
        if (by != null) 'by': {'dev': 'm1', 'term': 'term:pty:$by', 'name': by},
        'ps': {'state': state, 'kind': ?kind, 'msg': msg, 'since': 10, 'seq': 1, 'progress': ?progress},
      };

  Future<void> emit(WidgetTester tester, Map<String, dynamic> m) async {
    t.emit(m);
    await tester.runAsync(flush);
    await tester.pump();
  }

  Future<void> terms(WidgetTester tester, List<Map<String, Object?>> rows) =>
      emit(tester, {'event': 'terms', 'id': 'm1', 'path': 'lan', 'terms': rows, 'hosts': []});

  List<Map<String, Object?>> blocked(int n) => [for (var i = 0; i < n; i++) term('w$i', 'blocked', kind: 'permission', msg: 'ok$i?')];

  Future<void> boot(WidgetTester tester, {bool disableAnimations = false, bool noHosts = false, bool termPort = false, FakeStateSync? sync, FilesApi? files, DateTime Function()? clock, HostSettingsLink? hostLink}) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    t = FakeTransport();
    final hub = HubClient(t);
    if (!noHosts) {
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'm1', 'name': 'mini'},
        ],
      });
    }
    await tester.runAsync(flush);
    port = FakeSessionPort();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: port, termPort: termPort ? FakeTermSessionPort() : null, stateSync: sync, files: files, clock: clock);
    nav = PhoneNav(s);
    t.onSend = (m) {
      if (m['cmd'] == 'open' && holdOpen) {
        held = m;
      } else if (m['cmd'] == 'open') {
        t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req'], if (m['embed'] == true) ...{'port': 5000 + sid, 'token': 'tk'}});
      } else if (m['req'] is int) {
        t.emit({'event': 'error', 'req': m['req'], 'error': 'test'});
      }
    };
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (context, c) {
        final child = MediaQuery(data: MediaQuery.of(context).copyWith(disableAnimations: disableAnimations), child: c!);
        return hostLink == null
            ? child
            : HostProfilesScope(
                profiles: HostProfiles((id, tag) async => <String, dynamic>{}),
                child: HostSettingsScope(link: hostLink, child: child),
              );
      },
      home: Scaffold(body: HomeScreen(state: s, nav: nav)),
    ));
  }

  /// Was in [key]: the session is open (an entry), then left for home.
  Future<void> cameFromOpen(WidgetTester tester, String key) async {
    final slash = key.indexOf('/');
    await tester.runAsync(() async {
      s.openOrSwitch(key.substring(0, slash), key.substring(slash + 1), key.substring(slash + 1));
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    nav.cameFrom = key;
  }

  int taps(WidgetTester tester) {
    var n = 0;
    for (final w in tester.widgetList(find.byWidgetPredicate((w) => w is InkWell || w is PhoneButton))) {
      if (w is InkWell && w.onTap != null) n++;
      if (w is PhoneButton && w.onPressed != null) n++;
    }
    return n;
  }

  testWidgets('a tap on the files line of a card opens the sheet of its files', (tester) async {
    await boot(tester, files: _Files());
    await terms(tester, [
      {...term('w', 'blocked', kind: 'permission', msg: 'ok?'), 'files': 2},
    ]);
    expect(find.text('这个会话交出了 2 个文件'), findsOneWidget);
    expect(find.byType(BottomSheet), findsNothing);
    await tester.tap(find.byKey(const Key('card-files')));
    for (var i = 0; i < 3; i++) {
      await tester.pump(const Duration(milliseconds: 400));
    }
    expect(find.byType(BottomSheet), findsOneWidget);
  });

  testWidgets('no network at launch: the devices, one line that says both reasons, the cards after it connects', (tester) async {
    await boot(tester);
    var settings = 0;
    s.openNetSettings = () => settings++;
    s.setNoNetwork(true);
    await tester.pump();
    expect(find.text('没有网络，通了自动恢复。Wi‑Fi 或蜂窝数据开着的话，到「设置」里看看是否允许 rApp 使用网络。'), findsOneWidget);
    // The plain offline line would say the same twice.
    expect(find.text('连不上，通了自动恢复'), findsNothing);
    expect(find.text('连上后显示。'), findsOneWidget);
    expect(find.text('没有等你的。'), findsNothing);
    expect(find.text('我的设备'), findsOneWidget);
    expect(find.text('mini'), findsWidgets);
    await tester.tap(find.byKey(const Key('home-net-settings')));
    expect(settings, 1);
    s.setNoNetwork(false);
    await tester.pump();
    expect(find.byKey(const Key('home-no-network')), findsNothing);
    expect(find.text('没有等你的。'), findsOneWidget);
  });

  testWidgets('count line', (tester) async {
    await boot(tester);
    expect(find.text('没有等你的。'), findsOneWidget);
    await terms(tester, blocked(3));
    expect(find.text('3 件等你'), findsOneWidget);
    expect(find.text('没有等你的。'), findsNothing);
  });

  testWidgets('second line halves', (tester) async {
    await boot(tester);
    await terms(tester, [term('a', 'working'), term('b', 'working')]);
    expect(find.text('2 个在干活'), findsOneWidget);
    expect(find.textContaining('做完'), findsNothing);
    await terms(tester, []);
    expect(find.textContaining('个在干活'), findsNothing);
    expect(find.textContaining('做完'), findsNothing);
  });

  testWidgets('one card rest rows', (tester) async {
    await boot(tester);
    await terms(tester, blocked(4));
    expect(find.byType(PhoneCard), findsOneWidget);
    expect(find.byType(PhoneRow), findsNWidgets(3));
    final first = tester.widget<PhoneCard>(find.byType(PhoneCard)).item.id;
    final third = tester.widget<PhoneRow>(find.byType(PhoneRow).at(2)).item.id;
    await tester.tap(find.byType(PhoneRow).at(2));
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(PhoneCard), findsOneWidget);
    expect(tester.widget<PhoneCard>(find.byType(PhoneCard)).item.id, third);
    expect(tester.widgetList<PhoneRow>(find.byType(PhoneRow)).map((r) => r.item.id), contains(first));
  });

  testWidgets('at most eight taps', (tester) async {
    await boot(tester);
    await terms(tester, blocked(12));
    expect(find.byType(PhoneCard), findsOneWidget);
    expect(find.byType(PhoneRow), findsNWidgets(5));
    expect(find.text('还有 6 件'), findsOneWidget);
    expect(taps(tester), lessThanOrEqualTo(8));
    await tester.tap(find.text('还有 6 件'));
    await tester.pump();
    expect(find.text('还有 6 件'), findsNothing);
  });

  testWidgets('at most eight taps with came from row', (tester) async {
    await boot(tester, termPort: true);
    await terms(tester, blocked(12));
    await cameFromOpen(tester, 'm1/term:pty:w0');
    nav.notifyListeners();
    await tester.pump();
    expect(find.byType(PhoneRow), findsNWidgets(4));
    expect(find.text('还有 7 件'), findsOneWidget);
    expect(taps(tester), lessThanOrEqualTo(8));
  });

  testWidgets('offline greys reconnect', (tester) async {
    await boot(tester);
    await tester.runAsync(() async {
      s.openOrSwitch('m1', 'Safari', 'Safari');
      for (var i = 0; i < 6; i++) {
        await flush();
      }
    });
    port.emit(const DisconnectedEvent(1, 'host says: Calculator quit'));
    await tester.pump();
    expect(find.text('重连'), findsOneWidget);
    PhoneButton btn() => tester.widget<PhoneButton>(find.widgetWithText(PhoneButton, '重连'));
    expect(btn().onPressed, isNotNull);
    await emit(tester, {'event': 'net', 'level': 'down'});
    expect(btn().onPressed, isNull);
    await emit(tester, {'event': 'net', 'level': 'strong'});
    expect(btn().onPressed, isNotNull);
  });

  testWidgets('a session that dropped for the password: its card asks for it, and logging in reconnects it', (tester) async {
    await boot(tester);
    final inner = t.onSend!;
    t.onSend = (m) => m['cmd'] == 'login_host'
        ? t.emit({'event': 'logged_in', 'req': m['req'], 'id': m['id'], 'name': 'mini'})
        : inner(m);
    await tester.runAsync(() async {
      s.openOrSwitch('m1', 'Safari', 'Safari');
      for (var i = 0; i < 6; i++) {
        await flush();
      }
    });
    port.emit(const DisconnectedEvent(1, 'password changed'));
    await tester.pump();
    expect(find.widgetWithText(PhoneButton, '重连'), findsNothing);
    await tester.tap(find.widgetWithText(PhoneButton, '输入密码'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('输入 mini 的密码'), findsOneWidget);
    final opens = t.sent.where((m) => m['cmd'] == 'open').length;
    await tester.enterText(find.byKey(const Key('device-password')), 'right');
    await tester.pump();
    await tester.tap(find.text('确定'));
    await tester.runAsync(() async {
      for (var i = 0; i < 6; i++) {
        await flush();
      }
    });
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(t.sent.where((m) => m['cmd'] == 'login_host').map((m) => m['id']), ['m1']);
    expect(t.sent.where((m) => m['cmd'] == 'open').length, opens + 1);
  });

  testWidgets('goLook enters the session', (tester) async {
    await boot(tester, termPort: true);
    await terms(tester, blocked(1));
    await tester.runAsync(() async {
      s.openOrSwitch('m1', 'term:pty:w0', 'w0');
      for (var i = 0; i < 6; i++) {
        await flush();
      }
    });
    await tester.pump();
    await tester.tap(find.text('进去看'));
    await tester.runAsync(flush);
    await tester.pump();
    expect(nav.now, PhoneView.session);
    expect(s.currentKey, 'm1/term:pty:w0');
    expect(nav.entered, 'm1/term:pty:w0');
  });

  List<Map<String, Object?>> many(String kind, String state, int n, {bool unread = false}) =>
      [for (var i = 0; i < n; i++) term('$kind$i', state, unread: unread, msg: '$kind$i')];

  testWidgets('h7 sections only when nothing needs a look', (tester) async {
    await boot(tester);
    await terms(tester, [
      ...many('e', 'error', 2, unread: true),
      ...many('k', 'working', 2),
      ...many('d', 'done', 2, unread: true),
    ]);
    expect(find.text('4 件等你'), findsOneWidget);
    expect(find.text('在干活的'), findsNothing);
    expect(find.text('做完没看的'), findsNothing);
  });

  testWidgets('h7 mode has at most eight taps', (tester) async {
    await boot(tester);
    await terms(tester, [...many('k', 'working', 4), ...many('d', 'done', 3, unread: true)]);
    expect(find.text('没有等你的。'), findsOneWidget);
    expect(find.text('在干活的'), findsOneWidget);
    await cameFromOpen(tester, 'm1/term:pty:k0');
    nav.notifyListeners();
    await tester.pump();
    expect(taps(tester), lessThanOrEqualTo(8));
  });

  testWidgets('在干活的: one a command opened is under the one that opened it, 16 further in, else it says who did', (tester) async {
    await boot(tester);
    Finder row(String id) => find.text('codex · $id · mini');
    Offset at(String id) => tester.getTopLeft(row(id));
    await terms(tester, [term('kid', 'working', progress: 40, by: 'boss'), term('boss', 'working')]);
    expect(at('kid').dy, greaterThan(at('boss').dy));
    expect(at('kid').dx, at('boss').dx + 16);
    expect(find.text('由 boss 开的'), findsNothing);
    final left = at('boss').dx;
    // The parent does not work.
    await terms(tester, [term('kid', 'working', progress: 40, by: 'boss'), term('boss', 'idle')]);
    expect(row('boss'), findsNothing);
    expect(at('kid').dx, left);
    expect(find.text('由 boss 开的'), findsOneWidget);
    // It goes by its label, as on the computer.
    await emit(tester, {'event': 'labels', 'id': 'm1', 'rev': 1, 'labels': {'term:pty:boss': {'title': '发版'}}});
    expect(find.text('由 发版 开的'), findsOneWidget);
    await terms(tester, [term('kid', 'working', by: 'boss')]);
    expect(find.text('原来由 发版 开的'), findsOneWidget);
    // Placed first, then cut: the two go to the rest together.
    await terms(tester, [
      term('kid', 'working', by: 'boss'),
      for (final n in ['x1', 'x2', 'x3']) term(n, 'working'),
      term('boss', 'working'),
    ]);
    expect(row('x3'), findsOneWidget);
    expect(row('kid'), findsNothing);
    expect(row('boss'), findsNothing);
    await tester.tap(find.text('其余 2 个'));
    await tester.pump();
    expect(at('kid').dy, greaterThan(at('boss').dy));
    expect(at('kid').dx, left + 16);
    expect(tester.takeException(), isNull);
  });

  testWidgets('only finished ones left: 做完没看的 says who opened one, too', (tester) async {
    await boot(tester);
    await terms(tester, [
      term('kid', 'done', unread: true, msg: 'built', by: 'boss'),
      term('x', 'done', unread: true, msg: 'tested'),
      term('boss', 'idle'),
    ]);
    expect(find.text('没有等你的。'), findsOneWidget);
    expect(find.text('做完没看的'), findsOneWidget);
    final words = find.text('由 boss 开的');
    expect(words, findsOneWidget);
    expect(tester.getTopLeft(words).dy, greaterThanOrEqualTo(tester.getBottomLeft(find.text('built')).dy));
    expect(tester.getTopLeft(words).dx, tester.getTopLeft(find.text('tested')).dx);
    await terms(tester, [term('kid', 'done', unread: true, msg: 'built', by: 'boss')]);
    expect(find.text('原来由 boss 开的'), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('等你: one a command opened is in line and says who did, on the card and in a row', (tester) async {
    await boot(tester);
    await terms(tester, [
      term('kid', 'blocked', kind: 'permission', msg: 'ok?', by: 'boss'),
      term('boss', 'blocked', kind: 'permission', msg: 'ok?'),
      term('kid2', 'error', unread: true, by: 'boss'),
    ]);
    expect(find.byType(PhoneCard), findsOneWidget);
    expect(find.byType(PhoneRow), findsNWidgets(2));
    final items = [
      ...tester.widgetList<PhoneCard>(find.byType(PhoneCard)).map((c) => c.item),
      ...tester.widgetList<PhoneRow>(find.byType(PhoneRow)).map((r) => r.item),
    ];
    expect({for (final i in items) i.term: i.by}, {'kid': '由 boss 开的', 'boss': null, 'kid2': '由 boss 开的'});
    expect(find.text('由 boss 开的'), findsNWidgets(2));
    expect({for (final e in find.byType(PhoneRow).evaluate()) tester.getTopLeft(find.byWidget(e.widget)).dx}, hasLength(1));
  });

  testWidgets('waiting list with working and came from stays within eight taps', (tester) async {
    await boot(tester);
    await terms(tester, [...blocked(12), ...many('k', 'working', 2)]);
    await cameFromOpen(tester, 'm1/term:pty:k0');
    nav.notifyListeners();
    await tester.pump();
    expect(taps(tester), lessThanOrEqualTo(8));
  });

  testWidgets('second line scrolls only while the list is on screen', (tester) async {
    await boot(tester);
    await terms(tester, [...blocked(1), ...many('k', 'working', 2)]);
    InkWell line() => tester.widget<InkWell>(find.ancestor(of: find.text('2 个在干活'), matching: find.byType(InkWell)));
    expect(line().onTap, isNull);
    await terms(tester, many('k', 'working', 2));
    expect(line().onTap, isNotNull);
  });

  testWidgets('the last card slides away even when came from clears with it', (tester) async {
    await boot(tester, termPort: true);
    await terms(tester, blocked(1));
    await cameFromOpen(tester, 'm1/term:pty:w0');
    nav.notifyListeners();
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(PhoneCard), findsOneWidget);
    nav.cameFrom = null;
    await terms(tester, []);
    await tester.pump(const Duration(milliseconds: 100));
    expect(find.byType(PhoneCard), findsOneWidget);
    expect(find.ancestor(of: find.byType(PhoneCard), matching: find.byType(SlideTransition)), findsWidgets);
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.byType(PhoneCard), findsNothing);
  });

  testWidgets('an unopened terminal is entered only after it opens', (tester) async {
    await boot(tester, termPort: true);
    Map<String, dynamic>? held;
    t.onSend = (m) {
      if (m['cmd'] == 'open') held = m;
    };
    await terms(tester, blocked(1));
    await tester.tap(find.text('进去看'));
    await tester.runAsync(flush);
    await tester.pump();
    expect(held, isNotNull);
    expect(nav.now, PhoneView.home);
    await emit(tester, {'event': 'opened', 'sid': 9, 'id': held!['id'], 'app': held!['app'], 'path': 'lan', 'req': held!['req'], if (held!['embed'] == true) ...{'port': 5009, 'token': 'tk'}});
    await tester.runAsync(() async {
      for (var i = 0; i < 6; i++) {
        await flush();
      }
    });
    await tester.pump();
    expect(nav.now, PhoneView.session);
    expect(s.currentKey, 'm1/term:pty:w0');
  });

  testWidgets('a failed open leaves the user on home', (tester) async {
    await boot(tester, termPort: true);
    t.onSend = (m) {
      if (m['cmd'] == 'open') t.emit({'event': 'error', 'req': m['req'], 'error': 'offline'});
    };
    await terms(tester, blocked(1));
    await tester.tap(find.text('进去看'));
    await tester.runAsync(flush);
    await tester.pump();
    expect(nav.now, PhoneView.home);
    await tester.pump(const Duration(seconds: 2));
  });

  testWidgets('offline greys goLook of a terminal that is not open', (tester) async {
    await boot(tester, termPort: true);
    await terms(tester, blocked(1));
    await emit(tester, {'event': 'net', 'level': 'down'});
    expect(tester.widget<PhoneButton>(find.widgetWithText(PhoneButton, '进去看')).onPressed, isNull);
  });

  testWidgets('six waiting show every row and no 还有 1 件', (tester) async {
    await boot(tester);
    await terms(tester, blocked(6));
    expect(find.byType(PhoneRow), findsNWidgets(5));
    expect(find.textContaining('还有'), findsNothing);
  });

  testWidgets('tapping a row keeps came from', (tester) async {
    await boot(tester);
    await terms(tester, blocked(2));
    await cameFromOpen(tester, 'm1/term:pty:w0');
    nav.notifyListeners();
    await tester.pump();
    await tester.tap(find.byType(PhoneRow).first);
    await tester.pump(const Duration(milliseconds: 400));
    expect(nav.cameFrom, 'm1/term:pty:w0');
  });

  testWidgets('got it on a message marks it handled, and is grey offline', (tester) async {
    final sync = _Sync(tmp.path)..status = StateStatus.connected;
    await boot(tester, sync: sync);
    sync.rows = [
      {'t': 'emit', 'level': 'info', 'eid': 'e1', 'id': 'm1', 'text': 'hi', 'at': 5},
    ];
    sync.push();
    await tester.pump();
    expect(find.text('hi'), findsOneWidget);
    await emit(tester, {'event': 'net', 'level': 'down'});
    expect(tester.widget<PhoneButton>(find.widgetWithText(PhoneButton, '知道了')).onPressed, isNull);
    await emit(tester, {'event': 'net', 'level': 'strong'});
    await tester.tap(find.text('知道了'));
    await tester.pump();
    expect(sync.handled, ['e1']);
    expect(find.text('hi'), findsNothing);
  });

  testWidgets('a catch-up that stopped short says there are earlier messages (phone-offline spec)', (tester) async {
    final sync = _Sync(tmp.path)..status = StateStatus.connected;
    await boot(tester, sync: sync);
    expect(find.text('还有更早的消息，断开太久，这里没补上。'), findsNothing);
    sync.earlier = true;
    sync.push();
    await tester.pump();
    expect(find.text('还有更早的消息，断开太久，这里没补上。'), findsOneWidget);
  });

  testWidgets('a new message does not take the place of the one being read; after 知道了 the newest is next', (tester) async {
    final sync = _Sync(tmp.path)..status = StateStatus.connected;
    await boot(tester, sync: sync);
    Map<String, Object?> msg(String eid, int at) => {'t': 'emit', 'level': 'info', 'eid': eid, 'id': 'm1', 'text': 'text-$eid', 'at': at};
    Finder onCard(String s) => find.descendant(of: find.byType(PhoneCard), matching: find.text(s));
    sync.rows = [msg('e1', 5), msg('e2', 6)];
    sync.push();
    await tester.pumpAndSettle();
    expect(onCard('text-e2'), findsOneWidget);
    sync.rows = [msg('e1', 5), msg('e2', 6), msg('e3', 7)];
    sync.push();
    await tester.pumpAndSettle();
    expect(onCard('text-e2'), findsOneWidget);
    expect(find.text('text-e3'), findsOneWidget);
    await tester.tap(find.text('知道了'));
    await tester.pumpAndSettle();
    expect(sync.handled, ['e2']);
    expect(onCard('text-e3'), findsOneWidget);
  });

  testWidgets('back from the background the newest message is on the card', (tester) async {
    final sync = _Sync(tmp.path)..status = StateStatus.connected;
    await boot(tester, sync: sync);
    Map<String, Object?> msg(String eid, int at) => {'t': 'emit', 'level': 'info', 'eid': eid, 'id': 'm1', 'text': 'text-$eid', 'at': at};
    Finder onCard(String s) => find.descendant(of: find.byType(PhoneCard), matching: find.text(s));
    sync.rows = [msg('e1', 5)];
    sync.push();
    await tester.pumpAndSettle();
    for (final s in [AppLifecycleState.inactive, AppLifecycleState.hidden]) {
      tester.binding.handleAppLifecycleStateChanged(s);
    }
    sync.rows = [msg('e1', 5), msg('e2', 6)];
    sync.push();
    for (final s in [AppLifecycleState.inactive, AppLifecycleState.resumed]) {
      tester.binding.handleAppLifecycleStateChanged(s);
    }
    await tester.pumpAndSettle();
    expect(onCard('text-e2'), findsOneWidget);
  });

  testWidgets('a device that wants its password: the card says so and its button asks for it', (tester) async {
    await boot(tester);
    final inner = t.onSend!;
    t.onSend = (m) => m['cmd'] == 'login_host'
        ? t.emit({'event': 'logged_in', 'req': m['req'], 'id': m['id'], 'name': 'mini'})
        : inner(m);
    await emit(tester, {'event': 'presence', 'id': 'm1', 'online': true});
    await emit(tester, {'event': 'presence', 'id': 'm1', 'online': false, 'error': 'password required'});
    final need = s.needs.singleWhere((n) => n.kind == NeedKind.device);
    expect(need.text, 'mini 需要密码');
    expect(find.text('mini 需要密码'), findsOneWidget);
    expect(find.widgetWithText(PhoneButton, '知道了'), findsNothing);
    await tester.tap(find.widgetWithText(PhoneButton, '输入密码'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('输入 mini 的密码'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('device-password')), 'right');
    await tester.pump();
    await tester.tap(find.text('确定'));
    await tester.runAsync(() async {
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(AlertDialog), findsNothing);
    expect(t.sent.where((m) => m['cmd'] == 'login_host').map((m) => (m['id'], m['password'])), [('m1', 'right')]);
  });

  testWidgets('a device that is just offline keeps 离线 and 知道了', (tester) async {
    await boot(tester);
    await emit(tester, {'event': 'presence', 'id': 'm1', 'online': true});
    await emit(tester, {'event': 'presence', 'id': 'm1', 'online': false, 'error': 'connect timed out'});
    expect(s.needs.singleWhere((n) => n.kind == NeedKind.device).text, 'mini 离线');
    expect(find.widgetWithText(PhoneButton, '知道了'), findsOneWidget);
    expect(find.widgetWithText(PhoneButton, '输入密码'), findsNothing);
  });

  testWidgets('got it on a resource ignores it, and it stays ignored', (tester) async {
    await boot(tester);
    await emit(tester, _load('m1'));
    expect(s.needs.any((n) => n.kind == NeedKind.resource), isTrue);
    await tester.tap(find.text('知道了'));
    await tester.pump();
    expect(s.needs.any((n) => n.kind == NeedKind.resource), isFalse);
    expect(s.quietNeeds.single.kind, NeedKind.resource);
    // Not for an hour: the same warning later is still ignored.
    await emit(tester, _load('m1'));
    expect(s.needs.any((n) => n.kind == NeedKind.resource), isFalse);
    await emit(tester, {'event': 'load', 'id': 'm1', 'gone': true});
  });

  testWidgets('came from row', (tester) async {
    await boot(tester);
    await terms(tester, blocked(1));
    await cameFromOpen(tester, 'm1/term:pty:w0');
    nav.notifyListeners();
    await tester.pump();
    expect(find.textContaining('刚才在：'), findsOneWidget);
    await tester.tap(find.text('进去看'));
    await tester.pump();
    expect(find.textContaining('刚才在：'), findsNothing);
    expect(nav.cameFrom, isNull);
  });

  // A session that is gone (closed, its host gone) has no 刚才在 row: a raw key is nothing to tap.
  testWidgets('came from a gone session shows no row', (tester) async {
    await boot(tester);
    await terms(tester, blocked(1));
    nav.cameFrom = 'm1/term:pty:gone';
    nav.notifyListeners();
    await tester.pump();
    expect(find.textContaining('刚才在'), findsNothing);
    expect(find.textContaining('term:pty:gone'), findsNothing);
  });

  testWidgets('a file of a card opened on its device: into the app once it is open, not before', (tester) async {
    // Something on the page never stops moving.
    Future<void> settle() async {
      for (var i = 0; i < 3; i++) {
        await tester.pump(const Duration(milliseconds: 400));
      }
    }

    final files = _Files();
    await boot(tester, files: files);
    await terms(tester, [
      {...blocked(1).single, 'files': 1},
    ]);
    await tester.tap(find.text('这个会话交出了 1 个文件'));
    await settle();
    await tester.tap(find.text('a.mov'));
    await tester.pump();
    files.gets.single.big(6 * 1024 * 1024);
    await settle();
    await tester.tap(find.text('在远端打开'));
    await settle();
    holdOpen = true;
    files.theres.single.$2.complete((app: 'com.x', name: 'X'));
    await settle();
    expect((held?['app'], nav.now), ('com.x', PhoneView.home));
    await emit(tester, {
      'event': 'opened', 'sid': ++sid, 'id': 'm1', 'app': 'com.x', 'path': 'lan', 'req': held!['req'], 'port': 5000 + sid, 'token': 'tk', //
    });
    expect((nav.now, nav.entered), (PhoneView.session, 'm1/com.x'));
  });

  testWidgets('home without service has no empty slots', (tester) async {
    await boot(tester);
    await terms(tester, blocked(1));
    expect(find.textContaining('消息'), findsNothing);
    expect(find.textContaining('0 个'), findsNothing);
    expect(find.byType(PhoneCard), findsOneWidget);
    expect(tester.widget<PhoneCard>(find.byType(PhoneCard)).item.line, isNotEmpty);
  });

  testWidgets('no devices shows add device', (tester) async {
    await boot(tester, noHosts: true);
    expect(find.text('我的设备'), findsOneWidget);
    expect(find.text('添加设备'), findsOneWidget);
    expect(find.textContaining('件等你'), findsNothing);
  });

  testWidgets('offline keeps last content and greys buttons', (tester) async {
    await boot(tester);
    await terms(tester, blocked(2));
    await emit(tester, {'event': 'net', 'level': 'down'});
    expect(find.byType(PhoneCard), findsOneWidget);
    expect(find.text('连不上，通了自动恢复'), findsOneWidget);
    await emit(tester, {'event': 'net', 'level': 'strong'});
    expect(find.text('连不上，通了自动恢复'), findsNothing);
  });

  testWidgets('reduce motion removes at once', (tester) async {
    await boot(tester, disableAnimations: true);
    await terms(tester, blocked(2));
    expect(find.byType(PhoneCard), findsOneWidget);
    await terms(tester, [blocked(2).last]);
    await tester.pump();
    expect(find.byType(PhoneCard), findsOneWidget);
    expect(find.text('1 件等你'), findsOneWidget);
    await terms(tester, []);
    await tester.pump();
    expect(find.byType(PhoneCard), findsNothing);
  });

  testWidgets('a tap on the 超过 5 个终端 card: 上岗, then the Host\'s settings saying it is starting', (tester) async {
    var now = DateTime(2026, 12, 10, 10);
    final link = FakeLink(comps: FakeComps(on: false))..config = null;
    await boot(tester, clock: () => now, hostLink: link);
    s.hub!.components['m1'] = [
      {'id': 'host', 'name': 'Host', 'on': false, 'supported': true, 'status': 'off'},
    ];
    s.hub!.termLists['m1'] = TermList('m1', terms: [
      for (var i = 0; i < 6; i++) TermRow('term:pty:$i', '$i', 'claude', null, 1, 0, 0, false, false, ps: TermPs('working', seq: 1)),
    ]);
    // Working for a minute without a break.
    s.needs;
    now = now.add(const Duration(seconds: 61));
    s.notifyListeners();
    await tester.pump();
    await tester.tap(find.textContaining('6 个终端在干活'));
    await tester.pumpAndSettle();
    expect(find.byType(HostOnboard), findsOneWidget);
    for (final k in ['onboard-next', 'onboard-next', 'onboard-go']) {
      await tester.tap(find.byKey(Key(k)));
      await tester.pumpAndSettle();
    }
    expect(link.inits, hasLength(1));
    expect(find.byType(HostSettingsPage), findsOneWidget);
    expect(find.text('上岗了，Host 正在启动'), findsOneWidget);
  });

  // ---- 画布 (canvas plan C U17, C14, C15) ----

  CanvasSummary ready(String project, String file, {int frames = 1, int? latest}) => CanvasSummary(
      project: project, state: SummaryState.ready, device: 'm1', canvases: [file], frames: frames, latest: latest);

  testWidgets('画布 sits between 在干活 and 我的设备 with one row per project with a canvas', (tester) async {
    await boot(tester, clock: () => DateTime(2026, 12, 14, 9));
    final at = DateTime(2026, 12, 14, 1, 20).millisecondsSinceEpoch ~/ 1000;
    final a = s.createProject('甲')!, b = s.createProject('乙')!, c = s.createProject('丙')!;
    s.canvasIndex.debugSummary(ready(a.id, 'canvas/进度.canvas', frames: 3, latest: at));
    s.canvasIndex.debugSummary(CanvasSummary(
        project: b.id,
        state: SummaryState.ready,
        device: 'm1',
        canvases: const ['canvas/发布.canvas', 'canvas/a.canvas']));
    s.canvasIndex.debugSummary(CanvasSummary(project: c.id, state: SummaryState.none, device: 'm1'));
    await tester.pump();
    expect(find.byKey(Key('home-canvas-${a.id}')), findsOneWidget);
    expect(find.byKey(Key('home-canvas-${b.id}')), findsOneWidget);
    expect(find.byKey(Key('home-canvas-${c.id}')), findsNothing);
    expect(find.text('甲 · 进度'), findsOneWidget);
    expect(find.text('乙 · 发布'), findsOneWidget, reason: 'the first canvas names the row');
    expect(find.text('3 个图 · 最新 01:20'), findsOneWidget);
    // Nothing working or done: above 我的设备.
    expect(tester.getTopLeft(find.text('画布')).dy, lessThan(tester.getTopLeft(find.text('我的设备')).dy));
    expect(tester.getTopLeft(find.text('画布')).dy, lessThan(tester.getTopLeft(find.text('甲 · 进度')).dy));
    // Working sessions: under the last of them.
    await terms(tester, many('k', 'working', 2));
    expect(find.text('在干活的'), findsOneWidget);
    expect(tester.getTopLeft(find.text('画布')).dy,
        greaterThan(tester.getTopLeft(find.text('codex · k1 · mini')).dy));
  });

  testWidgets('no section when no project has a canvas', (tester) async {
    await boot(tester);
    final a = s.createProject('甲')!;
    s.canvasIndex.debugSummary(CanvasSummary(project: a.id, state: SummaryState.noRepo));
    await tester.pump();
    expect(find.text('画布'), findsNothing);
    expect(find.byKey(Key('home-canvas-${a.id}')), findsNothing);
  });

  testWidgets('more than three folds', (tester) async {
    await boot(tester);
    final ids = [for (var i = 0; i < 5; i++) s.createProject('项目$i')!.id];
    for (final id in ids) {
      s.canvasIndex.debugSummary(ready(id, 'canvas/进度.canvas'));
    }
    await tester.pump();
    Finder rows() => find.byWidgetPredicate((w) => w.key is ValueKey<String> &&
        (w.key! as ValueKey<String>).value.startsWith('home-canvas-') &&
        (w.key! as ValueKey<String>).value != 'home-canvas-more');
    expect(rows(), findsNWidgets(3));
    expect(find.text('还有 2 个'), findsOneWidget);
    await tester.ensureVisible(find.byKey(const Key('home-canvas-more')));
    await tester.tap(find.byKey(const Key('home-canvas-more')));
    await tester.pump();
    expect(rows(), findsNWidgets(5));
    expect(find.byKey(const Key('home-canvas-more')), findsNothing);
  });

  testWidgets('a row opens the canvas page without dragging', (tester) async {
    final saved = newCanvasPane, savedCaps = caps;
    addTearDown(() {
      newCanvasPane = saved;
      caps = savedCaps;
    });
    caps = PlatformCaps.forOs('ios');
    final panes = <FakePane>[];
    newCanvasPane = () {
      final p = FakePane(() => Duration.zero);
      panes.add(p);
      return p;
    };
    await boot(tester);
    final a = s.createProject('甲')!;
    s.canvasIndex.debugSummary(ready(a.id, 'canvas/进度.canvas'));
    await tester.pump();
    await tester.tap(find.byKey(Key('home-canvas-${a.id}')));
    for (var i = 0; i < 4; i++) {
      await tester.pump(const Duration(milliseconds: 200));
    }
    expect(find.byType(CanvasPage), findsOneWidget);
    expect((s.canvas?.project, s.canvas?.drag, s.canvas?.touch), (a.id, false, true));
    expect(s.canvasShown, isFalse, reason: 'a page of the browser, not the main area');
    // 完成: the page goes, and the canvas with it.
    await tester.tap(find.byKey(const Key('doc-done')));
    for (var i = 0; i < 4; i++) {
      await tester.pump(const Duration(milliseconds: 200));
    }
    expect(find.byType(CanvasPage), findsNothing);
    expect(s.canvas, isNull);
    expect(panes.single.calls, contains('close'));
  });

  group('还没有设备 (first-run 5.1)', () {
    late PlatformCaps was;
    String? clip;
    Completer<void>? gate;
    var scans = 0;
    ScanResult scanned = const ScanCancelled();
    const connect = 'rapp-connect:aeaaabbccdd';

    setUp(() {
      was = caps;
      caps = PlatformCaps.forOs('ios');
      clip = null;
      gate = null;
      scans = 0;
      scanned = const ScanCancelled();
    });
    tearDown(() => caps = was);

    Future<void> settle(WidgetTester tester) async {
      for (var i = 0; i < 6; i++) {
        await tester.runAsync(flush);
        await tester.pump();
      }
    }

    /// Home with no devices: the hub reads the connect string as 书房 and adds it once [gate] (if any) opens; the
    /// clipboard holds [clip]; the scanner reads [scanned].
    Future<void> bootEmpty(WidgetTester tester) async {
      await boot(tester, noHosts: true);
      s.openDemo = () {};
      s.scanQr = (_) async {
        scans++;
        return scanned;
      };
      final base = t.onSend;
      t.onSend = (m) async {
        final req = m['req'];
        if (m['cmd'] == 'read_connect') {
          t.emit({'event': 'connect_read', 'req': req, 'id': '123456789', 'name': '书房'});
        } else if (m['cmd'] == 'add_connect') {
          await gate?.future;
          t.emit({'event': 'host_added', 'req': req, 'id': '123456789', 'name': '书房'});
        } else {
          base?.call(m);
        }
      };
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform,
          (call) async => call.method == 'Clipboard.getData' && clip != null ? <String, dynamic>{'text': clip} : null);
      addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
      t.emit({'event': 'hosts', 'hosts': []});
      await settle(tester);
    }

    final card = find.byKey(const Key('lan-start'));
    Finder inCard(String w) => find.descendant(of: card, matching: find.text(w));

    Future<void> tapKey(WidgetTester tester, String key) async {
      await tester.ensureVisible(find.byKey(Key(key)));
      await tester.pump();
      await tester.tap(find.byKey(Key(key)));
      await settle(tester);
    }

    List<Object?> sent(String cmd) => [for (final m in t.sent) if (m['cmd'] == cmd) m['text']];

    testWidgets('one main button, 扫码添加, then 粘贴连接串, 手动填 ID 和密码, 看演示 and the hint', (tester) async {
      await bootEmpty(tester);
      expect(inCard('还没有设备'), findsOneWidget);
      final primaries = tester
          .widgetList<PhoneButton>(find.descendant(of: card, matching: find.byType(PhoneButton)))
          .where((b) => b.primary)
          .toList();
      expect(primaries.map((b) => b.label), ['扫码添加']);
      const order = ['扫码添加', '粘贴连接串', '手动填 ID 和密码', '看演示', '在电脑的 rApp 里能看到二维码', '离开 Wi-Fi 也想连？'];
      for (final w in order) {
        expect(inCard(w), findsOneWidget, reason: w);
      }
      final ys = [for (final w in order) tester.getTopLeft(inCard(w)).dy];
      for (var i = 1; i < ys.length; i++) {
        expect(ys[i], greaterThan(ys[i - 1]), reason: order[i]);
      }
      expect(find.text('没有等你的。'), findsOneWidget); // home keeps its own line
      expect(tester.takeException(), isNull);
    });

    testWidgets('扫码添加 opens the scanner at once, not the add form, and a read code adds the device', (tester) async {
      await bootEmpty(tester);
      scanned = const ScanRead(connect);
      await tapKey(tester, 'lan-start-scan');
      expect(scans, 1);
      expect(nav.now, PhoneView.home);
      expect(s.addDeviceAsked, isFalse);
      expect(sent('add_connect'), [connect]);
      expect(find.text('已加上 书房'), findsOneWidget);
      // The hub lists it: the card goes, what was said stays.
      t.emit({'event': 'hosts', 'hosts': [{'id': '123456789', 'name': '书房'}]});
      await settle(tester);
      expect(card, findsNothing);
      expect(find.text('已加上 书房'), findsOneWidget);
    });

    testWidgets('粘贴连接串 with nothing usable on the clipboard says 剪贴板里没有连接串 and asks the hub nothing', (tester) async {
      await bootEmpty(tester);
      for (final c in [null, '', '123456789@10.0.0.2']) {
        clip = c;
        await tapKey(tester, 'lan-start-paste');
        expect(inCard('剪贴板里没有连接串'), findsOneWidget, reason: '$c');
      }
      expect(t.sent.where((m) => m['cmd'] == 'read_connect'), isEmpty);
      expect(t.sent.where((m) => m['cmd'] == 'add_connect'), isEmpty);
    });

    testWidgets('粘贴连接串 with a connect string adds it the way the form does: 已加上 书房', (tester) async {
      await bootEmpty(tester);
      clip = connect;
      await tapKey(tester, 'lan-start-paste');
      expect(sent('read_connect'), [connect]);
      expect(sent('add_connect'), [connect]);
      expect(find.text('已加上 书房'), findsOneWidget);
      expect(find.byKey(const Key('lan-start-error')), findsNothing);
    });

    testWidgets('a second tap while one is connecting does nothing', (tester) async {
      await bootEmpty(tester);
      gate = Completer<void>();
      clip = connect;
      scanned = const ScanRead(connect);
      await tapKey(tester, 'lan-start-paste');
      expect(inCard('正在连接 书房…'), findsOneWidget);
      await tapKey(tester, 'lan-start-paste');
      await tapKey(tester, 'lan-start-scan');
      expect(t.sent.where((m) => m['cmd'] == 'add_connect').length, 1);
      expect(scans, 0);
      gate!.complete();
      await settle(tester);
      expect(find.text('已加上 书房'), findsOneWidget);
    });

    testWidgets('camera refused: the card says so with 去设置', (tester) async {
      await bootEmpty(tester);
      scanned = const ScanDenied();
      await tapKey(tester, 'lan-start-scan');
      expect(inCard(cameraDeniedText), findsOneWidget);
      expect(find.byKey(const Key('lan-start-settings')), findsOneWidget);
      expect(find.byKey(const Key('lan-start-paste')), findsOneWidget);
      expect(find.byKey(const Key('lan-start-add')), findsOneWidget);
      // Paste still works after it.
      clip = connect;
      await tapKey(tester, 'lan-start-paste');
      expect(sent('add_connect'), [connect]);
    });

    testWidgets('scan closed without a code: nothing said, nothing sent', (tester) async {
      await bootEmpty(tester);
      scanned = const ScanCancelled();
      await tapKey(tester, 'lan-start-scan');
      expect(scans, 1);
      expect(find.byKey(const Key('lan-start-error')), findsNothing);
      expect(t.sent.where((m) => m['cmd'] == 'read_connect'), isEmpty);
    });

    testWidgets('手动填 ID 和密码 opens the add form that was there before', (tester) async {
      await bootEmpty(tester);
      await tester.ensureVisible(find.byKey(const Key('lan-start-add')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('lan-start-add')));
      await tester.pump(const Duration(milliseconds: 400));
      expect(s.addDeviceAsked, isTrue);
      expect(nav.now, PhoneView.devices);
      expect(scans, 0);
    });

    testWidgets('离开 Wi-Fi 也想连？ only where no access is set', (tester) async {
      await bootEmpty(tester);
      expect(find.byKey(const Key('lan-start-access')), findsOneWidget);
      s.setRelaySet(true);
      await tester.pump();
      expect(find.text('离开 Wi-Fi 也想连？'), findsNothing);
      expect(find.byKey(const Key('lan-start-access')), findsNothing);
    });

    testWidgets('no jargon on the card', (tester) async {
      await bootEmpty(tester);
      expectNoJargon(tester, card);
      expect(find.descendant(of: card, matching: find.textContaining('接入点')), findsNothing);
      expect(find.descendant(of: card, matching: find.textContaining('key')), findsNothing);
      // Nor once it has something to say.
      scanned = const ScanDenied();
      await tapKey(tester, 'lan-start-scan');
      expectNoJargon(tester, card);
    });
  });
}
