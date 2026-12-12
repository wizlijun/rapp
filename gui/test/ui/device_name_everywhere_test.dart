// SF-261212-18: a device renamed in rApp goes by that name everywhere, not by its computer's own name; one that was
// never renamed keeps the name it had.
import 'dart:io';
import 'dart:ui' show Rect;

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/history/history_list.dart';
import 'package:rapp/history/input_history.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/stage.dart' show requestUnlock;
import 'package:rapp/ui/unlock.dart';
import 'package:rapp/ui/window_menu.dart';

import '../fakes.dart';
import 'helpers.dart';

class _Mon extends ServiceMonitor {
  _Mon() : super(readToken: () async => null);
  void say(ServiceStatus s) {
    status = s;
    notifyListeners();
  }
}

class _Env {
  final tmp = Directory.systemTemp.createTempSync('device_name_test');
  final transport = FakeTransport();
  final port = FakeSessionPort();
  late final HubClient hub;
  late final FakeStateSync sync;
  late final MainState state;
  final sent = <Map<String, dynamic>>[];
  var holdOpen = false;
  var nextSid = 0;

  static Future<_Env> make({ServiceMonitor? monitor}) async {
    final e = _Env();
    e.transport.onSend = (m) {
      e.sent.add(m);
      switch (m['cmd']) {
        case 'apps':
          e.transport.emit({
            'event': 'apps',
            'req': m['req'],
            'id': m['id'],
            'path': 'lan',
            'apps': [
              {
                'app': 'desktop:',
                'name': '桌面',
                'displays': [
                  {'id': '1', 'name': '1', 'main': true, 'width': 1920, 'height': 1080},
                ],
              },
            ],
          });
        case 'open' when !e.holdOpen:
          e.transport.emit({
            'event': 'opened',
            'req': m['req'],
            'sid': ++e.nextSid,
            'id': m['id'],
            'app': m['app'],
            'path': 'lan',
            'port': 5000,
            'token': 'tk',
          });
        case 'set_name':
          e.transport.emit({'event': 'name_set', 'req': m['req']});
      }
    };
    e.hub = HubClient(e.transport);
    e.transport.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'Mac-mini'},
        {'id': '222', 'name': 'MacBook'},
      ],
    });
    await _pump();
    e.sync = FakeStateSync(e.tmp.path);
    e.state = MainState(
      hub: e.hub,
      data: DataDir(e.tmp.path),
      prefs: UiPrefs(),
      port: e.port,
      stateSync: e.sync,
      monitor: monitor,
      unlockStore: UnlockStore(supported: false, memory: false),
    );
    return e;
  }

  void dispose() {
    state.dispose();
    sync.dispose();
    hub.dispose();
    tmp.deleteSync(recursive: true);
  }
}

Future<void> _pump() async {
  for (var i = 0; i < 5; i++) {
    await Future<void>.delayed(Duration.zero);
  }
}

RemoteWindow _window(String title) => RemoteWindow(
      id: 1,
      parent: 0,
      kind: WindowKind.normal,
      title: title,
      rect: const Rect.fromLTWH(0, 0, 1920, 1080),
      titleBar: 0,
      resizable: false,
      focused: true,
      texture: 1,
      visible: const Rect.fromLTWH(0, 0, 1, 1),
    );

