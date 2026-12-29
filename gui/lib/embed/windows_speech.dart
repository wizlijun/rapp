// Windows speech transport: a persistent `rapp-speech.exe` worker speaking newline-delimited JSON
// on stdin/stdout, aligned with macOS `SpeechPlugin` + `SpeechEngineAuto`:
// X-ASR offline ASR (`rapp-speech-xasr`) once downloaded & loaded, falling back to Windows system
// speech recognition (SAPI 5) until ready.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:window_manager/window_manager.dart';

import '../paths.dart';

class WindowsSpeechChannel extends MethodChannel
    with WidgetsBindingObserver, WindowListener {
  /// Matches macOS `SpeechEngineWx.dartWait` (5.1 s): system fallback finishes within 0.9 s natively.
  static const defaultFinalWait = Duration(milliseconds: 5100);

  WindowsSpeechChannel({
    String? executable,
    Future<bool> Function()? isFocused,
    Future<Process> Function(String, List<String>)? spawn,
    this.startWait = const Duration(seconds: 15),
    this.replyWait = const Duration(seconds: 10),
  }) : executable =
           executable ??
           findBinary(
             'rapp-speech',
             binDir(Platform.environment, Platform.resolvedExecutable),
             Platform.operatingSystem,
           ) ??
           '${binDir(Platform.environment, Platform.resolvedExecutable)}${Platform.pathSeparator}rapp-speech.exe',
       isFocused = isFocused ?? (() => windowManager.isFocused()),
       _customSpawn = spawn != null,
       _spawn = spawn ?? ((exe, args) => Process.start(exe, args)),
       super('rapp/windows-speech');

  final String executable;
  final Future<bool> Function() isFocused;
  final bool _customSpawn;
  final Future<Process> Function(String, List<String>) _spawn;
  final Duration startWait, replyWait;

  Future<dynamic> Function(MethodCall)? _handler;
  Process? _process;
  Future<Process?>? _spawning;
  bool _disposed = false;
  bool _observing = false;
  bool _recording = false;
  bool _stopped = false;

  /// This recording was asked for by another program (`rapp voice`, rapp-voice spec §5): rApp's window need not be in front,
  /// and losing the focus does not stop it.
  bool _background = false;
  String? _localDir;
  int _nextId = 1;
  int _runEpoch = 0;

  final Map<int, Completer<Object?>> _pending = {};

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.resumed) return;
    if (state == AppLifecycleState.inactive) {
      // Flutter's view lost the keyboard focus. That also happens with the window still in front, when a press goes into
      // a web view inside it: the round table's canvas is WebView2 in a child window, so holding a seat there took the
      // focus and cut the recording off mid-hold (rt-voice-lost 12-27). Only a window no longer in front stops it; the
      // hold's own end (the left button's release, polled natively) stops it otherwise.
      final epoch = _runEpoch;
      unawaited(_inFront().then((front) {
        if (!front && epoch == _runEpoch) _interrupt();
      }));
      return;
    }
    _interrupt();
  }

  /// Whether rApp's window is still the one in front; false when that cannot be asked.
  Future<bool> _inFront() async {
    try {
      return await isFocused();
    } on PlatformException {
      return false;
    } on MissingPluginException {
      return false;
    }
  }

  @override
  void onWindowBlur() => _interrupt();

  void _interrupt() {
    if (!_recording || _stopped || _background) return;
    _recording = false;
    _stopped = false;
    ++_runEpoch;
    _send({'cmd': 'cancel'});
    _emit('error', {'code': 'interrupted'});
  }

  @override
  void setMethodCallHandler(Future<dynamic> Function(MethodCall)? handler) {
    _handler = handler;
    if (handler == null) {
      _disposed = true;
      if (_observing) {
        WidgetsBinding.instance.removeObserver(this);
        windowManager.removeListener(this);
        _observing = false;
      }
      _failPending();
      final p = _process;
      _process = null;
      if (p != null) {
        try {
          p.stdin.close();
        } catch (_) {}
        p.kill();
      }
    }
  }

  void _ensureObserving() {
    if (_observing || _disposed) return;
    WidgetsBinding.instance.addObserver(this);
    windowManager.addListener(this);
    _observing = true;
  }

  void _emit(String method, Map<String, Object?> args) {
    Timer.run(() {
      if (!_disposed) {
        unawaited(_handler?.call(MethodCall(method, args)));
      }
    });
  }

  void _failPending() {
    for (final c in _pending.values) {
      if (!c.isCompleted) c.complete(null);
    }
    _pending.clear();
  }

  Future<Process?> _ensureProcess() async {
    if (_disposed) return null;
    if (_process != null) return _process;
    if (_spawning != null) return _spawning;
    final fut = _doSpawn();
    _spawning = fut;
    try {
      return await fut;
    } finally {
      if (identical(_spawning, fut)) _spawning = null;
    }
  }

  Future<Process?> _doSpawn() async {
    if (!_customSpawn && !File(executable).existsSync()) return null;
    try {
      final p = await _spawn(executable, const []);
      if (_disposed) {
        p.kill();
        return null;
      }
      _process = p;
      p.stdout
          .transform(utf8.decoder)
          .transform(const LineSplitter())
          .listen(
            (line) => _onLine(p, line),
            onError: (Object _) {
              if (identical(_process, p)) p.kill();
            },
          );
      unawaited(p.stderr.drain<void>());
      unawaited(p.stdin.done.catchError((Object _) {}));
      unawaited(
        p.exitCode.then((_) {
          if (!identical(_process, p)) return;
          _process = null;
          final wasRecording = _recording;
          _recording = false;
          _stopped = false;
          _failPending();
          if (wasRecording && !_disposed) {
            _emit('error', {'code': 'unavailable'});
          }
        }),
      );
      if (_localDir != null) {
        // Re-sync local_dir after a worker restart so status/model paths remain intact.
        _send({'cmd': 'engine', 'id': 0, 'local_dir': _localDir});
      }
      return p;
    } on ProcessException {
      return null;
    } on FileSystemException {
      return null;
    }
  }

  void _send(Map<String, Object?> msg) {
    final p = _process;
    if (p == null || _disposed) return;
    try {
      p.stdin.writeln(jsonEncode(msg));
    } catch (_) {
      // Exit handler will reset state.
    }
  }

  void _onLine(Process p, String line) {
    if (_disposed || !identical(_process, p)) return;
    if (line.length > 256 * 1024) return;
    Object? raw;
    try {
      raw = jsonDecode(line);
    } catch (_) {
      return;
    }
    if (raw is! Map<String, dynamic>) return;
    final event = raw['event'];
    final id = raw['id'] is num ? (raw['id'] as num).toInt() : 0;

    switch (event) {
      case 'engine':
        final c = _pending.remove(id);
        if (c != null && !c.isCompleted) {
          c.complete(<String, Object?>{
            'name': raw['name'],
            'final_wait_ms': raw['final_wait_ms'],
            'denied': raw['denied'],
            'unavailable': raw['unavailable'],
          });
        }
      case 'status_reply':
        final c = _pending.remove(id);
        if (c != null && !c.isCompleted) {
          c.complete(raw['status']);
        }
      case 'delete_reply':
        final c = _pending.remove(id);
        if (c != null && !c.isCompleted) {
          c.complete(raw['ok'] == true);
        }
      case 'mic_mode_reply':
        final c = _pending.remove(id);
        if (c != null && !c.isCompleted) {
          c.complete(raw['result'] is String ? raw['result'] as String : 'unavailable');
        }
      case 'start_reply':
        final c = _pending.remove(id);
        final res = raw['result'] is String ? raw['result'] as String : 'unavailable';
        if (res != 'ok') {
          _recording = false;
          _stopped = false;
        }
        if (c != null && !c.isCompleted) {
          c.complete(res);
        }
      case 'status':
        if (raw['status'] is Map) {
          _emit('status', Map<String, Object?>.from(raw['status'] as Map));
        }
      case 'partial':
        if (_recording && raw['text'] is String) {
          _emit('partial', {'text': raw['text'] as String});
        }
      case 'timing':
        if (_recording) {
          _emit('timing', {
            'first_partial_ms': raw['first_partial_ms'],
            'final_ms': raw['final_ms'],
          });
        }
      case 'final':
        if (_recording && raw['text'] is String) {
          _recording = false;
          _stopped = false;
          _emit('final', {'text': raw['text'] as String});
        }
      case 'level':
        if (_recording && !_stopped && raw['value'] is num) {
          _emit('level', {'value': (raw['value'] as num).toDouble()});
        }
      case 'error':
        final code = raw['code'] is String ? raw['code'] as String : 'unavailable';
        _recording = false;
        _stopped = false;
        _emit('error', {'code': code});
      case 'log':
        if (raw['line'] is String) {
          _emit('log', {'line': raw['line'] as String});
        }
    }
  }

  Future<Object?> _request(Map<String, Object?> msg, Duration timeout) async {
    final p = await _ensureProcess();
    if (p == null || _disposed) return null;
    final id = _nextId++;
    final c = _pending[id] = Completer<Object?>();
    msg['id'] = id;
    _send(msg);
    try {
      return await c.future.timeout(timeout);
    } on TimeoutException {
      _pending.remove(id);
      return null;
    }
  }

  Future<String> _start(dynamic arguments) async {
    if (_disposed) return 'cancelled';
    _ensureObserving();
    final epoch = ++_runEpoch;
    _background = arguments is Map && arguments['background'] == true;
    try {
      if (!_background && !await isFocused()) return 'cancelled';
    } on PlatformException {
      // Allow tests without window_manager binding.
    } on MissingPluginException {
      // Allow tests without window_manager binding.
    }
    if (_disposed || epoch != _runEpoch) return 'cancelled';
    _recording = true;
    _stopped = false;
    final hotwords = arguments is Map && arguments['hotwords'] is List
        ? (arguments['hotwords'] as List)
              .whereType<String>()
              .map((w) => w.trim())
              .where((w) => w.isNotEmpty)
              .take(100)
              .toList()
        : const <String>[];
    final reply = await _request({
      'cmd': 'start',
      if (hotwords.isNotEmpty) 'hotwords': hotwords,
    }, startWait);
    if (_disposed || epoch != _runEpoch) {
      _send({'cmd': 'cancel'});
      _recording = false;
      _stopped = false;
      return 'cancelled';
    }
    final res = reply is String ? reply : 'unavailable';
    if (res != 'ok') {
      _recording = false;
      _stopped = false;
    }
    return res;
  }

  @override
  Future<T?> invokeMethod<T>(String method, [dynamic arguments]) async {
    switch (method) {
      case 'engine':
        if (arguments is Map && arguments['local_dir'] is String) {
          _localDir = arguments['local_dir'] as String;
        }
        final r = await _request({
          'cmd': 'engine',
          if (_localDir != null) 'local_dir': _localDir,
        }, replyWait);
        return r as T?;
      case 'status':
        final r = await _request({'cmd': 'status'}, replyWait);
        return r as T?;
      case 'download':
        final p = await _ensureProcess();
        if (p != null) _send({'cmd': 'download'});
        return null;
      case 'delete':
        await _request({'cmd': 'delete'}, replyWait);
        return null;
      case 'mic_mode':
        final r = await _request({'cmd': 'mic_mode'}, replyWait);
        return r as T?;
      case 'start':
        return await _start(arguments) as T;
      case 'stop':
        if (!_recording || _stopped) return null;
        _stopped = true;
        _send({'cmd': 'stop'});
        return null;
      case 'cancel':
        ++_runEpoch;
        _recording = false;
        _stopped = false;
        _send({'cmd': 'cancel'});
        return null;
    }
    return null;
  }
}
