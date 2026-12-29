import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/widgets.dart' show AppLifecycleState;
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/voice_input.dart';
import 'package:rapp/embed/windows_speech.dart';

class _FakeProcess implements Process {
  final _stdout = StreamController<List<int>>();
  final _stderr = StreamController<List<int>>();
  final _stdin = StreamController<List<int>>();
  final _exit = Completer<int>();
  final List<Map<String, dynamic>> sent = [];
  bool killed = false;

  _FakeProcess() {
    _stdin.stream.transform(utf8.decoder).transform(const LineSplitter()).listen((line) {
      if (line.trim().isEmpty) return;
      sent.add(jsonDecode(line) as Map<String, dynamic>);
      onCommand?.call(sent.last);
    });
  }

  void Function(Map<String, dynamic> cmd)? onCommand;

  void emit(Map<String, Object?> event) {
    _stdout.add(utf8.encode('${jsonEncode(event)}\n'));
  }

  @override
  Future<int> get exitCode => _exit.future;

  @override
  int get pid => 4242;

  @override
  Stream<List<int>> get stderr => _stderr.stream;

  @override
  late final IOSink stdin = IOSink(_stdin.sink);

  @override
  Stream<List<int>> get stdout => _stdout.stream;

  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) {
    killed = true;
    if (!_exit.isCompleted) _exit.complete(0);
    unawaited(_stdout.close());
    unawaited(_stderr.close());
    return true;
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('engine, status, download, delete, mic_mode, start/partial/timing/final follow macOS X-ASR contract', () async {
    final proc = _FakeProcess();
    var ready = false;
    var micMode = 'standard';
    proc.onCommand = (cmd) {
      final id = cmd['id'];
      switch (cmd['cmd']) {
        case 'engine':
          proc.emit({
            'event': 'status',
            'status': {'engine': 'system', 'kind': 'xasr', 'mic_mode': micMode, 'model': 'missing', 'size': 133895136},
          });
          proc.emit({
            'event': 'engine',
            'id': id,
            'name': 'system',
            'final_wait_ms': 5100,
            'denied': '需要麦克风权限',
            'unavailable': '暂不可用',
          });
        case 'download':
          ready = true;
        case 'delete':
          ready = false;
          proc.emit({
            'event': 'status',
            'status': {'engine': 'system', 'kind': 'xasr', 'mic_mode': micMode, 'model': 'missing', 'size': 133895136},
          });
          proc.emit({'event': 'delete_reply', 'id': id, 'ok': true});
        case 'mic_mode':
          micMode = micMode == 'standard' ? 'isolation' : 'standard';
          proc.emit({
            'event': 'status',
            'status': {
              'engine': ready ? 'xasr' : 'system',
              'kind': 'xasr',
              'mic_mode': micMode,
              'model': ready ? 'ready' : 'missing',
              'size': 133895136,
            },
          });
          proc.emit({'event': 'mic_mode_reply', 'id': id, 'result': 'ok'});
        case 'status':
          proc.emit({
            'event': 'status_reply',
            'id': id,
            'status': ready
                ? {'engine': 'xasr', 'kind': 'xasr', 'mic_mode': micMode, 'model': 'ready', 'size': 133895136}
                : {'engine': 'system', 'kind': 'xasr', 'mic_mode': micMode, 'model': 'missing', 'size': 133895136},
          });
        case 'start':
          proc.emit({'event': 'start_reply', 'id': id, 'result': 'ok'});
        case 'stop':
          proc.emit({'event': 'timing', 'first_partial_ms': 120, 'final_ms': 80});
          proc.emit({'event': 'final', 'text': '你好世界'});
      }
    };

    var spawns = 0;
    final channel = WindowsSpeechChannel(
      executable: 'rapp-speech.exe',
      isFocused: () async => true,
      spawn: (_, _) async {
        spawns++;
        return proc;
      },
    );
    final voice = VoiceInput(channel: channel);
    addTearDown(voice.dispose);

    await voice.loadEngine(localDir: r'C:\data\local');
    await Future<void>.delayed(Duration.zero);
    expect(spawns, 1);
    expect(voice.engineName, 'system');
    expect(voice.finalWait, const Duration(milliseconds: 5100));
    expect(voice.engineStatus.value?.engine, 'system');
    expect(voice.engineStatus.value?.kind, 'xasr');
    expect(voice.engineStatus.value?.micMode, 'standard');
    expect(voice.engineStatus.value?.model, 'missing');
    expect(voice.engineStatus.value?.canDownload, isTrue);

    expect(await voice.chooseMicMode(), isNull);
    await Future<void>.delayed(Duration.zero);
    expect(voice.engineStatus.value?.micMode, 'isolation');

    await voice.downloadModel();
    expect(proc.sent.any((m) => m['cmd'] == 'download'), isTrue);
    await Future<void>.delayed(Duration.zero);
    expect(voice.engineStatus.value?.engine, 'xasr');
    expect(voice.engineStatus.value?.model, 'ready');
    expect(voice.engineStatus.value?.canDelete, isTrue);

    expect(await voice.start(), VoiceStart.ok);
    proc.emit({'event': 'level', 'value': 0.45});
    proc.emit({'event': 'partial', 'text': '你好'});
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(voice.text, '你好');
    expect(voice.level.value, closeTo(0.45, 1e-6));

    final out = await voice.stop();
    expect(out, '你好世界');
    expect(voice.lastTiming?.firstPartialMs, 120);
    expect(voice.lastTiming?.finalMs, 80);

    await voice.deleteModel();
    expect(proc.sent.any((m) => m['cmd'] == 'delete'), isTrue);
    await Future<void>.delayed(Duration.zero);
    expect(voice.engineStatus.value?.engine, 'system');
    expect(voice.engineStatus.value?.model, 'missing');
    // Persistent worker stays alive across calls without re-spawning.
    expect(spawns, 1);
  });

  // rt-voice-lost 12-27: holding a seat on the round table's canvas (WebView2 in a child window) takes the keyboard focus
  // from Flutter's view; Flutter says inactive though the window is still in front. That cut the recording off mid-hold.
  test('inactive with the window still in front keeps recording; with it gone, interrupts', () async {
    final proc = _FakeProcess();
    proc.onCommand = (cmd) {
      if (cmd['cmd'] == 'start') {
        proc.emit({'event': 'start_reply', 'id': cmd['id'], 'result': 'ok'});
      }
    };
    var front = true;
    final channel = WindowsSpeechChannel(
      executable: 'rapp-speech.exe',
      isFocused: () async => front,
      spawn: (_, _) async => proc,
    );
    final voice = VoiceInput(channel: channel);
    addTearDown(voice.dispose);

    String? err;
    voice.onError = (c) => err = c;
    expect(await voice.start(), VoiceStart.ok);
    proc.emit({'event': 'partial', 'text': '大家好'});
    channel.didChangeAppLifecycleState(AppLifecycleState.inactive);
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(err, isNull);
    expect(voice.phase, VoicePhase.listening);
    expect(proc.sent.any((m) => m['cmd'] == 'cancel'), isFalse);

    front = false;
    channel.didChangeAppLifecycleState(AppLifecycleState.inactive);
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(err, 'interrupted');
    expect(voice.phase, VoicePhase.idle);
    expect(voice.text, '大家好', reason: 'what was heard stays on show');
  });

  test('rapp voice records with the window behind it, and leaving the front does not stop it (rapp-voice)', () async {
    final proc = _FakeProcess();
    proc.onCommand = (cmd) {
      if (cmd['cmd'] == 'start') {
        proc.emit({'event': 'start_reply', 'id': cmd['id'], 'result': 'ok'});
      }
      if (cmd['cmd'] == 'stop') proc.emit({'event': 'final', 'text': '大家好呀'});
    };
    final channel = WindowsSpeechChannel(
      executable: 'rapp-speech.exe',
      isFocused: () async => false,
      spawn: (_, _) async => proc,
    );
    final voice = VoiceInput(channel: channel);
    addTearDown(voice.dispose);

    String? err;
    voice.onError = (c) => err = c;
    // A hold in the window, with the window behind, is not taken; another program's is.
    expect(await voice.start(), VoiceStart.cancelled);
    expect(await voice.start(background: true), VoiceStart.ok);
    channel.onWindowBlur();
    channel.didChangeAppLifecycleState(AppLifecycleState.inactive);
    channel.didChangeAppLifecycleState(AppLifecycleState.hidden);
    await Future<void>.delayed(const Duration(milliseconds: 20));
    expect(err, isNull);
    expect(voice.phase, VoicePhase.listening);
    expect(proc.sent.any((m) => m['cmd'] == 'cancel'), isFalse);
    expect(await voice.stop(), '大家好呀');
  });

  test('window blur interrupts an active recording and sends cancel', () async {
    final proc = _FakeProcess();
    proc.onCommand = (cmd) {
      if (cmd['cmd'] == 'start') {
        proc.emit({'event': 'start_reply', 'id': cmd['id'], 'result': 'ok'});
      }
    };
    final channel = WindowsSpeechChannel(
      executable: 'rapp-speech.exe',
      isFocused: () async => true,
      spawn: (_, _) async => proc,
    );
    final voice = VoiceInput(channel: channel);
    addTearDown(voice.dispose);

    String? err;
    voice.onError = (c) => err = c;
    expect(await voice.start(), VoiceStart.ok);
    channel.onWindowBlur();
    await Future<void>.delayed(Duration.zero);
    expect(err, 'interrupted');
    expect(voice.phase, VoicePhase.idle);
    expect(proc.sent.any((m) => m['cmd'] == 'cancel'), isTrue);
  });
}