void main() {
  test('a desktop window title names the device as rApp does, keeping the screen', () {
    expect(desktopWindowTitle('书房', 'Mac-mini · 屏幕 2'), '书房 · 屏幕 2');
    expect(desktopWindowTitle('书房', '屏幕 1'), '书房 · 屏幕 1', reason: 'a device that sent no computer name');
    expect(desktopWindowTitle('', 'Mac-mini · 屏幕 1'), '屏幕 1');
    expect(desktopWindowTitle('书房', 'Mac · mini · 屏幕 3'), '书房 · 屏幕 3', reason: 'a computer name with a dot in it');
    expect(desktopWindowTitle('书房', 'Safari'), 'Safari', reason: 'another shape is left alone');
    expect(desktopWindowTitle('书房', ''), '');
  });

  test('the desktop card, its window title and the cards follow a rename at once', () async {
    final e = await _Env.make();
    addTearDown(e.dispose);
    await e.state.openOrSwitch('111', 'desktop:', '桌面');
    await _pump();
    final sid = e.state.recordFor('111/desktop:')!.sid!;
    e.port.emit(WindowsEvent(sid, [_window('Mac-mini · 屏幕 1')]));
    await _pump();
    // Never renamed: the name it had, as before.
    expect(e.state.windowTitleOf('111/desktop:'), 'Mac-mini · 屏幕 1');
    expect(e.state.entries.single.device, 'Mac-mini');
    e.sync.rename('111', '书房');
    expect(e.state.deviceName('111'), '书房');
    expect(e.state.windowTitleOf('111/desktop:'), '书房 · 屏幕 1', reason: 'not the computer name the device sent');
    expect(e.state.entries.single.device, '书房', reason: 'cards, tray, Dock and top bar read it; no hub event needed');
    expect(e.state.shownWindowTitle('111', 'com.apple.Safari', 'Mac-mini · 屏幕 1'), 'Mac-mini · 屏幕 1',
        reason: 'only a desktop\'s title is the device\'s name');
    expect(e.state.deviceName('222'), 'MacBook', reason: 'another device keeps its name');
  });

  testWidgets('the top bar\'s window menu shows the desktop by the new name', (tester) async {
    final e = (await tester.runAsync(_Env.make))!;
    await tester.runAsync(() async {
      await e.state.openOrSwitch('111', 'desktop:', '桌面');
      await _pump();
      e.port.emit(WindowsEvent(e.state.recordFor('111/desktop:')!.sid!, [_window('Mac-mini · 屏幕 1')]));
      await _pump();
    });
    await tester.pumpWidget(wrap(ListenableBuilder(
      listenable: e.state,
      builder: (_, _) => WindowMenu(state: e.state, term: false),
    )));
    expect(tester.widget<Text>(find.byKey(const Key('window-menu-label'))).data, 'Mac-mini · 屏幕 1');
    e.sync.rename('111', '书房');
    await tester.pump();
    expect(tester.widget<Text>(find.byKey(const Key('window-menu-label'))).data, '书房 · 屏幕 1');
    await tester.pumpWidget(const SizedBox());
    e.dispose();
  });

  test('a card still opening follows a rename too', () async {
    final e = await _Env.make();
    addTearDown(e.dispose);
    e.holdOpen = true;
    final opening = e.state.openOrSwitch('111', 'com.apple.Safari', 'Safari');
    await _pump();
    expect(e.state.entries.single.device, 'Mac-mini');
    e.sync.rename('111', '书房');
    expect(e.state.entries.single.device, '书房');
    opening.ignore();
  });

  testWidgets('the password box names the device by its name, not its id', (tester) async {
    final e = (await tester.runAsync(_Env.make))!;
    e.sync.rename('111', '书房');
    await tester.pumpWidget(wrap(Builder(
      builder: (context) => TextButton(onPressed: () => requestUnlock(context, e.state, '111'), child: const Text('go')),
    )));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
    expect(find.text('输入远程电脑 书房 的系统密码'), findsOneWidget);
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();
    await tester.pumpWidget(const SizedBox());
    e.dispose();
  });

  test('this computer\'s hub introduces itself by the name the service keeps, and follows a rename', () async {
    final mon = _Mon()..status = const ServiceStatus(id: '123456789', name: 'Mac-mini');
    final e = await _Env.make(monitor: mon);
    addTearDown(e.dispose);
    await _pump();
    List<String> names() => [for (final m in e.sent) if (m['cmd'] == 'set_name') m['name'] as String];
    expect(names(), ['Mac-mini']);
    mon.say(const ServiceStatus(id: '123456789', name: '书房'));
    await _pump();
    expect(names(), ['Mac-mini', '书房']);
    mon.say(const ServiceStatus(id: '123456789', name: '书房'));
    await _pump();
    expect(names(), ['Mac-mini', '书房'], reason: 'told once per name');
  });

  test('a history row names the device as the app calls it now', () {
    InputEntry entry({String session = '111/com.apple.Safari', String? title = 'Docs'}) => InputEntry.parse({
          'id': 'x',
          'ts': '2026-12-12T10:00:00Z',
          'kind': 'sent',
          'session': session,
          'text': 'hi',
          'host': {'id': '111', 'name': 'Mac-mini'},
          'app': {'name': 'Safari'},
          'window': ?(title == null ? null : {'title': title}),
        })!;
    String? known(String id) => const {'111': '书房'}[id];
    expect(historyPlace(entry(), known), ('书房', 'Docs'));
    expect(historyPlace(entry(), null), ('Mac-mini', 'Docs'), reason: 'nothing to ask: the name it was written with');
    expect(historyPlace(entry(), (_) => null), ('Mac-mini', 'Docs'));
    expect(historyPlace(entry(session: '111/desktop:', title: 'Mac-mini · 屏幕 1'), known), ('书房', '书房 · 屏幕 1'));
    expect(historyPlace(entry(title: null), known), ('书房', null));
  });
}
