import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/add_device_form.dart';
import 'package:rapp/ui/controls.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  HubClient? client;
  late List<String> added;

  setUp(() {
    t = FakeTransport();
    client = null;
    added = [];
    t.onSend = (cmd) {
      if (cmd['cmd'] == 'add_host') {
        t.emit({'event': 'host_added', 'req': cmd['req'], 'id': cmd['id'], 'name': 'mac'});
      }
    };
  });

  Future<void> pump(WidgetTester tester, {bool relaySet = false, bool enabled = true}) => tester.pumpWidget(wrap(SizedBox(
        width: 420,
        child: AddDeviceForm(hub: client ??= HubClient(t), onAdded: added.add, relaySet: relaySet, enabled: enabled),
      )));

  testWidgets('without a relay the form asks for ID@IP and a password', (tester) async {
    await pump(tester);
    expect(find.text('对方的 ID@IP'), findsOneWidget);
    expect(find.text('密码'), findsOneWidget);
  });

  testWidgets('with a relay the form asks for a bare ID and a password, with no "key" hint', (tester) async {
    await pump(tester, relaySet: true);
    expect(find.text('对方的 ID'), findsOneWidget);
    expect(find.text('对方的 ID@IP'), findsNothing);
    expect(find.text('密码'), findsOneWidget);
    expect(find.text('有 key 时不用填'), findsNothing); // the router always asks for the password now
    await tester.enterText(find.byKey(const Key('add-id')), '222');
    await tester.enterText(find.byKey(const Key('add-password')), 'pw12');
    await tester.tap(find.byKey(const Key('add-button')));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
    await tester.pump();
    final add = t.sent.firstWhere((m) => m['cmd'] == 'add_host');
    expect(add['id'], '222');
    expect(add['password'], 'pw12');
    expect(added, ['222']);
  });

  testWidgets('an add error is shown in words', (tester) async {
    t.onSend = (cmd) => t.emit({'event': 'error', 'req': cmd['req'], 'error': 'unknown id'});
    await pump(tester, relaySet: true);
    await tester.enterText(find.byKey(const Key('add-id')), '999');
    await tester.tap(find.byKey(const Key('add-button')));
    await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 50)));
    await tester.pump();
    expect(find.text('没有这个 ID'), findsOneWidget);
  });
  for (final entry in {
    '111@10.0.0.2': 22028,
    '111@10.0.0.2:23128': 23128,
    '111@[2001:db8::2]:24128': 24128,
    '111@2001:db8::2': 22028,
  }.entries) {
    testWidgets('timeout for ${entry.key} names its remote UDP port', (tester) async {
      t.onSend = (cmd) => t.emit({'event': 'error', 'req': cmd['req'], 'error': 'timed out'});
      await pump(tester);
      await tester.enterText(find.byKey(const Key('add-id')), entry.key);
      await tester.tap(find.byKey(const Key('add-button')));
      await tester.pumpAndSettle();
      expect(find.textContaining('UDP ${entry.value}'), findsOneWidget);
      expect(find.textContaining('原因尚未确定'), findsOneWidget);
      expect(find.textContaining('网络隔离'), findsOneWidget);
      expect(find.textContaining('22029'), findsNothing);
      expect(find.text('密码不对'), findsNothing);
    });
  }

  testWidgets('bare ID relay timeout checks relay access without inventing a peer port', (tester) async {
    t.onSend = (cmd) => t.emit({'event': 'error', 'req': cmd['req'], 'error': 'relay unreachable: timed out'});
    await pump(tester, relaySet: true);
    await tester.enterText(find.byKey(const Key('add-id')), '111');
    await tester.tap(find.byKey(const Key('add-button')));
    await tester.pumpAndSettle();
    expect(find.textContaining('中继配置的端口'), findsOneWidget);
    expect(find.textContaining('22028'), findsNothing);
  });

  testWidgets('timeout uses the submitted address even if the field is edited while waiting', (tester) async {
    Map<String, dynamic>? request;
    t.onSend = (cmd) => request = cmd;
    await pump(tester, relaySet: true);
    await tester.enterText(find.byKey(const Key('add-id')), '111@10.0.0.2:23128');
    await tester.tap(find.byKey(const Key('add-button')));
    await tester.enterText(find.byKey(const Key('add-id')), '222@10.0.0.3:24128');
    t.emit({'event': 'error', 'req': request!['req'], 'error': 'no reply'});
    await tester.pumpAndSettle();
    expect(find.textContaining('UDP 23128'), findsOneWidget);
    expect(find.textContaining('UDP 24128'), findsNothing);
  });

  group('a connect string', () {
    const text = 'rapp-connect:aeaaabbccdd';
    String? clip;

    /// The hub's answers: the string names 书房; adding it gives [error] or the device, once [gate] opens.
    void hub({String? readError, String? error, Completer<void>? gate}) {
      t.onSend = (cmd) async {
        final req = cmd['req'];
        if (cmd['cmd'] == 'read_connect') {
          t.emit(readError != null
              ? {'event': 'error', 'req': req, 'error': readError}
              : {'event': 'connect_read', 'req': req, 'id': '123456789', 'name': '书房'});
        } else if (cmd['cmd'] == 'add_connect') {
          await gate?.future;
          t.emit(error != null
              ? {'event': 'error', 'req': req, 'error': error}
              : {'event': 'host_added', 'req': req, 'id': '123456789', 'name': '书房'});
        }
      };
    }

    Future<void> paste(WidgetTester tester, String? text) async {
      clip = text;
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform,
          (call) async => call.method == 'Clipboard.getData' && clip != null ? <String, dynamic>{'text': clip} : null);
      addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
      await tester.tap(find.byKey(const Key('paste-connect')));
      await tester.pumpAndSettle();
    }

    List<Object?> sent(String cmd) => [for (final m in t.sent) if (m['cmd'] == cmd) m['text']];

    testWidgets('is pasted, named while it connects, and added', (tester) async {
      final gate = Completer<void>();
      hub(gate: gate);
      await pump(tester);
      await paste(tester, '给你：\nrapp-connect:aeaaa\nbbccdd\n');
      expect(find.text('正在连接 书房…'), findsOneWidget);
      expect(tester.widget<RappButton>(find.byKey(const Key('paste-connect'))).onPressed, isNull);
      expect(tester.widget<RappButton>(find.byKey(const Key('add-button'))).onPressed, isNull);
      gate.complete();
      await tester.pumpAndSettle();
      expect(sent('add_connect'), [text]);
      expect(added, ['123456789']);
      expect(find.textContaining('正在连接'), findsNothing);
    });

    testWidgets('pasted into the ID field works the same and does not stay there', (tester) async {
      hub();
      await pump(tester);
      await tester.enterText(find.byKey(const Key('add-id')), text);
      await tester.pumpAndSettle();
      expect(sent('add_connect'), [text]);
      expect(added, ['123456789']);
      expect(find.textContaining('rapp-connect'), findsNothing);
    });

    testWidgets('left in the ID field from while the form was off: 添加设备 takes it as one', (tester) async {
      hub();
      await pump(tester, enabled: false);
      await tester.enterText(find.byKey(const Key('add-id')), text);
      await tester.pumpAndSettle();
      expect(sent('read_connect'), isEmpty);
      await pump(tester);
      await tester.tap(find.byKey(const Key('add-button')));
      await tester.pumpAndSettle();
      expect(t.sent.where((m) => m['cmd'] == 'add_host'), isEmpty);
      expect(sent('add_connect'), [text]);
      expect(added, ['123456789']);
    });

    testWidgets('missing from the clipboard: said at once, the hub is not asked', (tester) async {
      hub();
      await pump(tester);
      for (final clip in [null, '', '123456789@10.0.0.2', 'x' * 200000]) {
        await paste(tester, clip);
        expect(find.text('剪贴板里没有连接串'), findsOneWidget);
      }
      expect(sent('read_connect'), isEmpty);
    });

    for (final (raw, words) in [
      ('connect string incomplete', '连接串不完整，请重新复制'),
      ('connect string too new', '这个连接串要更新 rApp 才能用'),
    ]) {
      testWidgets('that cannot be read: $words', (tester) async {
        hub(readError: raw);
        await pump(tester);
        await paste(tester, text);
        expect(find.text(words), findsOneWidget);
        expect(sent('add_connect'), isEmpty);
      });
    }

    for (final (raw, words) in [
      ('10.0.0.2:22030: bad password', '密码已经改过，请向对方要新的连接串'),
      ('connect saved before', '书房 以前加过，现在登录不上：先删除这台设备，再粘贴一次'),
      ('connect unreachable', '连不上 书房：要和它在同一个局域网，并且它的 rApp 在运行'),
    ]) {
      testWidgets('that does not get in: $words', (tester) async {
        hub(error: raw);
        await pump(tester);
        await paste(tester, text);
        expect(find.text(words), findsOneWidget);
        expect(added, isEmpty);
        expect(tester.widget<RappButton>(find.byKey(const Key('paste-connect'))).onPressed, isNotNull);
      });
    }
  });
}
