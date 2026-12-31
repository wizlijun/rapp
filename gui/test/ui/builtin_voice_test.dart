// 内置语音输入: off by default where a voice input method is installed (macOS, Windows); off, nothing of it shows.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/side_panel.dart';

import '../embed/voice_button_test.dart' show FakeVoice;
import '../fakes.dart';
import 'helpers.dart';

void main() {
  late Directory tmp;
  late FakeSessionPort port;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('builtin_voice');
    Directory('${tmp.path}/local').createSync();
    File('${tmp.path}/local/service.json').writeAsStringSync('{"id":"dev1"}');
    port = FakeSessionPort();
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  MainState make({bool ime = true, bool? chosen}) {
    final s = MainState(
        hub: HubClient(FakeTransport()),
        data: DataDir(tmp.path),
        prefs: UiPrefs(builtinVoice: chosen),
        port: port,
        voice: FakeVoice(),
        voiceIme: ime);
    addTearDown(s.dispose);
    return s;
  }

  const desktop = TargetPlatformVariant({TargetPlatform.macOS, TargetPlatform.linux, TargetPlatform.windows});

  testWidgets('the default follows what is installed, a choice stays', (t) async {
    expect(make(ime: true).voice, isNull);
    expect(make(ime: false).voice, isNotNull);
    expect(make(ime: true, chosen: true).voice, isNotNull);
    expect(make(ime: false, chosen: false).voice, isNull);
  }, variant: desktop);

  test('a voice that comes after the app is up is taken once, and the app is told (android-parity)', () {
    final s = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), port: port);
    addTearDown(s.dispose);
    expect(s.voice, isNull);
    var told = 0;
    s.addListener(() => told++);
    final v = FakeVoice();
    s.adoptVoice(v);
    expect(s.voice, same(v));
    expect(told, 1);
    s.adoptVoice(FakeVoice());
    expect(s.voice, same(v), reason: 'one already there stays');
    expect(told, 1);
  });

  testWidgets('no switch elsewhere: voice as before', (t) async {
    final s = make(ime: true, chosen: false);
    expect(s.voiceSwitchable, isFalse);
    expect(s.voice, isNotNull);
  }, variant: const TargetPlatformVariant({TargetPlatform.iOS, TargetPlatform.android}));

  testWidgets('the settings: only the switch while off, the rest with it', (t) async {
    final s = make();
    await t.binding.setSurfaceSize(const Size(800, 1600));
    addTearDown(() => t.binding.setSurfaceSize(null));
    await t.pumpWidget(wrap(ListenableBuilder(
        listenable: s, builder: (_, _) => SidePanel(state: s, devicesTab: const Text('d')))));
    const rows = [Key('voice-hotkey'), Key('voice-ai-tidy'), Key('voice-ai-think'), Key('voice-tidy-mode-note')];
    for (final k in rows) {
      expect(find.byKey(k), findsNothing);
    }
    await t.ensureVisible(find.byKey(const Key('builtin-voice')));
    await t.tap(find.byKey(const Key('builtin-voice')));
    await t.pump();
    for (final k in rows) {
      expect(find.byKey(k), findsOneWidget);
    }
    expect(UiPrefs.load('${tmp.path}/devices/dev1').builtinVoice, isTrue);
  }, variant: desktop);
}
