import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/linux_candidates.dart';
import 'package:rapp/embed/local_ime.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('Windows localImeForPlatform uses ChannelLocalIme over rapp/local-ime', () async {
    debugDefaultTargetPlatformOverride = TargetPlatform.windows;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);

    final calls = <MethodCall>[];
    const ch = MethodChannel('rapp/local-ime');
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(ch, (call) async {
      calls.add(call);
      return switch (call.method) {
        'current' => {'id': 'hkl:0000000008040804', 'ascii': false},
        'toChinese' => 'hkl:0000000008040804',
        _ => null,
      };
    });
    addTearDown(() => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(ch, null));

    final ime = localImeForPlatform();
    expect(ime, isA<ChannelLocalIme>());
    expect(await ime.current(), (id: 'hkl:0000000008040804', ascii: false));
    expect(await ime.toChinese('hkl:0000000008040804'), 'hkl:0000000008040804');
    await ime.toEnglish();
    expect(calls.map((c) => c.method), ['current', 'toChinese', 'toEnglish']);
  });

  testWidgets('Windows candidate surface uses rapp/windows_candidates, renders inline and forwards select/page', (
    tester,
  ) async {
    const channel = MethodChannel('rapp/windows_candidates');
    final sent = <MethodCall>[];
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, (call) async {
      sent.add(call);
      return null;
    });
    addTearDown(
      () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(channel, null),
    );

    final focus = FocusNode();
    final controller = TextEditingController();
    addTearDown(() {
      focus.dispose();
      controller.dispose();
    });

    await tester.pumpWidget(
      MaterialApp(
        home: Scaffold(
          body: SizedBox(
            width: 480,
            height: 200,
            child: LinuxCandidatesSurface(
              focus: focus,
              controller: controller,
              style: const TextStyle(fontSize: 15, height: 22 / 15, color: Colors.white),
              maxHeight: 160,
              child: TextField(focusNode: focus, controller: controller),
            ),
          ),
        ),
      ),
    );
    focus.requestFocus();
    await tester.pump();
    await tester.pump();

    final stateCalls = sent.where((c) => c.method == 'state').toList();
    expect(stateCalls, isNotEmpty);
    final lastState = (stateCalls.last.arguments as Map).cast<Object?, Object?>();
    final editorId = lastState['editor'] as String;
    final epoch = lastState['epoch'] as int;
    expect(lastState['active'], isTrue);

    await TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.handlePlatformMessage(
      channel.name,
      channel.codec.encodeMethodCall(
        MethodCall('candidates', {
          'editor': editorId,
          'epoch': epoch,
          'token': 'win-1-1',
          'serial': '1',
          'cursor': 0,
          'previous': false,
          'next': true,
          'rows': [
            {'index': 0, 'label': '1', 'text': '你好'},
            {'index': 1, 'label': '2', 'text': '世界'},
          ],
        }),
      ),
      (_) {},
    );
    await tester.pump();
    await tester.pump();

    expect(find.textContaining('你好'), findsOneWidget);
    expect(sent.any((c) => c.method == 'rendered'), isTrue);

    await tester.tap(find.textContaining('世界'));
    await tester.pump();
    final select = sent.lastWhere((c) => c.method == 'select');
    expect((select.arguments as Map)['index'], 1);
  }, variant: TargetPlatformVariant.only(TargetPlatform.windows));
}
