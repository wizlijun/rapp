import 'dart:io';

import 'package:flutter/material.dart';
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
import 'package:rapp/ui/tokens.dart';

import '../canvas/fake_canvas.dart' show FakePane;
import '../fakes.dart';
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
}
