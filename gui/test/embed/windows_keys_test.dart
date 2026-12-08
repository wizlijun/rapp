import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/desktop_shell.dart';
import 'package:rapp/embed/modifier_latch.dart';
import 'package:rapp/embed/session_link.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/session_worker.dart';
import 'package:rapp/embed/worker_session_port.dart';
import 'package:rapp/main.dart' show buildSessionPorts;
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/term/term_session_port.dart';

class _FnLinks implements SessionLinks {
  _FnLinks(this._open);
  final Future<SessionLink> Function() _open;
  @override
  Future<void> check() async {}
  @override
  Future<SessionLink> open() => _open();
}

class _RecordingSink implements IOSink {
  final lines = <String>[];
  final _done = Completer<void>();

  @override
  Encoding encoding = utf8;
  @override
  Future<void> get done => _done.future;
  @override
  Future<void> close() async {
    if (!_done.isCompleted) _done.complete();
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

class _RecordingProcess implements Process {
  final sink = _RecordingSink();
  final _stdout = StreamController<List<int>>();
  final _stderr = StreamController<List<int>>();
  final _exit = Completer<int>();

  List<Map<String, dynamic>> get keyCommands => sink.lines
      .map((l) => jsonDecode(l) as Map<String, dynamic>)
      .where((m) => m['cmd'] == 'key')
      .toList();

  @override
  int get pid => 1234;
  @override
  IOSink get stdin => sink;
  @override
  Stream<List<int>> get stdout => _stdout.stream;
  @override
  Stream<List<int>> get stderr => _stderr.stream;
  @override
  Future<int> get exitCode => _exit.future;
  @override
  bool kill([ProcessSignal signal = ProcessSignal.sigterm]) {
    if (!_exit.isCompleted) {
      unawaited(_stdout.close());
      _exit.complete(0);
    }
    return true;
  }
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();

  test('windows_gets_a_worker_port_and_terminals', () {
    final winCaps = PlatformCaps.forOs('windows');
    final built = buildSessionPorts(platformCaps: winCaps, bin: r'C:\rapp\app-0.1.0', os: 'windows', data: () => const DataDir(r'C:\d', os: 'windows'));
    expect(built.port, isA<WorkerSessionPort>());
    final wp = built.port as WorkerSessionPort;
    expect(wp.host, isA<WindowsSessionHost>());
    expect((wp.links as ProcessSessionLinks).executable, r'C:\rapp\app-0.1.0\rapp-session.exe');
    expect(built.termPort, isA<TermSessionPort>());
  });

  group('Windows keyboard mapping', () {
    late PlatformCaps prevCaps;
    late _RecordingProcess proc;
    late WorkerSessionPort port;

    setUp(() async {
      prevCaps = caps;
      caps = PlatformCaps.forOs('windows');
      proc = _RecordingProcess();
      port = WorkerSessionPort(
        _FnLinks(() async => ProcessSessionLink(SessionWorker.fromProcess(proc))),
        WindowsSessionHost(),
        framePresented: () async {},
      );
      await port.invoke('start', {
        'sid': 1,
        'port': 12345,
        'token': 'tok',
        'mode': 'color16',
        'fps': 15,
        'density': 'adaptive',
      });
      await port.invoke('picture_focus', {'sid': 1, 'compose': true});
    });

    tearDown(() {
      port.dispose();
      proc.kill();
      caps = prevCaps;
    });

    testWidgets('ctrl_c_is_command_c', (tester) async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft, physicalKey: PhysicalKeyboardKey.controlLeft);
      try {
        final handled = port.handleKeyEvent(
          1,
          const KeyDownEvent(
            physicalKey: PhysicalKeyboardKey.keyC,
            logicalKey: LogicalKeyboardKey.keyC,
            timeStamp: Duration.zero,
          ),
        );
        expect(handled, isTrue);
        expect(proc.keyCommands.last['keyCode'], 8); // Mac 'c'
        expect(proc.keyCommands.last['modifiers'], latchCmd);
        expect(proc.keyCommands.last['down'], isTrue);
      } finally {
        await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft, physicalKey: PhysicalKeyboardKey.controlLeft);
      }
    });

    testWidgets('alt_is_option', (tester) async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.altLeft, physicalKey: PhysicalKeyboardKey.altLeft);
      try {
        final handled = port.handleKeyEvent(
          1,
          const KeyDownEvent(
            physicalKey: PhysicalKeyboardKey.keyA,
            logicalKey: LogicalKeyboardKey.keyA,
            timeStamp: Duration.zero,
          ),
        );
        expect(handled, isTrue);
        expect(proc.keyCommands.last['keyCode'], 0); // Mac 'a'
        expect(proc.keyCommands.last['modifiers'], latchOpt);
        expect(proc.keyCommands.last['down'], isTrue);
      } finally {
        await tester.sendKeyUpEvent(LogicalKeyboardKey.altLeft, physicalKey: PhysicalKeyboardKey.altLeft);
      }
    });

    testWidgets('win_key_is_not_sent', (tester) async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.metaLeft, physicalKey: PhysicalKeyboardKey.metaLeft);
      try {
        expect(
          port.handleKeyEvent(
            1,
            const KeyDownEvent(
              physicalKey: PhysicalKeyboardKey.metaLeft,
              logicalKey: LogicalKeyboardKey.metaLeft,
              timeStamp: Duration.zero,
            ),
          ),
          isFalse,
        );
        expect(
          port.handleKeyEvent(
            1,
            const KeyDownEvent(
              physicalKey: PhysicalKeyboardKey.keyR,
              logicalKey: LogicalKeyboardKey.keyR,
              timeStamp: Duration.zero,
            ),
          ),
          isFalse,
        );
        expect(proc.keyCommands, isEmpty);
      } finally {
        await tester.sendKeyUpEvent(LogicalKeyboardKey.metaLeft, physicalKey: PhysicalKeyboardKey.metaLeft);
      }
    });

    testWidgets('f11_is_local_fullscreen', (tester) async {
      final handled = port.handleKeyEvent(
        1,
        const KeyDownEvent(
          physicalKey: PhysicalKeyboardKey.f11,
          logicalKey: LogicalKeyboardKey.f11,
          timeStamp: Duration.zero,
        ),
      );
      expect(handled, isFalse);
      expect(proc.keyCommands, isEmpty);
    });

    testWidgets('ctrl_enter_goes_to_the_composer', (tester) async {
      await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft, physicalKey: PhysicalKeyboardKey.controlLeft);
      try {
        final handled = port.handleKeyEvent(
          1,
          const KeyDownEvent(
            physicalKey: PhysicalKeyboardKey.enter,
            logicalKey: LogicalKeyboardKey.enter,
            timeStamp: Duration.zero,
          ),
        );
        expect(handled, isFalse);
        expect(proc.keyCommands, isEmpty);
      } finally {
        await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft, physicalKey: PhysicalKeyboardKey.controlLeft);
      }
    });

    testWidgets('altgr_e_is_not_sent_as_command_option_e', (tester) async {
      final inserts = <ComposerInsertEvent>[];
      final sub = port.events.where((e) => e is ComposerInsertEvent).listen((e) => inserts.add(e as ComposerInsertEvent));
      addTearDown(sub.cancel);

      // Windows reports AltGr as altGraph (often alongside Ctrl+Alt).
      HardwareKeyboard.instance.handleKeyEvent(
        const KeyDownEvent(
          physicalKey: PhysicalKeyboardKey.altRight,
          logicalKey: LogicalKeyboardKey.altGraph,
          timeStamp: Duration.zero,
        ),
      );
      await tester.sendKeyDownEvent(
        LogicalKeyboardKey.controlLeft,
        physicalKey: PhysicalKeyboardKey.controlLeft,
        platform: 'windows',
      );
      try {
        final handled = port.handleKeyEvent(
          1,
          const KeyDownEvent(
            physicalKey: PhysicalKeyboardKey.keyE,
            logicalKey: LogicalKeyboardKey.keyE,
            character: '€',
            timeStamp: Duration.zero,
          ),
        );
        expect(handled, isTrue);
        // Must NOT send a raw Command+Option+E key command to the remote host.
        expect(proc.keyCommands, isEmpty);
        await tester.pump();
        expect(inserts.length, 1);
        expect(inserts.single.insert.text, '€');
      } finally {
        await tester.sendKeyUpEvent(
          LogicalKeyboardKey.controlLeft,
          physicalKey: PhysicalKeyboardKey.controlLeft,
          platform: 'windows',
        );
        HardwareKeyboard.instance.handleKeyEvent(
          const KeyUpEvent(
            physicalKey: PhysicalKeyboardKey.altRight,
            logicalKey: LogicalKeyboardKey.altGraph,
            timeStamp: Duration.zero,
          ),
        );
      }
    });
  });
}
