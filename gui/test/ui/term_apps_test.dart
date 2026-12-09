import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/term_apps.dart';

import '../fakes.dart';
import 'helpers.dart';

class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);
  final orders = <List<String>>[];
  final opens = <String>[];

  @override
  Future<String> termOpen({String? shell, required String app, String? from, void Function(String app)? onInstead}) async {
    opens.add(app);
    return 'term:pty:n';
  }

  @override
  Future<void> setTermApps(List<String> apps) async {
    orders.add(apps);
    localTerms = localTerms!.withApps(apps);
    notifyListeners();
  }
}

void main() {
  group('termSuggestions', () {
    List<String> names(DeviceOs os, List<String> have) => [for (final s in termSuggestions(os, have)) s.name];

    test('only what that system can open text terminals in, and does not have', () {
      expect(names(DeviceOs.macos, ['Terminal']), ['Ghostty', 'iTerm']);
      expect(names(DeviceOs.macos, ['Terminal', 'Ghostty']), ['iTerm']);
      expect(names(DeviceOs.macos, ['Terminal', 'iTerm', 'Ghostty']), isEmpty);
      for (final os in [DeviceOs.linux, DeviceOs.omarchy]) {
        expect(names(os, ['xterm']), ['Ghostty', 'kitty']);
        expect(names(os, ['ghostty', 'kitty']), isEmpty);
      }
      expect(names(DeviceOs.windows, ['控制台窗口']), ['Windows Terminal']);
      expect(names(DeviceOs.windows, ['Windows Terminal']), isEmpty);
      expect(names(DeviceOs.unknown, ['Terminal']), isEmpty);
    });

    test('the version a Mac needs is said, and the links are the makers\' own', () {
      final mac = termSuggestions(DeviceOs.macos, const ['Terminal']);
      expect([for (final s in mac) s.note], ['要 1.4 以上', null]);
      expect([for (final s in mac) s.url], ['https://ghostty.org/download', 'https://iterm2.com/downloads.html']);
      final linux = termSuggestions(DeviceOs.linux, const ['xterm']);
      expect([for (final s in linux) s.note], [null, null]);
      expect(linux.last.url, 'https://sw.kovidgoyal.net/kitty/');
      expect(termSuggestions(DeviceOs.windows, const ['控制台窗口']).single.url, 'https://aka.ms/terminal');
    });
  });

  group('TermApps', () {
    late List<List<String>> orders;
    late List<String> opened;
    late List<String> picks;
    Future<void> Function(List<String>)? save;

    setUp(() {
      orders = [];
      opened = [];
      picks = [];
      save = null;
    });

    Future<void> pump(WidgetTester tester, List<String> apps,
            {String? picked, DeviceOs os = DeviceOs.unknown, String? on, Key? key, double width = 500}) =>
        tester.pumpWidget(wrap(SizedBox(
          width: width,
          height: 700,
          child: ListView(children: [
            TermApps(
              key: key,
              apps: apps,
              picked: picked,
              os: os,
              on: on,
              onOrder: (l) {
                orders.add(l);
                return save?.call(l) ?? Future.value();
              },
              onPick: picks.add,
              open: (u) async => opened.add(u),
            ),
          ]),
        )));

    List<String> shown(WidgetTester tester, List<String> apps) =>
        [...apps]..sort((a, b) => tester.getTopLeft(find.byKey(Key('term-order-$a'))).dy
            .compareTo(tester.getTopLeft(find.byKey(Key('term-order-$b'))).dy));

    Future<void> dragUp(WidgetTester tester, String app) async {
      final g = await tester.startGesture(tester.getCenter(find.byKey(Key('term-order-handle-$app'))));
      await tester.pump(const Duration(milliseconds: 50));
      for (var i = 0; i < 8; i++) {
        await g.moveBy(const Offset(0, -10));
        await tester.pump(const Duration(milliseconds: 50));
      }
      await g.up();
      await tester.pumpAndSettle();
    }

    testWidgets('the first is the one new terminals use', (tester) async {
      await pump(tester, ['Ghostty', 'Terminal']);
      expect(find.text('终端 app'), findsOneWidget);
      expect(find.text('拖动排序，新建时用最前面的'), findsOneWidget);
      expect(find.descendant(of: find.byKey(const Key('term-order-Ghostty')), matching: find.text('新建时用')), findsOneWidget);
      expect(find.text('新建时用'), findsOneWidget);
    });

    testWidgets('a drag saves the whole new order, shown while it is saved', (tester) async {
      final gate = Completer<void>();
      save = (_) => gate.future;
      await pump(tester, ['Terminal', 'Ghostty']);
      await dragUp(tester, 'Ghostty');
      expect(orders, [['Ghostty', 'Terminal']]);
      expect(shown(tester, ['Terminal', 'Ghostty']), ['Ghostty', 'Terminal']);
      // Not again until the answer.
      await dragUp(tester, 'Terminal');
      expect(orders, hasLength(1));
      gate.complete();
      await pump(tester, ['Ghostty', 'Terminal']);
      await tester.pumpAndSettle();
      expect(shown(tester, ['Terminal', 'Ghostty']), ['Ghostty', 'Terminal']);
    });

    testWidgets('a failed save puts the order back and says why', (tester) async {
      save = (_) => Future.error(HubException('connect timed out'));
      await pump(tester, ['Terminal', 'Ghostty']);
      await dragUp(tester, 'Ghostty');
      expect(shown(tester, ['Terminal', 'Ghostty']), ['Terminal', 'Ghostty']);
      expect(find.text('没改成：connect timed out'), findsOneWidget);
      // The next one that works takes the words away.
      save = null;
      await dragUp(tester, 'Ghostty');
      expect(find.textContaining('没改成'), findsNothing);
    });

    testWidgets('another device shows no error of this one', (tester) async {
      final gate = Completer<void>();
      save = (_) => gate.future;
      await pump(tester, ['Terminal', 'Ghostty'], key: const ValueKey('a'));
      await dragUp(tester, 'Ghostty');
      await pump(tester, ['Terminal', 'iTerm'], key: const ValueKey('b'));
      gate.completeError(HubException('gone'));
      await tester.pumpAndSettle();
      expect(find.textContaining('没改成'), findsNothing);
      expect(shown(tester, ['Terminal', 'iTerm']), ['Terminal', 'iTerm']);
    });

    testWidgets('one app has no handle; what can be installed has a link', (tester) async {
      await pump(tester, ['Terminal'], os: DeviceOs.macos, on: '书房 Mac');
      expect(find.byKey(const Key('term-order-Terminal')), findsOneWidget);
      expect(find.byKey(const Key('term-order-handle-Terminal')), findsNothing);
      expect(find.text('拖动排序，新建时用最前面的'), findsNothing);
      expect(find.text('还可以装（装在「书房 Mac」上）'), findsOneWidget);
      expect(find.text('要 1.4 以上'), findsOneWidget);
      await tester.tap(find.byKey(const Key('term-install-Ghostty')));
      expect(opened, ['https://ghostty.org/download']);
    });

    testWidgets('an older device keeps the pick, with the links', (tester) async {
      await pump(tester, ['Terminal', 'iTerm'], picked: 'iTerm', os: DeviceOs.macos);
      expect(find.byKey(const Key('term-order-iTerm')), findsNothing);
      expect(tester.widget<RappChoice>(find.byKey(const Key('term-app-iTerm'))).selected, isTrue);
      await tester.tap(find.byKey(const Key('term-app-Terminal')));
      expect(picks, ['Terminal']);
      expect(find.text('还可以装'), findsOneWidget);
      expect(find.byKey(const Key('term-install-Ghostty')), findsOneWidget);
    });

    testWidgets('fits a narrow phone', (tester) async {
      await pump(tester, ['gnome-terminal', 'alacritty'], os: DeviceOs.windows, on: '一台名字特别特别长的办公室电脑', width: 260);
      expect(tester.takeException(), isNull);
    });
  });

  group('本机', () {
    late Directory tmp;
    late _Mon mon;
    late MainState s;

    setUp(() {
      tmp = Directory.systemTemp.createTempSync('term_apps_test');
      mon = _Mon()
        ..status = const ServiceStatus(id: '999', name: 'bruce-mac')
        ..localTerms = const TermList('local', hosts: [
          TermHost(null, launchers: ['Terminal', 'Ghostty'], ordered: false),
        ]);
      s = MainState(
          hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), monitor: mon, localOs: DeviceOs.macos);
    });

    tearDown(() {
      s.dispose();
      mon.dispose();
      tmp.deleteSync(recursive: true);
    });

    testWidgets('the 本机 menu opens its 终端 app page', (tester) async {
      s.openLocalColumn(true);
      s.toggleOverview();
      await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 800, child: Overview(state: s, monitor: mon))));
      await tester.pump();
      await tester.tap(find.byKey(const Key('column-local-menu')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('column-menu-term-apps-local')));
      await tester.pumpAndSettle();
      expect(find.text('本机的终端 app'), findsOneWidget);
      expect(find.byKey(const Key('term-order-Ghostty')), findsOneWidget);
      expect(find.text('还可以装'), findsOneWidget);
      expect(find.text('装好后约 30 秒出现在列表最后，拖到最前就用它。'), findsOneWidget);
    });

    testWidgets('an app picked here before leads until this machine has an order', (tester) async {
      s.prefs.termApp['local'] = 'Ghostty';
      await tester.pumpWidget(wrap(SizedBox(width: 600, height: 700, child: TermAppsPage(state: s))));
      double top(String a) => tester.getTopLeft(find.byKey(Key('term-order-$a'))).dy;
      expect(top('Ghostty'), lessThan(top('Terminal')));
      await mon.setTermApps(['Terminal', 'Ghostty']);
      await tester.pumpAndSettle();
      expect(top('Terminal'), lessThan(top('Ghostty')));
    });

    testWidgets('本机\'s settings order the same list, and 新建 on the 本机 card opens in its first', (tester) async {
      await tester.pumpWidget(wrap(SizedBox(
          width: 600, height: 700, child: ListView(children: [LocalTermAppsSection(state: s)]))));
      expect(find.text('终端 app'), findsOneWidget, reason: 'the card\'s title, not once more in the list');
      await s.newLocalTerm();
      expect(mon.opens, ['Terminal']);
      final g = await tester.startGesture(tester.getCenter(find.byKey(const Key('term-order-handle-Ghostty'))));
      for (var i = 0; i < 8; i++) {
        await tester.pump(const Duration(milliseconds: 50));
        await g.moveBy(const Offset(0, -10));
      }
      await tester.pump(const Duration(milliseconds: 50));
      await g.up();
      await tester.pumpAndSettle();
      // Kept with ordered: true, as the service lists it from then on.
      expect(mon.orders, [['Ghostty', 'Terminal']]);
      await s.newLocalTerm();
      expect(mon.opens, ['Terminal', 'Ghostty']);
      // The page behind 「终端 app…」 has the same order.
      await tester.pumpWidget(wrap(SizedBox(width: 600, height: 700, child: TermAppsPage(state: s))));
      double top(String a) => tester.getTopLeft(find.byKey(Key('term-order-$a'))).dy;
      expect(top('Ghostty'), lessThan(top('Terminal')));
    });

    testWidgets('with nothing to choose 本机\'s settings have no 终端 app', (tester) async {
      mon.localTerms = null;
      await tester.pumpWidget(wrap(SizedBox(width: 600, height: 700, child: LocalTermAppsSection(state: s))));
      expect(find.text('终端 app'), findsNothing);
    });

    testWidgets('with terminals off the page says so', (tester) async {
      mon.localTerms = null;
      await tester.pumpWidget(wrap(SizedBox(width: 600, height: 700, child: TermAppsPage(state: s))));
      expect(find.text('本机现在没有可用的文本终端'), findsOneWidget);
    });
  });
}
