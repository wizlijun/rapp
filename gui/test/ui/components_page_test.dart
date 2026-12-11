import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/components_page.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import 'helpers.dart';
import 'host_settings_page_test.dart' show FakeLink;

class FakeSource extends ChangeNotifier implements ComponentsSource {
  @override
  String deviceName = 'mini';
  @override
  String? deviceId;
  @override
  List<ComponentItem>? items;
  @override
  bool old = false;
  @override
  bool offline = false;
  var refreshes = 0;
  final sets = <(String, bool?)>[];

  /// The reply the next [set] waits for; null: answers at once with the item switched.
  Completer<ComponentSet>? reply;
  Object? error;

  void show(List<Map<String, dynamic>> list) {
    items = ComponentItem.listFrom(list);
    notifyListeners();
  }

  @override
  Future<void> refresh() async => refreshes++;

  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    sets.add((component, on));
    if (error != null) throw error!;
    final r = reply;
    if (r != null) return r.future;
    return ComponentSet(ComponentItem(id: component, name: component, on: on ?? false));
  }
}

Map<String, dynamic> item(String id, {bool on = true, String status = 'running', String? reason, bool supported = true, int cv = 0}) => {
      'id': id, 'name': id == 'load' ? '系统资源' : 'AI 用量', 'desc': id == 'load' ? 'CPU、内存、磁盘、温度' : 'AI 订阅的余量',
      'on': on, 'default': id == 'load', 'status': status, 'reason': ?reason, 'supported': supported,
      'config_version': cv, 'rev': 0,
    };

Widget app(Widget home) => MaterialApp(theme: themeDataFor(RappTheme.matrix), home: home);

Switch switchOf(WidgetTester tester, String id) => tester.widget<Switch>(find.byKey(Key('component-switch-$id')));
String statusOf(WidgetTester tester, String id) => tester.widget<Text>(find.byKey(Key('component-status-$id'))).data!;

