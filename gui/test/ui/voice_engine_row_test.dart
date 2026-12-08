import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/voice_input.dart';
import 'package:rapp/ui/voice_engine_row.dart';

import 'helpers.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('rapp/speech');
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
  late List<String> calls;
  late Map<String, Object?> status;

  setUp(() {
    calls = [];
    status = {'engine': 'apple', 'model': 'missing', 'size': 98000000};
    messenger.setMockMethodCallHandler(channel, (c) async {
      calls.add(c.method);
      return c.method == 'status' ? status : null;
    });
  });

  tearDown(() => messenger.setMockMethodCallHandler(channel, null));

  Future<VoiceInput> mount(WidgetTester tester) async {
    final v = VoiceInput();
    addTearDown(v.dispose);
    await tester.pumpWidget(wrap(VoiceEngineRow(voice: v, style: const TextStyle(fontSize: 13))));
    await tester.pump();
    return v;
  }

  String note(WidgetTester tester) => tester.widget<Text>(find.byKey(const Key('voice-engine-note'))).data!;

  testWidgets('asks for the status on mount and shows the engine and the model', (tester) async {
    await mount(tester);
    expect(calls, ['status']);
    expect(find.text('语音识别'), findsOneWidget);
    expect(find.text('系统识别'), findsOneWidget);
    expect(note(tester), '微信模型未下载（约 98 MB），下好后自动换成微信离线识别');
    expect(find.text('下载'), findsOneWidget);
  });

  testWidgets('下载 starts the download; progress and the bar follow status events', (tester) async {
    final v = await mount(tester);
    status = {'engine': 'apple', 'model': 'downloading', 'received': 0, 'total': 98000000, 'size': 98000000};
    await tester.tap(find.byKey(const Key('voice-engine-download')));
    await tester.pump();
    expect(calls, ['status', 'download', 'status']);
    await v.handle(const MethodCall('status',
        {'engine': 'apple', 'model': 'downloading', 'received': 44000000, 'total': 98000000, 'size': 98000000}));
    await tester.pump();
    expect(note(tester), '微信模型下载中 44%（44 / 98 MB）');
    expect(tester.widget<LinearProgressIndicator>(find.byKey(const Key('voice-engine-progress'))).value,
        closeTo(0.449, 0.001));
    expect(find.byKey(const Key('voice-engine-download')), findsNothing);
    await v.handle(const MethodCall('status', {'engine': 'wx', 'model': 'ready', 'size': 98000000}));
    await tester.pump();
    expect(find.text('微信离线识别'), findsOneWidget);
    expect(note(tester), '微信模型已就绪');
    expect(find.byKey(const Key('voice-engine-progress')), findsNothing);
  });

  testWidgets('麦克风模式 opens the system modes; the line follows the picked one', (tester) async {
    status = {'engine': 'xasr', 'kind': 'xasr', 'model': 'ready', 'mic_mode': 'standard'};
    Object? reply = 'ok';
    messenger.setMockMethodCallHandler(channel, (c) async {
      calls.add(c.method);
      return c.method == 'status' ? status : reply;
    });
    final v = await mount(tester);
    String mic() => tester.widget<Text>(find.byKey(const Key('voice-mic-note'))).data!;
    expect(mic(), '旁边有人说话？在麦克风模式里选「语音突显」');
    await tester.tap(find.byKey(const Key('voice-mic-mode')));
    await tester.pump();
    expect(calls, ['status', 'mic_mode']);
    await v.handle(MethodCall('status', {...status, 'mic_mode': 'isolation'}));
    await tester.pump();
    expect(mic(), '已开「语音突显」，会压低旁边的声音');
    reply = 'denied';
    await tester.tap(find.byKey(const Key('voice-mic-mode')));
    await tester.pump();
    expect(mic(), '需要麦克风权限，在系统设置里打开');
  });

  testWidgets('no 麦克风模式 where the system has none', (tester) async {
    await mount(tester);
    expect(find.byKey(const Key('voice-mic-mode')), findsNothing);
  });

  testWidgets('a failure offers 重试 with its reason', (tester) async {
    status = {'engine': 'apple', 'model': 'failed', 'error': 'wifi', 'size': 98000000};
    await mount(tester);
    expect(note(tester), '微信模型只在 Wi-Fi 下下载，连上 Wi-Fi 再点重试');
    expect(find.text('重试'), findsOneWidget);
  });

  testWidgets('X-ASR: the app was closed midway: 重试 goes on', (tester) async {
    status = {'engine': 'apple', 'kind': 'xasr', 'model': 'failed', 'error': 'stopped', 'size': 133895136};
    await mount(tester);
    expect(note(tester), 'X-ASR 模型没下完，点重试接着下');
    expect(find.text('重试'), findsOneWidget);
  });

  testWidgets('X-ASR: 下载 first says whose model it is; 取消 downloads nothing', (tester) async {
    status = {'engine': 'apple', 'kind': 'xasr', 'model': 'missing', 'size': 133895136};
    await mount(tester);
    expect(note(tester), '可以下载 X-ASR 离线模型（约 134 MB），在本机识别，录音不上传');
    await tester.tap(find.byKey(const Key('voice-engine-download')));
    await tester.pumpAndSettle();
    expect(find.textContaining('Apache-2.0'), findsOneWidget);
    expect(find.textContaining('GitHub'), findsOneWidget);
    await tester.tap(find.byKey(const Key('voice-model-cancel')));
    await tester.pumpAndSettle();
    expect(calls, ['status']);
    await tester.tap(find.byKey(const Key('voice-engine-download')));
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('voice-model-ok')));
    await tester.pumpAndSettle();
    expect(calls, ['status', 'download', 'status']);
  });

  testWidgets('X-ASR: 重试 asks nothing again', (tester) async {
    status = {'engine': 'apple', 'kind': 'xasr', 'model': 'failed', 'size': 133895136};
    await mount(tester);
    expect(note(tester), 'X-ASR 模型下载失败');
    await tester.tap(find.text('重试'));
    await tester.pumpAndSettle();
    expect(calls, ['status', 'download', 'status']);
  });

  testWidgets('X-ASR: 删除 asks, then goes back to the system recogniser', (tester) async {
    status = {'engine': 'xasr', 'kind': 'xasr', 'model': 'ready', 'size': 133895136};
    await mount(tester);
    expect(find.text('X-ASR 离线识别'), findsOneWidget);
    await tester.tap(find.byKey(const Key('voice-engine-delete')));
    await tester.pumpAndSettle();
    status = {'engine': 'apple', 'kind': 'xasr', 'model': 'missing', 'size': 133895136};
    await tester.tap(find.byKey(const Key('voice-model-ok')));
    await tester.pumpAndSettle();
    expect(calls, ['status', 'delete', 'status']);
    expect(find.text('系统识别'), findsOneWidget);
    expect(find.byKey(const Key('voice-engine-delete')), findsNothing);
  });

  testWidgets('a system recogniser has no model line', (tester) async {
    status = {'engine': 'system'};
    await mount(tester);
    expect(find.text('系统识别'), findsOneWidget);
    expect(find.byKey(const Key('voice-engine-note')), findsNothing);
  });

  testWidgets('no voice: Android says why, other platforms show nothing', (tester) async {
    try {
      debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
      await tester.pumpWidget(wrap(const VoiceEngineRow(voice: null, style: TextStyle(fontSize: 13))));
      expect(find.byKey(const Key('voice-engine')), findsNothing);
      debugDefaultTargetPlatformOverride = TargetPlatform.android;
      await tester.pumpWidget(wrap(const VoiceEngineRow(key: Key('a'), voice: null, style: TextStyle(fontSize: 13))));
      expect(find.text('暂不可用'), findsOneWidget);
      expect(find.text('本机没有可用的中文语音识别'), findsOneWidget);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  test('voiceModelNote covers every state', () {
    VoiceEngineStatus s(String? model, {String engine = 'apple', String? error}) =>
        VoiceEngineStatus(engine: engine, model: model, size: 98000000, error: error);
    expect(voiceModelNote(s('unpacking')), '微信模型下载好了，正在解压');
    expect(voiceModelNote(s('loading')), '正在加载微信模型');
    expect(voiceModelNote(s('unsupported')), '这台设备跑不了微信模型');
    expect(voiceModelNote(s('disk_short')), '空间不够，下载微信模型要约 294 MB 空间');
    expect(voiceModelNote(s('failed', error: 'load')), '微信模型加载失败，点重试重新下载');
    expect(voiceModelNote(s('failed')), '微信模型下载失败');
    expect(voiceModelNote(s('ready', engine: 'whisper')), 'Whisper 模型已就绪');
    expect(voiceEngineLabel('none'), '暂不可用');
    expect(voiceEngineLabel('whisper'), 'Whisper 本地识别');
  });
}
