import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/pages/ios_local_section.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/state/device_names.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/prefs.dart';

import '../device_names_test.dart' show FakeLink;
import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late UiPrefs prefs;
  late Directory tmp;
  late int saved;

  setUp(() {
    t = FakeTransport();
    hub = HubClient(t);
    prefs = UiPrefs();
    tmp = Directory.systemTemp.createTempSync('rapp-ios-local');
    Directory('${tmp.path}/files/transfers').createSync(recursive: true);
    File('${tmp.path}/files/transfers/a.bin').writeAsBytesSync(List.filled(2048, 1));
    File('${tmp.path}/files/b.bin').writeAsBytesSync(List.filled(1024, 1));
    saved = 0;
    t.onSend = (cmd) {
      if (cmd['cmd'] == 'access') {
        t.emit({'event': 'access', 'relay': 'r.example:7000', 'has_key': true, 'name': 'Bruce 的 iPad', 'req': cmd['req']});
      }
    };
  });

  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> pump(WidgetTester tester, {DeviceNames? names}) async {
    await tester.binding.setSurfaceSize(const Size(900, 1400));
    addTearDown(() => tester.binding.setSurfaceSize(null));
    await tester.pumpWidget(wrap(SingleChildScrollView(
      child: IosLocalSection(
        hub: hub,
        prefs: prefs,
        onPrefs: () => saved++,
        data: DataDir(tmp.path),
        names: names,
        version: () async => '0.13.7',
      ),
    )));
    // 数据用量 is counted on another isolate: wait (real time) until it lands.
    for (var i = 0; i < 100 && find.text('计算中…').evaluate().isNotEmpty; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
  }

  testWidgets('shows the relay, a masked key, the name, the data use and the version', (tester) async {
    await pump(tester);
    expect(find.text('接入点'), findsOneWidget);
    expect(find.text('r.example:7000'), findsOneWidget);
    expect(find.byKey(const Key('ios-key-value')), findsOneWidget);
    expect(tester.widget<Text>(find.byKey(const Key('ios-key-value'))).data, '••••••');
    expect(find.text('Bruce 的 iPad'), findsOneWidget);
    expect(find.text('3 KB'), findsOneWidget);
    expect(find.text('0.13.7'), findsOneWidget);
    expect(find.text('修改接入'), findsOneWidget);
  });

  testWidgets('显示 reveals only the last 4 of a key typed this run', (tester) async {
    t.onSend = (cmd) {
      if (cmd['cmd'] == 'access' || cmd['cmd'] == 'set_access') {
        t.emit({'event': 'access', 'relay': 'r:1', 'has_key': true, 'name': 'iPad', 'req': cmd['req']});
      }
    };
    await tester.runAsync(() => hub.setAccess('r:1', 'secretWXYZ'));
    await pump(tester);
    expect(tester.widget<Text>(find.byKey(const Key('ios-key-value'))).data, '••••••');
    expect(find.textContaining('secret'), findsNothing);
    await tester.tap(find.byKey(const Key('ios-key-reveal')));
    await tester.pump();
    expect(tester.widget<Text>(find.byKey(const Key('ios-key-value'))).data, '••••••WXYZ');
    expect(find.textContaining('secret'), findsNothing);
  });

  testWidgets('the keep-awake row is bounded to 320 wide', (tester) async {
    await pump(tester);
    expect(tester.getSize(find.byType(RappSwitchRow)).width, lessThanOrEqualTo(320));
  });

  testWidgets('the keep-awake switch flips prefs.keepAwake and saves', (tester) async {
    expect(prefs.keepAwake, isTrue);
    await pump(tester);
    expect(find.text('屏幕常亮'), findsOneWidget);
    await tester.tap(find.byKey(const Key('keep-awake-switch')));
    await tester.pump();
    expect(prefs.keepAwake, isFalse);
    expect(saved, 1);
    await tester.tap(find.byKey(const Key('keep-awake-switch')));
    await tester.pump();
    expect(prefs.keepAwake, isTrue);
    expect(saved, 2);
  });

  group('rename (device-name spec §6.1)', () {
    late DeviceNames names;
    late FakeLink link;
    late String svcJson;

    setUp(() {
      Directory('${tmp.path}/local').createSync();
      svcJson = '${tmp.path}/local/service.json';
      File(svcJson).writeAsStringSync('{"id":"123456789","os":"ios"}');
      names = DeviceNames(localDir: '${tmp.path}/local', selfId: '123456789', putSelf: false);
      link = FakeLink()..setUp();
      t.onSend = (cmd) {
        if (cmd['cmd'] == 'access') {
          t.emit({'event': 'access', 'relay': 'r:1', 'has_key': true, 'name': 'iPad', 'req': cmd['req']});
        }
        if (cmd['cmd'] == 'set_name') t.emit({'event': 'name_set', 'req': cmd['req']});
      };
    });

    IconButton entry(WidgetTester tester) => tester.widget<IconButton>(find.byKey(const Key('edit-name')));

    Future<void> rename(WidgetTester tester, String typed) async {
      await tester.tap(find.byKey(const Key('edit-name')));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('name-field')), typed);
      await tester.tap(find.text('保存'));
      for (var i = 0; i < 20; i++) {
        await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 10)));
        await tester.pump();
      }
    }

    testWidgets('without the center the entry is grey and says why', (tester) async {
      await pump(tester, names: names);
      expect(entry(tester).onPressed, isNull);
      expect(find.text('没连上中心服务'), findsOneWidget);
      await tester.runAsync(() => names.attach(FakeLink(hasDevices: false)..setUp()));
      await tester.pump();
      expect(entry(tester).onPressed, isNull);
      expect(find.text('中心服务版本太旧，升级后才能改名'), findsOneWidget);
    });

    testWidgets('the center refuses: nothing changes here', (tester) async {
      link.putStatus = 503;
      await tester.runAsync(() => names.attach(link));
      await pump(tester, names: names);
      expect(entry(tester).onPressed, isNotNull);
      await rename(tester, '书房');
      expect(find.text('没改成，稍后再试'), findsOneWidget);
      expect(t.sent.where((c) => c['cmd'] == 'set_name'), isEmpty);
      expect(File(svcJson).readAsStringSync(), '{"id":"123456789","os":"ios"}');
    });

    testWidgets('the center takes it: service.json keeps it and the hub is told', (tester) async {
      await tester.runAsync(() => names.attach(link));
      await pump(tester, names: names);
      await rename(tester, ' 书房 ');
      expect((link.puts.single.$1, link.puts.single.$2), ('123456789', '书房'));
      expect(t.sent.where((c) => c['cmd'] == 'set_name').single['name'], '书房');
      final saved = jsonDecode(File(svcJson).readAsStringSync()) as Map;
      expect(saved, {'id': '123456789', 'os': 'ios', 'name': '书房'});
      expect(find.text('书房'), findsOneWidget);
    });
  });

  testWidgets('a changed device number is told, with when it takes effect; 知道了 removes the note', (tester) async {
    Directory('${tmp.path}/local').createSync();
    final f = File('${tmp.path}/local/id-changed.json')
      ..writeAsStringSync('{"from":"111111111","to":"222222222","at":1,"n":1}');
    await pump(tester);
    expect(find.text('设备号和别的设备重复，已换成新的 222222222。之前添加过这台的设备要重新添加。'), findsOneWidget);
    expect(find.text('重新打开 app 后生效'), findsOneWidget);
    await tester.tap(find.text('知道了'));
    await tester.pump();
    expect(f.existsSync(), isFalse);
    expect(find.text('重新打开 app 后生效'), findsNothing);
  });
}
