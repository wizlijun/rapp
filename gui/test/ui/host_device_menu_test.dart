import 'dart:async';
import 'dart:io';

import 'package:flutter/gestures.dart' show kSecondaryMouseButton;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/host_settings_model.dart' show HostActResult;
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/components_page.dart';
import 'package:rapp/ui/host_onboard.dart';
import 'package:rapp/ui/host_profile_page.dart' show HostProfilePage;
import 'package:rapp/ui/host_settings_page.dart' show hostSetUpWord;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/overview_model.dart' show WallFilter;
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import 'helpers.dart';

/// Presence by hand; what is said and switched, recorded.
class _State extends MainState {
  _State({required super.hub, required super.data, required super.prefs, super.port, super.monitor});
  final presence = <String, HostPresence>{};
  final said = <String>[];

  /// 立即上岗 by hand (null: as the app does it), and the devices it was asked for.
  HostActResult? onboardAnswer;
  final onboards = <String>[];

  @override
  Future<HostActResult?> onboardHost(String deviceId, {bool reveal = true}) {
    final a = onboardAnswer;
    if (a == null) return super.onboardHost(deviceId, reveal: reveal);
    onboards.add(deviceId);
    return Future.value(a);
  }
  _Source? source;

  @override
  HostPresence? hostPresenceOf(String deviceId) => presence[deviceId];

  @override
  ComponentsSource? hostComponentsOf(String deviceId) => source;

  @override
  void say(String words) => said.add(words);

  bool _gone = false;

  @override
  void dispose() {
    // Once only: a test may dispose it before its tear-down does.
    if (_gone) return;
    _gone = true;
    super.dispose();
  }
}

/// The Host component of d1: off at rev 3; the replies a switch gets, in order (the last one again after that).
class _Source extends ChangeNotifier implements ComponentsSource {
  _Source([List<ComponentSet>? replies]) : replies = replies ?? [_on(4)];
  final List<ComponentSet> replies;
  final sets = <String>[];

  /// When set, a switch waits for it.
  Future<ComponentSet>? gate;
  @override
  String get deviceName => 'mini';
  @override
  String? get deviceId => 'd1';
  @override
  List<ComponentItem>? get items => const [ComponentItem(id: 'host', name: 'Host', rev: 3)];
  @override
  bool get old => false;
  @override
  bool get offline => false;
  @override
  Future<void> refresh() async {}
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    sets.add('$component $on rev=$rev');
    final g = gate;
    if (g != null) return g;
    return replies.length > 1 ? replies.removeAt(0) : replies.first;
  }
}

ComponentSet _on(int rev) => ComponentSet(ComponentItem(id: 'host', name: 'Host', on: true, rev: rev));
ComponentSet _stale(int rev) => ComponentSet(ComponentItem(id: 'host', name: 'Host', rev: rev), stale: true);

class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);

  void setStatus() {
    status = const ServiceStatus(id: 'L1', name: 'Studio', sessions: []);
    notifyListeners();
  }
}

const _name = 'Taichi Mori';