void main() {
  late FakeSource src;

  setUp(() => src = FakeSource());

  Future<void> page(WidgetTester tester, {Map<String, ComponentSettingsBuilder> settings = componentSettingsPages}) async {
    await tester.pumpWidget(app(ComponentsPage(source: src, settings: settings)));
    await tester.pump();
  }

  testWidgets('one row per component: name, what it does, status and switch', (tester) async {
    src.show([item('load'), item('ai_usage', on: false, status: 'off')]);
    await page(tester);
    expect(find.text('mini 的组件'), findsOneWidget);
    expect(find.text('系统资源'), findsOneWidget);
    expect(find.text('CPU、内存、磁盘、温度'), findsOneWidget);
    expect((statusOf(tester, 'load'), switchOf(tester, 'load').value), ('运行中', true));
    expect((statusOf(tester, 'ai_usage'), switchOf(tester, 'ai_usage').value), ('关', false));
    expect(src.refreshes, 0);
    // No 「设置 ›」 and no 「重试」 here.
    expect(find.text('设置 ›'), findsNothing);
    expect(find.text('重试'), findsNothing);
  });

  testWidgets('a switch shows 正在开启… until the reply, and takes no taps meanwhile', (tester) async {
    src.show([item('ai_usage', on: false, status: 'off')]);
    src.reply = Completer();
    await page(tester);
    await tester.tap(find.byKey(const Key('component-switch-ai_usage')));
    await tester.pump();
    expect(src.sets, [('ai_usage', true)]);
    expect((statusOf(tester, 'ai_usage'), switchOf(tester, 'ai_usage').value), ('正在开启…', true));
    expect(switchOf(tester, 'ai_usage').onChanged, isNull);
    src.reply!.complete(const ComponentSet(ComponentItem(id: 'ai_usage', name: 'AI 用量', on: true, status: 'starting')));
    src.show([item('ai_usage', status: 'starting')]);
    await tester.pump();
    expect(statusOf(tester, 'ai_usage'), '正在开启…');
    expect(switchOf(tester, 'ai_usage').onChanged, isNotNull);
    src.show([item('ai_usage', status: 'degraded', reason: 'Claude 未接入额度')]);
    await tester.pump();
    expect(statusOf(tester, 'ai_usage'), '部分可用 · Claude 未接入额度');
  });

  testWidgets('switching off says so while it waits', (tester) async {
    src.show([item('load')]);
    src.reply = Completer();
    await page(tester);
    await tester.tap(find.byKey(const Key('component-switch-load')));
    await tester.pump();
    expect((statusOf(tester, 'load'), switchOf(tester, 'load').value), ('正在关闭…', false));
    src.reply!.complete(const ComponentSet(ComponentItem(id: 'load', name: '系统资源')));
    await tester.pump();
  });

  testWidgets('offline: the switches are greyed and a line says why', (tester) async {
    src
      ..offline = true
      ..show([item('load')]);
    await page(tester);
    expect(find.text(componentsOfflineText), findsOneWidget);
    expect(switchOf(tester, 'load').onChanged, isNull);
  });

  testWidgets('a trouble with a fix: 怎么改 ▾ opens it', (tester) async {
    final j = item('load', status: 'error', reason: '采样失败');
    j['fix'] = 'rapp doctor';
    src.show([j]);
    await page(tester);
    expect(find.text('rapp doctor'), findsNothing);
    await tester.tap(find.text('怎么改 ▾'));
    await tester.pump();
    expect(find.text('rapp doctor'), findsOneWidget);
  });
  test('fix is read; an empty one is none', () {
    expect(ComponentItem.fromJson({'id': 'a', 'fix': '先升级'})!.fix, '先升级');
    expect(ComponentItem.fromJson({'id': 'a', 'fix': ''})!.fix, isNull);
    expect(ComponentItem.fromJson({'id': 'a'})!.fix, isNull);
  });
  testWidgets('error: the reason and 重试, which switches it on again', (tester) async {
    src.show([item('load', status: 'error', reason: '采样失败')]);
    await page(tester);
    expect(statusOf(tester, 'load'), '出错 · 采样失败');
    await tester.tap(find.byKey(const Key('component-retry-load')));
    await tester.pump();
    expect(src.sets, [('load', true)]);
  });

  testWidgets('unsupported: 这台设备不支持, the switch greyed', (tester) async {
    src.show([item('ai_usage', on: false, status: 'unsupported', supported: false)]);
    await page(tester);
    expect(statusOf(tester, 'ai_usage'), '这台设备不支持');
    expect(switchOf(tester, 'ai_usage').onChanged, isNull);
  });

  testWidgets('a device too old for components: one line, no rows', (tester) async {
    src.old = true;
    await page(tester);
    expect(find.text(componentsTooOldText), findsOneWidget);
    expect(find.byType(Switch), findsNothing);
    expect(src.refreshes, 0);
  });

  testWidgets('no list yet: asked once while online, not while offline', (tester) async {
    await page(tester);
    expect(find.text('正在读取…'), findsOneWidget);
    expect(src.refreshes, 1);
    final off = FakeSource()..offline = true;
    await tester.pumpWidget(app(ComponentsPage(source: off)));
    expect(find.text('设备离线，读不到组件'), findsOneWidget);
    expect(off.refreshes, 0);
  });

  testWidgets('设置 › opens the component page from the hook; a component without one shows none', (tester) async {
    src.show([item('ai_usage', cv: 1), item('other', cv: 1)]);
    await page(tester, settings: {'ai_usage': (c, s, i) => Scaffold(body: Text('设置页 ${i.id}'))});
    expect(find.byKey(const Key('component-settings-ai_usage')), findsOneWidget);
    expect(find.byKey(const Key('component-settings-other')), findsNothing);
    await tester.tap(find.byKey(const Key('component-settings-ai_usage')));
    await tester.pumpAndSettle();
    expect(find.text('设置页 ai_usage'), findsOneWidget);
  });

  testWidgets('components_host_row_has_settings', (tester) async {
    src
      ..deviceId = 'dev1'
      ..show([
        {...item('host', on: false, status: 'off', cv: 1), 'name': 'Host'},
      ]);
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (_, child) => HostSettingsScope(link: FakeLink(), child: child!),
      home: ComponentsPage(source: src),
    ));
    await tester.pump();
    // Off, and still 设置 ›.
    await tester.tap(find.byKey(const Key('component-settings-host')));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 400));
    await tester.pump();
    expect(find.byType(HostSettingsPage), findsOneWidget);
  });

  testWidgets('a refusal and a stale reply are said under the row', (tester) async {
    src
      ..show([item('load')])
      ..error = HubException('not supported');
    await page(tester);
    await tester.tap(find.byKey(const Key('component-switch-load')));
    await tester.pump();
    expect(find.text('这台设备不让从这里改组件'), findsOneWidget);
    expect(switchOf(tester, 'load').value, isTrue);
    src
      ..error = null
      ..reply = (Completer()..complete(const ComponentSet(ComponentItem(id: 'load', name: '系统资源', on: true), stale: true)));
    await tester.tap(find.byKey(const Key('component-switch-load')));
    await tester.pump();
    expect(find.text('别的设备刚改过，已换成最新的'), findsOneWidget);
  });

  test('summary words on the 全局设置 page', () {
    expect(componentsSummary(FakeSource()..old = true), '版本太旧');
    expect(componentsSummary(FakeSource()..offline = true), '离线');
    expect(componentsSummary(FakeSource()..show([item('load'), item('ai_usage', on: false)])), '1 个开着');
    expect(componentsSummary(FakeSource()..show([item('load', on: false)])), '都关着');
    expect(componentsTitle('本机'), '本机的组件');
  });

  group('with the app state', () {
    late Directory tmp;
    late FakeTransport t;
    late HubClient hub;
    late MainState s;
    late ServiceMonitor m;
    Future<void> flush() => Future<void>.delayed(Duration.zero);

    Future<void> boot(WidgetTester tester) async {
      tester.view.physicalSize = const Size(1194, 900);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      tmp = Directory.systemTemp.createTempSync('components_page_test');
      addTearDown(() => tmp.deleteSync(recursive: true));
      t = FakeTransport();
      hub = HubClient(t);
      t.onSend = (c) {
        if (c['req'] is int) t.emit({'event': 'error', 'req': c['req'], 'error': 'test: ${c['cmd']}'});
      };
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'm1', 'name': 'mini'},
        ],
      });
      await tester.runAsync(flush);
      m = ServiceMonitor(readToken: () async => null)
        ..status = const ServiceStatus(id: '999', name: 'bruce-mac', componentsUnreadable: true);
      addTearDown(m.dispose);
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), monitor: m);
      addTearDown(s.dispose);
    }

    testWidgets('需要你: unreadable component settings, and 去看看 opens 本机的组件', (tester) async {
      await boot(tester);
      final n = s.needs.where((x) => x.kind == NeedKind.component).single;
      expect((n.target, n.text), ('components', componentsUnreadableText));
      await tester.pumpWidget(wrap(SizedBox(
        width: 1000,
        height: 800,
        child: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
      )));
      s.toggleCorner(Corner.needs);
      await tester.pump();
      expect(find.text(componentsUnreadableText), findsOneWidget);
      await tester.tap(find.byKey(const Key('need-components')));
      await tester.pumpAndSettle();
      expect(find.text('bruce-mac 的组件'), findsOneWidget);
      expect(s.corner, isNull);
      // Read again: the row goes.
      m.status = const ServiceStatus(id: '999', name: 'bruce-mac');
      expect(s.needs.where((x) => x.kind == NeedKind.component), isEmpty);
    });

    testWidgets('a device column menu has 组件…, which opens that device\'s page', (tester) async {
      await boot(tester);
      t.emit({'event': 'components', 'id': 'm1', 'components': [item('load')]});
      await tester.runAsync(flush);
      s.toggleOverview();
      await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 800, child: Overview(state: s, monitor: m))));
      await tester.pump();
      await tester.tap(find.byKey(const Key('column-m1-menu')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('column-menu-components-m1')));
      await tester.pumpAndSettle();
      expect(find.text('mini 的组件'), findsOneWidget);
      expect(find.text('系统资源'), findsOneWidget);
      // Offline (never probed online here): greyed.
      expect(switchOf(tester, 'load').onChanged, isNull);
    });

    testWidgets('全局设置 → 组件 lists 本机 and every device; a too-old one says so', (tester) async {
      await boot(tester);
      t.emit({'event': 'components', 'id': 'm1', 'unsupported': true});
      await tester.runAsync(flush);
      await tester.pumpWidget(app(ComponentsDevicesPage(state: s)));
      await tester.pump();
      expect(find.byKey(const Key('components-device-local')), findsOneWidget);
      expect(find.text('版本太旧'), findsOneWidget);
      await tester.tap(find.byKey(const Key('components-device-m1')));
      await tester.pumpAndSettle();
      expect(find.text(componentsTooOldText), findsOneWidget);
    });
  });
}
