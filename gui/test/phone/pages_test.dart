import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart' show DisconnectedEvent;
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/devices_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/settings_page.dart';
import 'package:rapp/phone/sheet.dart';
import 'package:rapp/ui/add_device_form.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';

void main() {
  late Directory tmp;
  late FakeTransport t;
  late FakeSessionPort port;
  late MainState s;
  late PhoneNav nav;
  var sid = 0;
  var holdOpen = false;
  Map<String, dynamic>? held;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('pages_test');
    sid = 0;
    holdOpen = false;
    held = null;
  });
  tearDown(() {
    nav.dispose();
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  Future<void> boot(WidgetTester tester, {List<String> apps = const [], bool term = false}) async {
    t = FakeTransport();
    port = FakeSessionPort();
    t.onSend = (m) {
      if (m['cmd'] == 'hosts') {
        t.emit({
          'event': 'hosts',
          'req': m['req'],
          'hosts': [
            {'id': 'm1', 'name': 'mini'},
            {'id': 'm2', 'name': 'mac2'},
          ],
        });
      } else if (m['cmd'] == 'apps') {
        t.emit({'event': 'apps', 'req': m['req'], 'id': m['id'], 'path': 'lan', 'apps': []});
      } else if (m['cmd'] == 'login_host') {
        t.emit({'event': 'logged_in', 'req': m['req'], 'id': m['id'], 'name': 'mini'});
      } else if (m['cmd'] == 'open') {
        if (holdOpen) {
          held = m;
          return;
        }
        t.emit({
          'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
          if (m['embed'] == true) ...{'port': 5000 + sid, 'token': 'tk'},
          'req': m['req'],
        });
      }
    };
    s = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: port, termPort: term ? FakeTermSessionPort() : null);
    nav = PhoneNav(s);
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
      for (final a in apps) {
        final p = a.split('/');
        s.openOrSwitch(p[0], p[1], p[1]);
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      }
    });
  }

  Future<void> labelOn(WidgetTester tester, String app) async {
    await tester.runAsync(() async {
      t.emit({'event': 'labels', 'id': 'm1', 'rev': 1, 'labels': {app: {'title': 'zz'}}});
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
  }

  Future<void> land(WidgetTester tester) async {
    final m = held!;
    await tester.runAsync(() async {
      t.emit({
        'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan',
        if (m['embed'] == true) ...{'port': 5000 + sid, 'token': 'tk'},
        'req': m['req'],
      });
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
    await tester.pump();
  }

  Widget app(RappTheme th, Widget home) => MaterialApp(theme: themeDataFor(th), home: Scaffold(body: home));

  void size(WidgetTester tester) {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
  }

  for (final th in RappTheme.values) {
    group(th.name, () {
      testWidgets('sheet has four rows', (tester) async {
        size(tester);
        await boot(tester);
        await tester.pumpWidget(app(th, Builder(builder: (c) => TextButton(onPressed: () => showPhoneSheet(c, nav), child: const Text('go')))));
        await tester.tap(find.text('go'));
        await tester.pumpAndSettle();
        var above = 0.0;
        for (final w in ['聊天', '资源', '设备', '设置']) {
          expect(find.text(w), findsOneWidget);
          expect(tester.getTopLeft(find.text(w)).dy, greaterThan(above));
          above = tester.getTopLeft(find.text(w)).dy;
          expect(tester.getSize(find.ancestor(of: find.text(w), matching: find.byType(InkWell)).first).height, greaterThanOrEqualTo(56));
        }
        for (final w in ['项目', '已处理']) {
          expect(find.text(w), findsNothing);
        }
        await tester.tap(find.text('设置'));
        await tester.pumpAndSettle();
        expect(nav.now, PhoneView.settings);
        await tester.tap(find.text('go'));
        await tester.pumpAndSettle();
        await tester.tap(find.text('资源'));
        await tester.pumpAndSettle();
        expect(nav.now, PhoneView.files);
      });

      testWidgets('devices_page_puts_no_lock_on_the_desktop_card', (tester) async {
        size(tester);
        await boot(tester, apps: ['m1/a', 'm1/desktop:', 'm2/desktop:']);
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        t.emit({'event': 'load', 'id': 'm1', 'at': 1764100000, 'term': true, 'no_lock': true, 'no_lock_held': true});
        t.emit({'event': 'load', 'id': 'm2', 'at': 1764100000, 'term': true});
        await tester.pump();
        await tester.pump();
        final sw = find.byKey(const Key('no-lock-m1'));
        expect(find.descendant(of: find.byKey(const Key('block-m1/desktop:')), matching: sw), findsOneWidget);
        expect(find.descendant(of: find.byKey(const Key('block-m1/a')), matching: find.text('不锁屏')), findsNothing);
        expect(find.byKey(const Key('no-lock-m2')), findsNothing);
        expect(tester.widget<Icon>(find.byKey(const Key('no-lock-switch-m1'))).icon, Icons.lock_open);
        expect(find.byKey(const Key('no-lock-word-m1')), findsOneWidget);
        expect(tester.widget<Tooltip>(sw).message, startsWith('一直亮着，不会自动锁屏'));
        await tester.tap(find.byKey(const Key('no-lock-switch-m1')));
        await tester.pump();
        expect(t.sent.where((x) => x['cmd'] == 'no_lock').map((x) => (x['id'], x['on'])), [('m1', false)]);
        t.emit({'event': 'load', 'id': 'm1', 'gone': true});
        t.emit({'event': 'load', 'id': 'm2', 'gone': true});
        await tester.pump();
      });

      testWidgets('编号不在了: said on the device, with 删掉 and 重新添加 (security patrol spec §7.3.3)', (tester) async {
        size(tester);
        await boot(tester, apps: ['m2/a']);
        s.probes['m1'] = DeviceProbe(Lamp.offline, '离线', error: 'unknown id: this ID is gone (the relay knew it before)');
        // Only off, or not known for sure: no such row.
        s.probes['m2'] = DeviceProbe(Lamp.offline, '离线', error: "unknown id: the relay doesn't know this ID");
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await tester.pump();
        expect(find.descendant(of: find.byKey(const Key('phone-id-gone-m1')), matching: find.text('这个 ID 已经不在了')), findsOneWidget);
        expect(find.byKey(const Key('phone-id-gone-m2')), findsNothing);
        await tester.tap(find.byKey(const Key('phone-id-gone-readd-m1')));
        await tester.pump();
        final form = find.byType(AddDeviceForm);
        expect(form, findsOneWidget);
        expect(tester.widget<AddDeviceForm>(form).initialId, startsWith('m1'));
        await tester.tap(find.byKey(const Key('phone-id-gone-remove-m1')));
        await tester.runAsync(flush);
        await tester.pump();
        expect(t.sent.where((m) => m['cmd'] == 'remove_host').map((m) => m['id']), ['m1']);
      });

      testWidgets('a revoked device says 已吊销 on its row', (tester) async {
        size(tester);
        await boot(tester);
        await tester.runAsync(() async {
          t.emit({
            'event': 'hosts',
            'hosts': [
              {'id': 'm1', 'name': 'mini', 'fp': 'aa11bb22cc33dd44', 'revoked': true},
              {'id': 'm2', 'name': 'mac2'},
            ],
          });
          await flush();
        });
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await tester.pump();
        expect(tester.widget<Text>(find.byKey(const Key('phone-revoked-m1'))).data, '已吊销');
        expect(find.byKey(const Key('phone-revoked-m2')), findsNothing);
      });

      testWidgets('device rows are 56', (tester) async {
        size(tester);
        await boot(tester, apps: ['m1/a', 'm1/b', 'm2/a', 'm2/b']);
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await tester.pump();
        expect(find.byType(SessionBlock), findsNWidgets(4));
        for (final b in tester.widgetList<SessionBlock>(find.byType(SessionBlock))) {
          final box = find.ancestor(of: find.byWidget(b), matching: find.byType(ConstrainedBox)).first;
          expect(tester.getSize(box).height, greaterThanOrEqualTo(56));
        }
        expect(find.text('mini'), findsOneWidget);
        expect(find.text('mac2'), findsOneWidget);
        await tester.tap(find.byKey(const Key('block-m2/b')));
        await tester.pump();
        expect(nav.now, PhoneView.session);
        expect(s.currentKey, 'm2/b');
      });

      /// Opens m1's terminals [by], in this order; the value is the one that opened it.
      Future<void> openTerms(WidgetTester tester, Map<String, TermBy?> by) async {
        await boot(tester, term: true);
        s.hub!.termLists['m1'] = TermList('m1', terms: [
          for (final MapEntry(key: n, value: b) in by.entries)
            TermRow('term:pty:$n', n, 'zsh', null, 1, 0, 1, false, false, by: b),
        ]);
        await tester.runAsync(() async {
          for (final n in by.keys) {
            s.openOrSwitch('m1', 'term:pty:$n', n);
            for (var i = 0; i < 4; i++) {
              await flush();
            }
          }
        });
      }

      Finder termCard(String n) => find.byKey(Key('block-m1/term:pty:$n'));
      TermBy opener(String n) => TermBy('m1', 'term:pty:$n', n);

      testWidgets('a terminal a command opened is right under the one that opened it, 16 further in', (tester) async {
        size(tester);
        await openTerms(tester, {'kid': null, 'x': null, 'boss': null});
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await tester.pump();
        Rect at(String n) => tester.getRect(termCard(n));
        void follows(String n, String above) => expect(at(n).top, moreOrLessEquals(at(above).bottom + 12), reason: n);
        final first = at('kid');
        follows('x', 'kid');
        follows('boss', 'x');
        expect({for (final n in ['kid', 'x', 'boss']) at(n).left}, {first.left});
        s.hub!.termLists['m1'] = TermList('m1', terms: [
          for (final r in s.hub!.termLists['m1']!.terms)
            TermRow(r.id, r.name, 'zsh', null, 1, 0, 1, false, false, by: r.name == 'kid' ? opener('boss') : null),
        ]);
        s.notifyListeners();
        await tester.pump();
        expect(at('x').top, moreOrLessEquals(first.top));
        follows('boss', 'x');
        follows('kid', 'boss');
        expect((at('x').left, at('boss').left), (first.left, first.left));
        expect((at('kid').left, at('kid').right), (first.left + 16, first.right));
        expect(find.textContaining(RegExp('由 .+ 开的')), findsNothing);
        // A tap still enters the one that is tapped.
        await tester.tap(termCard('kid'));
        await tester.pump();
        expect(nav.now, PhoneView.session);
        expect(s.currentKey, 'm1/term:pty:kid');
      });

      testWidgets('text x2 on a small phone: nested cards and the words do not overflow', (tester) async {
        tester.view.physicalSize = const Size(375, 667);
        tester.view.devicePixelRatio = 1;
        addTearDown(tester.view.reset);
        await openTerms(tester, {'grandkid': opener('kid'), 'kid': opener('boss'), 'boss': null, 'lost': opener('gone')});
        await tester.pumpWidget(app(
            th,
            Builder(
                builder: (c) => MediaQuery(
                    data: MediaQuery.of(c).copyWith(textScaler: const TextScaler.linear(2)),
                    child: DevicesPage(state: s, nav: nav)))));
        await tester.pump();
        expect(tester.takeException(), isNull);
        final boss = tester.getRect(termCard('boss'));
        for (final (n, depth) in [('kid', 1), ('grandkid', 2)]) {
          final r = tester.getRect(termCard(n));
          expect((r.left, r.right), (boss.left + 16 * depth, boss.right), reason: n);
        }
        await tester.scrollUntilVisible(termCard('lost'), 100, scrollable: find.byType(Scrollable).first);
        expect(tester.getTopLeft(termCard('lost')).dx, boss.left);
        expect(find.descendant(of: termCard('lost'), matching: find.text('原来由 gone 开的')), findsOneWidget);
        expect(tester.takeException(), isNull);
      });

      testWidgets('standby tap enters once open', (tester) async {
        size(tester);
        await boot(tester, apps: ['m1/a']);
        await labelOn(tester, 'zz');
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await tester.pump();
        holdOpen = true;
        await tester.tap(find.byKey(const Key('block-m1/zz')));
        await tester.pump();
        await tester.runAsync(() async {
          for (var i = 0; i < 4; i++) {
            await flush();
          }
        });
        await tester.pump();
        expect(nav.now, PhoneView.home);
        expect(held, isNotNull);
        await land(tester);
        expect(nav.now, PhoneView.session);
        expect(s.currentKey, 'm1/zz');
      });

      testWidgets('standby open that never lands stays on list', (tester) async {
        size(tester);
        await boot(tester, apps: ['m1/a']);
        await labelOn(tester, 'zz');
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await tester.pump();
        holdOpen = true;
        await tester.tap(find.byKey(const Key('block-m1/zz')));
        await tester.pump();
        await tester.runAsync(() => flush());
        await tester.pump();
        expect(nav.now, PhoneView.home);
        expect(find.byKey(const Key('block-m1/a')), findsOneWidget);
      });

      testWidgets('a labelled terminal that is gone stands as no card (SF-261215-01)', (tester) async {
        size(tester);
        await boot(tester, apps: ['m1/a'], term: true);
        s.hub!.termLists['m1'] = TermList('m1', terms: const [], hosts: [TermHost(null, launchers: const ['Terminal'])]);
        final inner = t.onSend!;
        t.onSend = (m) {
          if (m['cmd'] == 'open_term') {
            t.emit({'event': 'term_created', 'req': m['req'], 'id': m['id'], 'term': 'term:pty:new'});
          } else if (m['cmd'] == 'terms') {
            t.emit({
              'event': 'terms', 'req': m['req'], 'id': m['id'], 'terms': [],
              'hosts': [{'host': null, 'launchers': ['Terminal']}],
            });
          } else {
            inner(m);
          }
        };
        await labelOn(tester, 'term:pty:old');
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await tester.pump();
        // It is in 恢复终端 on its device; the page lists what runs.
        expect(find.byKey(const Key('block-m1/term:pty:old')), findsNothing);
        expect(find.byKey(const Key('block-m1/a')), findsOneWidget);
        expect(t.sent.where((m) => m['cmd'] == 'open_term'), isEmpty);
      });

      Future<void> pumpAll(WidgetTester tester) async {
        await tester.runAsync(() async {
          for (var i = 0; i < 4; i++) {
            await flush();
          }
        });
        await tester.pumpAndSettle();
      }

      testWidgets('a device that wants its password says so and offers 输入密码', (tester) async {
        size(tester);
        await boot(tester);
        t.emit({'event': 'presence', 'id': 'm1', 'online': true});
        t.emit({'event': 'presence', 'id': 'm1', 'online': false, 'error': 'password required'});
        t.emit({'event': 'presence', 'id': 'm2', 'online': true});
        t.emit({'event': 'presence', 'id': 'm2', 'online': false, 'error': 'connect timed out'});
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await pumpAll(tester);
        expect(find.text('需要密码'), findsOneWidget);
        // A device that is just offline has neither.
        expect(find.byKey(const Key('enter-password')), findsOneWidget);
        expect(find.text('连接超时'), findsNothing);
        await tester.tap(find.byKey(const Key('enter-password')));
        await tester.pumpAndSettle();
        expect(find.text('输入 mini 的密码'), findsOneWidget);
        await tester.enterText(find.byKey(const Key('device-password')), 'right');
        await tester.pump();
        await tester.tap(find.text('确定'));
        await pumpAll(tester);
        expect(find.byType(AlertDialog), findsNothing);
        expect(t.sent.where((m) => m['cmd'] == 'login_host').map((m) => (m['id'], m['password'])), [('m1', 'right')]);
        expect(s.probes['m1']!.lamp, Lamp.active);
        expect(find.byKey(const Key('enter-password')), findsNothing);
        expect(find.text('需要密码'), findsNothing);
      });

      testWidgets('tapping a card that dropped for the password opens 输入密码', (tester) async {
        size(tester);
        await boot(tester, apps: ['m1/a', 'm2/b']);
        port.emit(DisconnectedEvent(1, 'password required'));
        port.emit(DisconnectedEvent(2, 'host says: b quit'));
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await tester.pump();
        expect(find.textContaining('已断开：需要密码'), findsOneWidget);
        // Any other drop: the tap only switches, as before.
        await tester.tap(find.byKey(const Key('block-m2/b')));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 300));
        expect(find.byType(AlertDialog), findsNothing);
        expect(s.currentKey, 'm2/b');

        await tester.tap(find.byKey(const Key('block-m1/a')));
        await tester.pump();
        await tester.pump(const Duration(milliseconds: 300));
        expect(s.currentKey, 'm1/a');
        expect(nav.now, PhoneView.session);
        expect(find.text('输入 mini 的密码'), findsOneWidget);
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
        expect(find.byType(AlertDialog), findsNothing);
        expect(t.sent.where((m) => m['cmd'] == 'login_host').map((m) => m['id']), ['m1']);
        // Logging in reconnects the session.
        expect(t.sent.where((m) => m['cmd'] == 'open' && m['id'] == 'm1').length, 2);
      });

      testWidgets('add device expands the form', (tester) async {
        size(tester);
        await boot(tester);
        await tester.pumpWidget(app(th, DevicesPage(state: s, nav: nav)));
        await tester.pump();
        expect(find.byType(AddDeviceForm), findsNothing);
        await tester.tap(find.text('添加设备'));
        await tester.pump();
        expect(find.byType(AddDeviceForm), findsOneWidget);
      });

      testWidgets('settings: 超过多大先问', (tester) async {
        size(tester);
        await boot(tester);
        await tester.pumpWidget(app(th, SettingsPage(state: s, nav: nav)));
        await tester.pump();
        final box = find.byKey(const Key('ask-over'));
        await tester.scrollUntilVisible(box, 200, scrollable: find.byType(Scrollable).first);
        await tester.ensureVisible(box);
        await tester.pump();
        expect(find.text('超过多大先问'), findsOneWidget);
        expect(tester.getSize(box).height, greaterThanOrEqualTo(56));
        await tester.tap(box);
        await tester.pumpAndSettle();
        await tester.tap(find.text('100 MB'));
        await tester.pumpAndSettle();
        expect(s.prefs.askOverMb, 100);
        expect(tester.getSize(find.byKey(const Key('from-clear'))).height, greaterThanOrEqualTo(56));
      });

      testWidgets('settings: 项目经理 opens a page with every project', (tester) async {
        size(tester);
        await boot(tester);
        await tester.pumpWidget(app(th, SettingsPage(state: s, nav: nav)));
        await tester.pump();
        // No project, no row.
        expect(find.byKey(const Key('project-pm-settings')), findsNothing);
        final p = s.createProject('rapp')!;
        await tester.pump();
        final row = find.byKey(const Key('project-pm-settings'));
        await tester.scrollUntilVisible(row, 200, scrollable: find.byType(Scrollable).first);
        await tester.ensureVisible(row);
        await tester.pump();
        expect(tester.getSize(row).height, greaterThanOrEqualTo(56));
        await tester.tap(row);
        await tester.pumpAndSettle();
        final line = find.byKey(Key('pm-line-${p.id}'));
        expect(line, findsOneWidget);
        expect(tester.getSize(line).height, greaterThanOrEqualTo(56));
        // This phone follows no center service: the line says so, and the picker says why it cannot be set.
        expect(find.text('项目经理：没用中心服务'), findsOneWidget);
        await tester.tap(line);
        await tester.pumpAndSettle();
        expect(find.byKey(const Key('pm-blocked')), findsOneWidget);
      });

      testWidgets('settings switches theme', (tester) async {
        size(tester);
        await boot(tester);
        await tester.pumpWidget(app(th, SettingsPage(state: s, nav: nav)));
        await tester.pump();
        for (final n in ['Hologram', 'Terminal', 'Carbon', 'Paper']) {
          expect(tester.getSize(find.ancestor(of: find.text(n), matching: find.byType(InkWell)).first).height,
              greaterThanOrEqualTo(56));
        }
        await tester.tap(find.text('Carbon'));
        await tester.pump();
        expect(s.prefs.theme, RappTheme.westworld);
        await tester.tap(find.text('Paper'));
        await tester.pump();
        expect(s.prefs.theme, RappTheme.paper);
        await tester.scrollUntilVisible(find.text('手机和展开后的 Pad 界面用同一个主题。'), 200,
            scrollable: find.byType(Scrollable).first);
        expect(find.byKey(const Key('licenses-settings')), findsOneWidget);
      });
    });
  }
}