void main() {
  late FakeTransport t;
  late _State s;
  late _Mon m;
  late Directory tmp;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() => tmp = Directory.systemTemp.createTempSync('host_device_menu_test'));
  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> boot(WidgetTester tester) async {
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    t = FakeTransport();
    t.onSend = (msg) {
      if (msg['cmd'] == 'hosts') {
        t.emit({
          'event': 'hosts', 'req': msg['req'],
          'hosts': [
            {'id': 'd1', 'name': 'mini'},
          ],
        });
      } else if (msg['cmd'] == 'apps') {
        t.emit({'event': 'apps', 'req': msg['req'], 'id': msg['id'], 'path': 'lan', 'apps': []});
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
    });
    s.toggleOverview();
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 700, child: Overview(state: s, monitor: m))));
    await tester.pump();
  }

  Future<void> present(WidgetTester tester, String id, HostPresence? p) async {
    if (p == null) {
      s.presence.remove(id);
    } else {
      s.presence[id] = p;
    }
    s.notifyListeners();
    await tester.pump();
  }

  Future<void> openMenu(WidgetTester tester, [String column = 'd1']) async {
    await tester.tap(find.byKey(Key('column-$column-menu')));
    await tester.pumpAndSettle();
  }

  Future<void> closeMenu(WidgetTester tester) async {
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
  }

  Finder hostItem([String column = 'd1']) => find.byKey(Key('column-menu-host-$column'));

  /// The menu's rows that are about the Host (SF-261213-22): its own one, and anything that puts it to work or off.
  Finder hostRows() => find.descendant(
      of: find.byKey(const Key('card-menu')),
      matching: find.byWidgetPredicate((w) {
        final k = '${w.key}';
        return k.contains('column-menu-host') || k.contains('host-menu-');
      }));

  /// No row of the menu says 上岗 or 下岗 but the Host's own one, and that one only where it is the one thing to do.
  void noWorkRows() {
    for (final words in ['立即上岗', '重新上岗…', '重新上岗', '下岗', '下岗…', '创建 Host…']) {
      expect(find.descendant(of: find.byKey(const Key('card-menu')), matching: find.text(words)), findsNothing, reason: words);
    }
  }

  testWidgets('menu_by_presence', (tester) async {
    await boot(tester);
    for (final (p, words) in [
      (const HostPresence(HostKind.none, _name), '设置 Host…'),
      (const HostPresence(HostKind.off, _name), '唤醒 Taichi Mori'),
      (const HostPresence(HostKind.starting, _name), 'Taichi Mori正在起来 · 立即上岗'),
      (const HostPresence(HostKind.failed, _name, reason: '桌面没登录'), 'Taichi Mori没起来 · 打开设置'),
      (const HostPresence(HostKind.on, _name, termId: 'term:pty:h'), 'Host · Taichi Mori'),
    ]) {
      await present(tester, 'd1', p);
      // The open column, then its folded strip: the same one row.
      for (final folded in [false, true]) {
        s.foldDevice('d1', folded);
        await tester.pump();
        if (folded) {
          await tester.tapAt(tester.getCenter(find.byKey(const Key('column-d1-folded'))), buttons: kSecondaryMouseButton);
          await tester.pumpAndSettle();
        } else {
          await openMenu(tester);
        }
        final why = '${p.kind}${folded ? ' folded' : ''}';
        expect(hostRows(), findsOneWidget, reason: why);
        expect(find.descendant(of: hostItem(), matching: find.text(words)), findsOneWidget, reason: why);
        noWorkRows();
        // First of all.
        final rows = find.descendant(of: find.byKey(const Key('card-menu')), matching: find.byType(InkWell));
        expect(tester.getTopLeft(hostItem()).dy, tester.getTopLeft(rows.first).dy, reason: why);
        await closeMenu(tester);
      }
      s.foldDevice('d1', false);
      await tester.pump();
    }
    // Offline or not supported: no row.
    await present(tester, 'd1', null);
    await openMenu(tester);
    expect(hostRows(), findsNothing);
    expect(find.byKey(const Key('column-menu-reconnect-d1')), findsOneWidget);
  });

  testWidgets('the one row on 本机 too, and 设置 Host says what 需要你 says', (tester) async {
    await boot(tester);
    m.setStatus();
    s.openLocalColumn(true);
    for (final kind in HostKind.values) {
      await present(tester, 'L1', HostPresence(kind, _name, termId: kind == HostKind.on ? 'term:pty:h' : null));
      await openMenu(tester, 'local');
      expect(hostRows(), findsOneWidget, reason: '$kind');
      noWorkRows();
      if (kind == HostKind.none) {
        // The same words as 需要你's 「设置 Host ›」 and the phone's card, which open the same 上岗.
        expect(find.descendant(of: hostItem('local'), matching: find.text('$hostSetUpWord…')), findsOneWidget);
        expect(hostSetUpWord, '设置 Host');
      }
      await closeMenu(tester);
    }
  });

  testWidgets('starting: the row puts it to work now', (tester) async {
    await boot(tester);
    s.onboardAnswer = const HostActResult(ok: true);
    await present(tester, 'd1', const HostPresence(HostKind.starting, _name));
    await openMenu(tester);
    await tester.tap(hostItem());
    await tester.pumpAndSettle();
    expect(s.onboards, ['d1']);
    expect(s.said, ['Taichi Mori上岗了']);
  });

  testWidgets('failed: the row opens its settings', (tester) async {
    await boot(tester);
    await present(tester, 'd1', const HostPresence(HostKind.failed, _name, reason: '桌面没登录'));
    await openMenu(tester);
    await tester.tap(hostItem());
    for (var i = 0; i < 10; i++) {
      await tester.pump(const Duration(milliseconds: 100));
    }
    // No settings link in this test's tree: openHostSettings takes it to the Host's profile page, as it does there.
    expect(find.byType(HostProfilePage), findsOneWidget);
    expect(s.onboards, isEmpty);
  });

  testWidgets('local_menu_always_has_fold', (tester) async {
    // No service of its own here: 本机 has no 组件…, 项目 or 终端 app….
    final saved = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = saved);
    await boot(tester);
    s.openLocalColumn(true);
    await tester.pump();
    expect(find.byKey(const Key('column-local')), findsOneWidget);
    // No Host either: the menu is there all the same, with 折叠 alone.
    await openMenu(tester, 'local');
    final rows = find.descendant(of: find.byKey(const Key('card-menu')), matching: find.byType(InkWell));
    expect(rows, findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('column-menu-fold-local')), matching: find.text('折叠')), findsOneWidget);
    await closeMenu(tester);
    m.setStatus();
    await present(tester, 'L1', const HostPresence(HostKind.none, _name));
    await openMenu(tester, 'local');
    expect(find.descendant(of: hostItem('local'), matching: find.text('设置 Host…')), findsOneWidget);
    expect(tester.getTopLeft(hostItem('local')).dy, tester.getTopLeft(rows.first).dy, reason: 'first of all');
  });

  testWidgets('device_menu_host_first', (tester) async {
    await boot(tester);
    await present(tester, 'd1', const HostPresence(HostKind.on, _name, termId: 'term:pty:h'));
    final name = find.descendant(of: find.byKey(const Key('column-d1')), matching: find.text('mini')).first;
    final rows = find.descendant(of: find.byKey(const Key('card-menu')), matching: find.byType(InkWell));
    void hostFirst() {
      expect(find.descendant(of: hostItem(), matching: find.text('Host · Taichi Mori')), findsOneWidget);
      expect(tester.getTopLeft(hostItem()).dy, tester.getTopLeft(rows.first).dy);
    }

    // A long-press on the name: the device in short on top, the Host first.
    await tester.longPress(name);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu-preview')), findsOneWidget);
    hostFirst();
    await closeMenu(tester);
    // A tap on the name does nothing.
    await tester.tap(name);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu')), findsNothing);
    // A right-click: the same rows, no preview.
    await tester.tapAt(tester.getCenter(name), buttons: kSecondaryMouseButton);
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('card-menu-preview')), findsNothing);
    hostFirst();
    // 折叠 from the menu; the strip's menu still has the Host first.
    await tester.tap(find.byKey(const Key('column-menu-fold-d1')));
    await tester.pumpAndSettle();
    expect(s.deviceFolded('d1'), isTrue);
    await tester.tapAt(tester.getCenter(find.byKey(const Key('column-d1-folded'))), buttons: kSecondaryMouseButton);
    await tester.pumpAndSettle();
    hostFirst();
    expect(find.descendant(of: find.byKey(const Key('column-menu-fold-d1')), matching: find.text('展开')), findsOneWidget);
    await closeMenu(tester);
  });

  testWidgets('none_opens_setup', (tester) async {
    await boot(tester);
    await present(tester, 'd1', const HostPresence(HostKind.none, _name));
    await openMenu(tester);
    await tester.tap(hostItem());
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.byType(HostOnboard), findsOneWidget);
  });

  testWidgets('wake_sets_on_then_reveals', (tester) async {
    await boot(tester);
    s.source = _Source();
    await present(tester, 'd1', const HostPresence(HostKind.off, _name));
    await openMenu(tester);
    await tester.tap(hostItem());
    await tester.pumpAndSettle();
    expect(s.source!.sets, ['host true rev=3']);
    expect(s.said, ['Taichi Mori正在起来']);
    s.presence['d1'] = const HostPresence(HostKind.starting, _name);
    s.notifyListeners();
    await tester.pump(const Duration(seconds: 10));
    expect(s.revealing.value, isNull);
    s.presence['d1'] = const HostPresence(HostKind.on, _name, termId: 'term:pty:h');
    s.notifyListeners();
    await tester.pump();
    // Nothing on the wall takes it (no row for the Host here): it waits for the card.
    expect(s.revealing.value, 'host-slot-d1');
    await tester.pump(const Duration(seconds: 30));
    expect(s.said, ['Taichi Mori正在起来'], reason: 'up in time: no 没起来');
  });

  testWidgets('wake_stale_retries_once', (tester) async {
    await boot(tester);
    s.source = _Source([_stale(5), _on(6)]);
    await present(tester, 'd1', const HostPresence(HostKind.off, _name));
    s.wakeHost('d1');
    await tester.pump();
    expect(s.source!.sets, ['host true rev=3', 'host true rev=5']);
    expect(s.said, ['Taichi Mori正在起来']);
    await tester.pump(MainState.hostWakeWait);
  });

  testWidgets('wake_timeout_says_reason', (tester) async {
    await boot(tester);
    s.source = _Source();
    await present(tester, 'd1', const HostPresence(HostKind.off, _name));
    s.wakeHost('d1');
    await tester.pump();
    s.presence['d1'] = const HostPresence(HostKind.starting, _name);
    await tester.pump(const Duration(seconds: 29));
    expect(s.said, ['Taichi Mori正在起来']);
    await tester.pump(const Duration(seconds: 1));
    expect(s.said, ['Taichi Mori正在起来', 'Taichi Mori没起来：组件开了，但终端没出来']);
    expect(s.revealing.value, isNull);

    // The component says why: that is the reason.
    s.said.clear();
    s.presence['d1'] = const HostPresence(HostKind.off, _name);
    s.wakeHost('d1');
    await tester.pump();
    s.presence['d1'] = const HostPresence(HostKind.failed, _name, reason: '桌面没登录');
    await tester.pump(MainState.hostWakeWait);
    expect(s.said, ['Taichi Mori正在起来', 'Taichi Mori没起来：桌面没登录']);
  });

  testWidgets('wake_twice_one_request', (tester) async {
    await boot(tester);
    s.source = _Source();
    await present(tester, 'd1', const HostPresence(HostKind.off, _name));
    s.wakeHost('d1');
    s.wakeHost('d1');
    await tester.pump();
    s.wakeHost('d1');
    await tester.pump();
    expect(s.source!.sets, ['host true rev=3']);
    expect(s.said, ['Taichi Mori正在起来']);
    await tester.pump(MainState.hostWakeWait);
  });

  testWidgets('on_reveals_and_unfolds', (tester) async {
    await boot(tester);
    await present(tester, 'd1', const HostPresence(HostKind.on, _name, termId: 'term:pty:h'));
    await openMenu(tester);
    await tester.tap(hostItem());
    await tester.pump();
    expect(s.revealing.value, 'host-slot-d1');

    // A folded column opens, the counts row's filter goes; 「还有 N 个」 opens when the card is under it.
    s.revealing.value = null;
    s.foldDevice('d1', true);
    s.toggleWallFilter(WallFilter.streaming);
    expect(s.deviceFolded('d1'), isTrue);
    s.revealCard('host-slot-d1', device: 'd1');
    expect(s.deviceFolded('d1'), isFalse);
    expect(s.wallFilter, isNull);
    expect(s.revealing.value, 'host-slot-d1');
    expect(s.columnMoreOpen('d1'), isFalse);
    s.revealCard('block-d1/x', device: 'd1', column: 'd1');
    expect(s.columnMoreOpen('d1'), isTrue);
    expect(s.revealing.value, 'block-d1/x');
    await tester.pump(MainState.revealHold);
  });

  testWidgets('reveal_dropped_when_nothing_takes_it', (tester) async {
    await boot(tester);
    // No card on the wall has this key (全景 elsewhere, say): it is dropped after a moment, not kept for later.
    s.revealCard('host-slot-d1', device: 'd1');
    await tester.pump(MainState.revealHold - const Duration(milliseconds: 1));
    expect(s.revealing.value, 'host-slot-d1');
    await tester.pump(const Duration(milliseconds: 1));
    expect(s.revealing.value, isNull);

    // A newer ask is not dropped by the older one's clock.
    s.revealCard('host-slot-d1', device: 'd1');
    await tester.pump(const Duration(seconds: 1));
    s.revealCard('block-d1/x', device: 'd1');
    await tester.pump(const Duration(seconds: 1, milliseconds: 500));
    expect(s.revealing.value, 'block-d1/x');
    await tester.pump(const Duration(milliseconds: 500));
    expect(s.revealing.value, isNull);
  });

  testWidgets('wake_failed_says_at_once', (tester) async {
    await boot(tester);
    s.source = _Source();
    await present(tester, 'd1', const HostPresence(HostKind.off, _name));
    s.wakeHost('d1');
    await tester.pump();
    s.presence['d1'] = const HostPresence(HostKind.failed, _name, reason: '同名终端');
    s.notifyListeners();
    await tester.pump();
    expect(s.said, ['Taichi Mori正在起来', 'Taichi Mori没起来：同名终端']);
    // Not said again when the wait would have ended.
    await tester.pump(MainState.hostWakeWait);
    expect(s.said, hasLength(2));
  });

  testWidgets('wake_stale_after_dispose_says_nothing', (tester) async {
    await boot(tester);
    final gate = Completer<ComponentSet>();
    s.source = _Source([_stale(5)])..gate = gate.future;
    await present(tester, 'd1', const HostPresence(HostKind.off, _name));
    s.wakeHost('d1');
    await tester.pump();
    await tester.pumpWidget(const SizedBox());
    s.dispose();
    gate.complete(_stale(5));
    await tester.pump();
    expect(s.said, isEmpty);
  });

  testWidgets('立即上岗 through the hub: switched on when off, then host_act onboard, then its card', (tester) async {
    final saved = caps;
    caps = PlatformCaps.forOs('ios');
    addTearDown(() => caps = saved);
    await boot(tester);
    final acts = <Map<String, dynamic>>[];
    final before = t.onSend;
    var answer = <String, dynamic>{'ok': true, 'act': 'onboard', 'term': 'term:pty:h'};
    t.onSend = (msg) {
      if (msg['cmd'] != 'host_act') return before?.call(msg);
      acts.add(msg);
      t.emit({...answer, 'event': 'host_act', 'req': msg['req'], 'id': msg['id']});
    };
    s.source = _Source();
    await present(tester, 'd1', const HostPresence(HostKind.off, _name));
    HostActResult? got;
    unawaited(s.onboardHost('d1').then((r) => got = r));
    await tester.runAsync(() async {
      for (var i = 0; i < 20 && acts.isEmpty; i++) {
        await flush();
      }
    });
    expect(s.source!.sets, ['host true rev=3']);
    expect(acts.single, containsPair('act', 'onboard'));
    expect(acts.single, containsPair('id', 'd1'));
    await tester.runAsync(() async {
      for (var i = 0; i < 20 && got == null; i++) {
        await flush();
      }
    });
    // Answered, but its terminal is not in the list yet: it waits for it, then goes to its card.
    expect(got, isNull);
    s.presence['d1'] = const HostPresence(HostKind.on, _name, termId: 'term:pty:h');
    s.notifyListeners();
    await tester.pump();
    await tester.runAsync(() async {
      for (var i = 0; i < 20 && got == null; i++) {
        await flush();
      }
    });
    expect(got!.ok, isTrue);
    expect(s.revealing.value, 'host-slot-d1');

    // The device says why it did not come up: that is the result; no card.
    s.revealing.value = null;
    answer = {'ok': false, 'act': 'onboard', 'error': '终端没出来'};
    s.presence['d1'] = const HostPresence(HostKind.starting, _name);
    got = null;
    unawaited(s.onboardHost('d1').then((r) => got = r));
    await tester.runAsync(() async {
      for (var i = 0; i < 20 && got == null; i++) {
        await flush();
      }
    });
    expect((got!.ok, got!.error), (false, '终端没出来'));
    expect(s.source!.sets, hasLength(1), reason: 'already on: not switched again');
    expect(s.revealing.value, isNull);
    await tester.pump(MainState.revealHold);
  });
}
