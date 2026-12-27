// 「清理」: one tap closes a device's empty text terminals (term-clean spec §7).
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/devices_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/local_terms.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/term_clean.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import 'helpers.dart';

/// 本机's service, by hand: its id, its terminal list, and its 清理 as [clean] answers it.
class _Mon extends ServiceMonitor {
  _Mon(this.clean) : super(readToken: () async => null);
  final FakeClean clean;

  void setUp(String id, TermList terms) {
    status = ServiceStatus(id: id, name: 'Studio', sessions: const []);
    localTerms = terms;
    notifyListeners();
  }

  Map<String, dynamic> _ask(Map<String, dynamic> cmd) {
    final r = clean.reply(cmd)!;
    if (r['error'] != null) throw ServiceException('${r['error']}');
    return r;
  }

  @override
  Future<CleanResult> termClean({bool dry = false, List<String> terms = const [], List<String> keys = const []}) async =>
      CleanResult.fromJson(_ask({'cmd': 'term_clean_app', if (dry) 'dry': true else ...{'terms': terms, 'keys': keys}}));

  @override
  Future<CleanUndone> termCleanUndo(List<String> keys) async =>
      CleanUndone.fromJson(_ask({'cmd': 'term_clean_undo_app', 'keys': keys}));
}

void main() {
  late FakeTransport t;
  late MainState s;
  late FakeClean clean;
  late Directory tmp;
  // Whether each device's list says it can clean.
  late Map<String, bool> cleans;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  Map<String, dynamic> termsEvent(String id, [Object? req]) => {
        'event': 'terms',
        'req': ?req,
        'id': id,
        'path': 'lan',
        'terms': [],
        'hosts': [
          {'host': null, 'launchers': ['Terminal'], if (cleans[id] == true) 'clean': true},
        ],
      };

  Future<void> boot(WidgetTester tester, {List<String> devices = const ['d1'], _Mon? monitor}) async {
    t = FakeTransport();
    t.onSend = (m) {
      if (clean.answer(t, m)) return;
      switch (m['cmd']) {
        case 'hosts':
          t.emit({
            'event': 'hosts', 'req': m['req'],
            'hosts': [for (final d in devices) {'id': d, 'name': d == 'd1' ? 'mini' : d}],
          });
        case 'apps':
          t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
        case 'terms':
          t.emit(termsEvent(m['id'] as String, m['req']));
      }
    };
    s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), monitor: monitor);
    addTearDown(s.dispose);
    await tester.runAsync(() async {
      for (var i = 0; i < 6; i++) {
        await flush();
      }
    });
    t.emit({
      'event': 'hosts',
      'hosts': [for (final d in devices) {'id': d, 'name': d == 'd1' ? 'mini' : d}],
    });
    for (final d in devices) {
      t.emit(termsEvent(d));
    }
    await tester.runAsync(flush);
  }

  /// A page with one button that cleans [id] (d1), as the device's 「清理」 does.
  Future<void> page(WidgetTester tester, [String id = 'd1']) async {
    await tester.pumpWidget(wrap(Builder(
      builder: (context) => TextButton(key: const Key('go'), onPressed: () => cleanTermsOf(context, s, id), child: const Text('go')),
    )));
  }

  Future<void> ok(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('clean-ok')));
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 400));
  }

  Future<void> go(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('go')));
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 400));
  }

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('term_clean_test');
    clean = FakeClean();
    cleans = {'d1': true};
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  Map<String, Object?> live(String key, String name, String why) => {'key': key, 'id': 'term:pty:$key', 'name': name, 'why': why};
  Map<String, Object?> gone(String key, String name) => {'key': key, 'name': name, 'why': 'saved'};

  testWidgets('no empty terminals says so', (tester) async {
    await boot(tester);
    await page(tester);
    await go(tester);
    expect(find.text('没有空终端'), findsOneWidget);
    expect(find.byKey(const Key('clean-dialog')), findsNothing);
    expect(clean.asked.single['dry'], isTrue);
    expect(clean.closes, isEmpty);
  });

  testWidgets('the list shows each name and why, and closes only on OK', (tester) async {
    await boot(tester);
    clean.terms = [live('a', 'zsh · ~/w', 'idle'), live('b', 'claude · rapp', 'done')];
    clean.saved = [gone('c', 'old · ~/x')];
    await page(tester);
    await go(tester);
    expect(find.text('关掉 3 个空终端？'), findsOneWidget);
    for (final words in ['zsh · ~/w', 'claude · rapp', 'old · ~/x', '只开着 shell，没跑过程序', '程序已经退出，只剩 shell', '断开过，在恢复框里']) {
      expect(find.text(words), findsOneWidget, reason: words);
    }
    // 取消 is the default: Return keeps them.
    expect(Focus.of(tester.element(find.text('取消'))).hasFocus, isTrue);
    await tester.tap(find.byKey(const Key('clean-cancel')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('clean-dialog')), findsNothing);
    expect(clean.closes, isEmpty);

    await go(tester);
    await tester.tap(find.byKey(const Key('clean-ok')));
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 400));
    expect(clean.closes.single['terms'], ['term:pty:a', 'term:pty:b']);
    expect(clean.closes.single['keys'], ['c']);
    expect(find.text('关掉了 3 个空终端'), findsOneWidget);
  });

  testWidgets('one that got busy is left, and said so', (tester) async {
    await boot(tester);
    clean.terms = [live('a', 'zsh', 'idle'), live('b', 'zsh 2', 'idle')];
    clean.busy = {'term:pty:b'};
    await page(tester);
    await go(tester);
    await tester.tap(find.byKey(const Key('clean-ok')));
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('关掉了 1 个空终端 · 1 个刚有动静，留着'), findsOneWidget);
  });

  testWidgets('undo within 5 s brings them back', (tester) async {
    await boot(tester);
    clean.terms = [live('a', 'zsh', 'idle')];
    clean.saved = [gone('c', 'old')];
    await page(tester);
    await go(tester);
    await tester.tap(find.byKey(const Key('clean-ok')));
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('撤销'), findsOneWidget);
    await tester.pump(const Duration(seconds: 3));
    await tester.tap(find.text('撤销'));
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 400));
    expect(clean.undos.single['keys'], ['a', 'c']);
    expect(clean.undos.single['id'], 'd1');
    expect(find.text('找回了 2 个'), findsOneWidget);
  });

  testWidgets('撤销 goes after 5 s', (tester) async {
    await boot(tester);
    clean.terms = [live('a', 'zsh', 'idle')];
    await page(tester);
    await go(tester);
    await tester.tap(find.byKey(const Key('clean-ok')));
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 400));
    expect(find.text('撤销'), findsOneWidget);
    await tester.pump(cleanUndoFor);
    await tester.pumpAndSettle();
    expect(find.text('撤销'), findsNothing);
    expect(clean.undos, isEmpty);
  });

  testWidgets('an old device is said to be too old', (tester) async {
    await boot(tester);
    clean.error = 'unknown op';
    await page(tester);
    await go(tester);
    expect(find.text('这台设备的 rApp 版本旧，不能清理'), findsOneWidget);
  });

  testWidgets('this computer cleans through the service', (tester) async {
    final local = FakeClean(), m = _Mon(local);
    addTearDown(m.dispose);
    cleans = {'d1': true, 'me': true};
    // The hub does not know this computer: the service does it all.
    await boot(tester, monitor: m);
    m.setUp('me', termListFromJson(termsEvent('me'), 'me'));
    expect(s.canClean('me'), isTrue);
    local.terms = [live('a', 'zsh · ~/w', 'idle')];
    local.saved = [gone('c', 'old · ~/x')];
    await page(tester, 'me');
    await go(tester);
    expect(find.text('关掉 2 个空终端？'), findsOneWidget);
    expect(find.text('断开过，在恢复框里'), findsOneWidget);
    await ok(tester);
    expect(local.closes.single, {'cmd': 'term_clean_app', 'terms': ['term:pty:a'], 'keys': ['c']});
    expect(find.text('关掉了 2 个空终端'), findsOneWidget);
    await tester.tap(find.text('撤销'));
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    await tester.pump(const Duration(milliseconds: 400));
    expect(local.undos.single, {'cmd': 'term_clean_undo_app', 'keys': ['a', 'c']});
    expect(find.text('找回了 2 个'), findsOneWidget);
    expect(clean.asked, isEmpty, reason: 'nothing went to the hub');
    expect(local.asked.first, {'cmd': 'term_clean_app', 'dry': true});

    // An older service: 「旧」, as for an old device.
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 11));
    local.error = 'unknown cmd';
    await page(tester, 'me');
    await go(tester);
    expect(find.text('这台设备的 rApp 版本旧，不能清理'), findsOneWidget);

    // Its list without `clean`: no 清理.
    cleans['me'] = false;
    m.setUp('me', termListFromJson(termsEvent('me'), 'me'));
    expect(s.canClean('me'), isFalse);
  });

  group('the button shows only where clean is known', () {
    testWidgets('本机\'s group header', (tester) async {
      var cleaned = 0;
      Future<void> show(VoidCallback? onClean) => tester.pumpWidget(wrap(SizedBox(
          width: 320, child: LocalTerms(rows: const [], onNew: () {}, onClean: onClean, onFront: null))));
      await show(null);
      expect(find.byKey(const Key('local-terms-clean')), findsNothing);
      await show(() => cleaned++);
      expect(find.text('清理'), findsOneWidget);
      await tester.tap(find.byKey(const Key('local-terms-clean')));
      expect(cleaned, 1);
    });

    testWidgets('本机 and the device columns on the wall', (tester) async {
      tester.view.physicalSize = const Size(1194, 834);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final m = _Mon(FakeClean());
      addTearDown(m.dispose);
      cleans = {'d1': true, 'd2': false, 'me': true};
      // 本机 is not one of the hub's devices: its 清理 is the service's.
      await boot(tester, devices: ['d1', 'd2'], monitor: m);
      m.setUp('me', termListFromJson(termsEvent('me'), 'me'));
      s.toggleOverview();
      await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 700, child: Overview(state: s, monitor: m))));
      await tester.pump();
      if (find.byKey(const Key('column-local-folded')).evaluate().isNotEmpty) {
        await tester.tap(find.byKey(const Key('column-local-folded')));
        await tester.pump();
      }
      expect(find.byKey(const Key('local-terms-clean')), findsOneWidget);
      for (final (id, has) in [('d1', true), ('d2', false)]) {
        await tester.tap(find.byKey(Key('column-$id-menu')));
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('column-menu-clean')), has ? findsOneWidget : findsNothing, reason: id);
        if (has) expect(find.text('清理空终端'), findsOneWidget);
        await tester.tapAt(const Offset(4, 4));
        await tester.pumpAndSettle();
      }
      // 本机's own menu has none: its button is in the group.
      if (find.byKey(const Key('column-local-menu')).evaluate().isNotEmpty) {
        await tester.tap(find.byKey(const Key('column-local-menu')));
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('column-menu-clean')), findsNothing);
        await tester.tapAt(const Offset(4, 4));
        await tester.pumpAndSettle();
      }
      // An old 本机: no button.
      cleans['me'] = false;
      m.setUp('me', termListFromJson(termsEvent('me'), 'me'));
      await tester.pump();
      expect(find.byKey(const Key('local-terms-clean')), findsNothing);
    });

    testWidgets('the phone\'s device rows', (tester) async {
      final was = caps;
      caps = PlatformCaps.forOs('ios');
      addTearDown(() => caps = was);
      cleans = {'d1': true, 'd2': false};
      await boot(tester, devices: ['d1', 'd2']);
      final nav = PhoneNav(s);
      addTearDown(nav.dispose);
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(body: DeviceList(state: s, nav: nav)),
      ));
      await tester.runAsync(flush);
      await tester.pump();
      expect(find.byKey(const Key('phone-device-clean-d1')), findsOneWidget);
      expect(find.byKey(const Key('phone-device-clean-d2')), findsNothing);
      await tester.tap(find.byKey(const Key('phone-device-clean-d1')));
      for (var i = 0; i < 4; i++) {
        await tester.pump();
      }
      await tester.pump(const Duration(milliseconds: 400));
      expect(clean.asked.single, containsPair('id', 'd1'));
      expect(find.text('没有空终端'), findsOneWidget);
      await tester.pumpWidget(const SizedBox());
    });
  });
}
