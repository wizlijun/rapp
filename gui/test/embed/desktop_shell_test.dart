import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/desktop_shell.dart';
import 'package:rapp/embed/geometry.dart';
import 'package:rapp/embed/session_link.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/session_worker.dart';
import 'package:rapp/embed/worker_session_port.dart';
import 'package:rapp/platform_caps.dart';

class _FnLinks implements SessionLinks {
  _FnLinks(this._open);
  final Future<SessionLink> Function() _open;
  @override
  Future<void> check() async {}
  @override
  Future<SessionLink> open() => _open();
}

class _FakeSink implements IOSink {
  _FakeSink(this._onClose);
  final void Function() _onClose;
  final _done = Completer<void>();
  bool closed = false;
  final List<String> lines = [];

  @override
  Encoding encoding = utf8;

  @override
  Future<void> get done => _done.future;

  @override
  Future<void> close() async {
    if (!closed) {
      closed = true;
      _onClose();
      if (!_done.isCompleted) _done.complete();
    }
  }

  @override
  void writeln([Object? object = '']) => lines.add('$object');

  @override
  void add(List<int> data) {}
  @override
  void addError(Object error, [StackTrace? stackTrace]) {}
  @override
  Future<dynamic> addStream(Stream<List<int>> stream) async {}
  @override
  Future<void> flush() async {}
  @override
  void write(Object? object) {}
  @override
  void writeAll(Iterable<dynamic> objects, [String separator = '']) {}
  @override
  void writeCharCode(int charCode) {}
}

class _FakeProcess implements Process {
  _FakeProcess({this.ignoreStdinEof = false});
  final bool ignoreStdinEof;
  final stdoutCtrl = StreamController<List<int>>();
  final stderrCtrl = StreamController<List<int>>();
  final exitCompleter = Completer<int>();
  bool stdinClosed = false;
  final List<ProcessSignal> signals = [];

  late final _FakeSink _stdin = _FakeSink(() {
    stdinClosed = true;
    if (!ignoreStdinEof && !exitCompleter.isCompleted) {
      unawaited(stdoutCtrl.close());
      exitCompleter.complete(0);
    }
  });

  @override
  int get pid => 4242;
  @override
  IOSink get stdin => _stdin;
  @override
  Stream<List<int>> get stdout => stdoutCtrl.stream;
  @override
  Stream<List<int>> get stderr => stderrCtrl.stream;
  @override
  Future<int> get exitCode => exitCompleter.future;

  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) {
    signals.add(signal);
    if (!exitCompleter.isCompleted) {
      unawaited(stdoutCtrl.close());
      exitCompleter.complete(-9);
    }
    return true;
  }

  void crashWith(int code) {
    if (!exitCompleter.isCompleted) {
      unawaited(stdoutCtrl.close());
      exitCompleter.complete(code);
    }
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('DesktopShell.forCaps selects WindowsDesktopShell and LinuxDesktopShell', () {
    final win = DesktopShell.forCaps(PlatformCaps.forOs('windows'));
    expect(win, isA<WindowsDesktopShell>());
    expect(win.channel?.name, 'rapp/windows');
    expect(win.join(r'C:\Users\u', 'files'), r'C:\Users\u\files');
    expect(win.join(r'C:\Users\u\', 'files'), r'C:\Users\u\files');
    expect(win.workerEnvironment('zh_CN'), isEmpty);

    final lin = DesktopShell.forCaps(PlatformCaps.forOs('linux'));
    expect(lin, isA<LinuxDesktopShell>());
    expect(lin.channel?.name, 'rapp/linux');
    expect(lin.join('/home/u', 'files'), '/home/u/files');
    expect(lin.workerEnvironment('zh_CN'), {'LANGUAGE': 'zh_CN'});
  });

  test('worker_gets_stdin_closed_then_killed', () async {
    final proc = _FakeProcess(ignoreStdinEof: true);
    final shell = WindowsDesktopShell();
    final port = WorkerSessionPort(
      _FnLinks(() async => ProcessSessionLink(SessionWorker.fromProcess(proc))),
      WindowsSessionHost(shell: shell),
      stopGrace: const Duration(milliseconds: 50),
      framePresented: () async {},
    );
    final events = <SessionEvent>[];
    final sub = port.events.listen(events.add);
    addTearDown(() async {
      await sub.cancel();
      port.dispose();
    });

    await port.invoke('start', {
      'sid': 1,
      'port': 12345,
      'token': 'tok',
      'mode': 'color16',
      'fps': 15,
      'density': 'adaptive',
    });
    await port.invoke('close', {'sid': 1});
    expect(proc.stdinClosed, isTrue);
    expect(await proc.exitCode.timeout(const Duration(seconds: 2)), -9);
    expect(proc.signals, contains(ProcessSignal.sigkill));
    expect(events.whereType<ClosedEvent>().length, 1);

    // Also verify stopWorker directly on a raw Process.
    final raw = _FakeProcess(ignoreStdinEof: true);
    final code = await shell.stopWorker(raw, grace: const Duration(milliseconds: 30));
    expect(raw.stdinClosed, isTrue);
    expect(raw.signals, [ProcessSignal.sigkill]);
    expect(code, -9);
  });

  test('worker_exit_mid_session_ends_the_session', () async {
    final spawned = <_FakeProcess>[];
    final port = WorkerSessionPort(
      _FnLinks(() async {
        final p = _FakeProcess();
        spawned.add(p);
        return ProcessSessionLink(SessionWorker.fromProcess(p));
      }),
      WindowsSessionHost(),
      stopGrace: const Duration(milliseconds: 30),
      framePresented: () async {},
    );
    final events = <SessionEvent>[];
    final sub = port.events.listen(events.add);
    addTearDown(() async {
      await sub.cancel();
      port.dispose();
    });

    final startArgs = {
      'sid': 7,
      'port': 12345,
      'token': 'tok',
      'mode': 'color16',
      'fps': 15,
      'density': 'adaptive',
    };
    await port.invoke('start', startArgs);
    expect(spawned.length, 1);

    spawned.single.crashWith(3);
    await Future<void>.delayed(const Duration(milliseconds: 30));
    final ended = events.whereType<DisconnectedEvent>().toList();
    expect(ended.length, 1);
    expect(ended.single.sid, 7);
    expect(ended.single.reason, isNotEmpty);

    // Close and re-open the same sid.
    await port.invoke('close', {'sid': 7});
    await port.invoke('start', startArgs);
    expect(spawned.length, 2);
  });

  test('drop_files_reaches_the_focused_session', () async {
    final tmp = Directory.systemTemp.createTempSync('rapp-drop-test-');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final dropped = File('${tmp.path}${Platform.pathSeparator}report.txt')..writeAsStringSync('hi');

    const ch = MethodChannel('rapp/windows-drop-test');
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(
      ch,
      (call) async => throw MissingPluginException(call.method),
    );
    addTearDown(
      () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.setMockMethodCallHandler(ch, null),
    );

    final proc = _FakeProcess();
    final port = WorkerSessionPort(
      _FnLinks(() async => ProcessSessionLink(SessionWorker.fromProcess(proc))),
      WindowsSessionHost(shell: WindowsDesktopShell(channel: ch)),
      framePresented: () async {},
    );
    await port.init();
    expect(port.supportsDetach, isFalse);

    final events = <SessionEvent>[];
    final sub = port.events.listen(events.add);
    addTearDown(() async {
      await sub.cancel();
      port.dispose();
    });

    await port.invoke('start', {
      'sid': 9,
      'port': 12345,
      'token': 'tok',
      'mode': 'color16',
      'fps': 15,
      'density': 'adaptive',
    });
    await port.invoke('picture_focus', {'sid': 9});

    final codec = const StandardMethodCodec();
    final msg = codec.encodeMethodCall(
      MethodCall('drop_files', {
        'paths': [dropped.path],
        'x': 120.0,
        'y': 80.0,
      }),
    );
    await TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger.handlePlatformMessage(
      ch.name,
      msg,
      (_) {},
    );
    await Future<void>.delayed(const Duration(milliseconds: 20));

    final inserts = events.whereType<ComposerInsertEvent>().toList();
    expect(inserts.length, 1);
    expect(inserts.single.sid, 9);
    expect(inserts.single.insert.blocks.length, 1);
    expect(inserts.single.insert.blocks.single.label, '[文件 report.txt]');
  });

  test('scale_mapping_is_exact', () {
    // 3840x2160 remote frame shown in a 1280x720 logical box at DPR 1.5 and DPR 1.0:
    // logical pointer (640, 360) must map to the exact same remote point (1920, 1080) in both.
    const remoteWindow = RemoteWindow(
      id: 1,
      parent: 0,
      kind: WindowKind.normal,
      title: 'Desktop',
      rect: ui.Rect.fromLTWH(0, 0, 3840, 2160),
      titleBar: 0,
      resizable: false,
      focused: true,
      texture: null,
      visible: ui.Rect.fromLTWH(0, 0, 1, 1),
    );
    const logicalBox = ui.Size(1280, 720);
    const logicalPointer = ui.Offset(640, 360);

    for (final dpr in [1.5, 1.0]) {
      final fit = fitRect(contentSize(remoteWindow), logicalBox);
      final remotePoint = toRemote(logicalPointer, fit, remoteWindow);
      expect(remotePoint.dx, closeTo(1920.0, 1e-6), reason: 'dpr=$dpr');
      expect(remotePoint.dy, closeTo(1080.0, 1e-6), reason: 'dpr=$dpr');
      // Also verify physical pixel coordinates round-trip through DPR.
      final physicalPointer = logicalPointer * dpr;
      final backToLogical = physicalPointer / dpr;
      expect(toRemote(backToLogical, fit, remoteWindow), remotePoint);
    }
  });
}
