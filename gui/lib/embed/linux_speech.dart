// Local-only speech transport. The GUI owns the worker and accepts only the current run's events.
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui';

import 'package:crypto/crypto.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:window_manager/window_manager.dart';

import '../paths.dart';

const linuxSpeechModelBytes = 147951465;
const linuxSpeechModelSha256 =
    '60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe';

/// Match the Apple clients: Chinese anywhere in the preferred list wins.
/// GTK may expose only one locale, so also read GNU's colon-separated LANGUAGE
/// list. Whisper accepts the language code, without region, encoding or modifier.
String linuxSpeechLanguage(List<Locale> locales, {String? languageList}) {
  final preferred = [
    for (final id in (languageList ?? '').split(':'))
      if (id.trim().isNotEmpty)
        id.trim().split(RegExp(r'[-_.@]')).first.toLowerCase(),
  ];
  final codes = preferred.isNotEmpty
      ? preferred
      : locales.map((locale) => locale.languageCode.toLowerCase()).toList();
  if (codes.contains('zh')) return 'zh';
  final first = codes.isEmpty ? 'en' : codes.first;
  return first == 'c' || first == 'posix' ? 'en' : first;
}

/// Default location of the Whisper model cache (spec §10.5).
String defaultSpeechModelPath(Map<String, String> env, String os) {
  if (os == 'windows') {
    final base = (env['LOCALAPPDATA']?.isNotEmpty ?? false)
        ? env['LOCALAPPDATA']!
        : ((env['USERPROFILE']?.isNotEmpty ?? false) ? '${env['USERPROFILE']!}\\AppData\\Local' : '.');
    return '$base\\rapp\\speech\\ggml-base.bin';
  }
  final cache = (env['XDG_CACHE_HOME']?.isNotEmpty ?? false)
      ? env['XDG_CACHE_HOME']!
      : '${env['HOME']}/.cache';
  return '$cache/rapp/speech/ggml-base.bin';
}

/// Whether a zone name or a /zoneinfo/ file is mainland China's (as RappSession's `onChinaTime`).
bool chinaZone(String zone) => const [
  'Asia/Shanghai', 'Asia/Urumqi', 'Asia/Chongqing', 'Asia/Chungking', 'Asia/Harbin', 'Asia/Kashgar', 'PRC', //
].any((z) => zone == z || zone == ':$z' || zone.endsWith('/zoneinfo/$z'));

/// Whether this computer is on mainland China's time. The zone's short name does not tell: Taipei's is CST too.
bool onChinaTime() {
  if (Platform.isWindows) return const {'China Standard Time', '中国标准时间'}.contains(DateTime.now().timeZoneName);
  final tz = Platform.environment['TZ'] ?? '';
  if (tz.isNotEmpty) return chinaZone(tz);
  try {
    return chinaZone(File('/etc/localtime').resolveSymbolicLinksSync());
  } on FileSystemException {
    return false;
  }
}

/// A verified model in the user's cache, separate from the rApp data directory.
class LinuxSpeechModel {
  LinuxSpeechModel({
    File? file,
    Uri? source,
    this.bytes = linuxSpeechModelBytes,
    this.digest = linuxSpeechModelSha256,
    HttpClient Function()? client,
    bool? cn,
  }) : cn = cn ?? onChinaTime(),
       file = file ?? File(defaultSpeechModelPath(Platform.environment, Platform.operatingSystem)),
       source =
           source ??
           // Our site redirects to whisper.cpp's own copy or to one that is fast here (website/resources.mjs).
           Uri.parse('https://rapphub.com/dl/whisper-ggml-base.bin'),
       _client = client ?? HttpClient.new;

  final File file;
  final Uri source;

  /// On mainland China's time our site starts with the copies there, even when a proxy makes us look abroad.
  final bool cn;
  final int bytes;
  final String digest;
  final HttpClient Function() _client;
  Future<void>? _download;
  HttpClient? _activeClient;
  bool _valid = false, _failed = false, _disposed = false;
  int received = 0;
  // Failed tries so far: the next one starts from another source.
  int _attempt = 0;

  /// 「语音识别」 follows the model: called when a download starts, moves (at most 4 times a second) and ends.
  void Function()? onChange;
  DateTime _sentAt = DateTime.fromMillisecondsSinceEpoch(0);
  // Why the last download failed (`network` / `check`), for 「语音识别」; cleared when another starts.
  String? _failure;

  /// The `rapp/speech` `status` map (voice engine status design 2026-12-01). A file of the right size counts as
  /// ready here; a press still checks its hash before using it.
  Future<Map<String, Object?>> status() async {
    final m = <String, Object?>{'engine': 'whisper', 'size': bytes};
    if (_download != null) {
      m.addAll({'model': 'downloading', 'received': received, 'total': bytes});
    } else if (_valid || (await file.exists() && await file.length() == bytes)) {
      m['model'] = 'ready';
    } else if (_failure != null) {
      m.addAll({'model': 'failed', 'error': _failure});
    } else {
      m['model'] = 'missing';
    }
    return m;
  }

  /// 下载 / 重试: starts the download now unless one runs or the model is there.
  Future<void> download() async {
    if (_disposed || _download != null || _valid) return;
    if (await _matches(file)) {
      _valid = true;
      onChange?.call();
      return;
    }
    if (_download != null) return;
    _failed = false;
    _download = _fetch().whenComplete(() {
      _download = null;
      onChange?.call();
    });
    onChange?.call();
  }

  Future<bool> _matches(File candidate) async =>
      await candidate.exists() &&
      await candidate.length() == bytes &&
      (await sha256.bind(candidate.openRead()).first).toString() == digest;

  Future<String> readiness() async {
    if (_disposed) return 'cancelled';
    if (_valid && await file.exists()) return 'ok';
    if (_download != null) return 'preparing';
    if (await _matches(file)) {
      _valid = true;
      return 'ok';
    }
    if (_disposed) return 'cancelled';
    if (_failed) {
      _failed = false;
      return 'unavailable';
    }
    _download = _fetch().whenComplete(() {
      _download = null;
      onChange?.call();
    });
    onChange?.call();
    return 'preparing';
  }

  /// Exposed for setup/tests that need to wait for a requested download, without opening a microphone.
  Future<void> get pending => _download ?? Future<void>.value();

  Future<void> _fetch() async {
    final client = _activeClient = _client();
    client.connectionTimeout = const Duration(seconds: 20);
    // A private staging directory prevents multiple app instances sharing a partial file.
    Directory? stage;
    IOSink? sink;
    try {
      await file.parent.create(recursive: true);
      stage = await file.parent.createTemp('.download-');
      final part = File('${stage.path}/model');
      final request = await client.getUrl(
        cn || _attempt > 0
            ? source.replace(queryParameters: {if (cn) 'cn': '1', if (_attempt > 0) 'n': '${_attempt % 1000}'})
            : source,
      );
      final response = await request.close().timeout(
        const Duration(seconds: 30),
      );
      if (response.statusCode != 200) {
        throw const HttpException('Model download failed');
      }
      sink = part.openWrite();
      unawaited(sink.done.catchError((Object _) {}));
      received = 0;
      _failure = null;
      await for (final chunk in response.timeout(const Duration(seconds: 30))) {
        received += chunk.length;
        if (_disposed || received > bytes) {
          throw const HttpException('Invalid model download');
        }
        sink.add(chunk);
        final now = DateTime.now();
        if (now.difference(_sentAt) >= const Duration(milliseconds: 250)) {
          _sentAt = now;
          onChange?.call();
        }
      }
      await sink.close();
      sink = null;
      final matches = await _matches(part);
      if (_disposed || !matches) {
        _failure = 'check';
        throw const HttpException('Model checksum mismatch');
      }
      await part.rename(file.path);
      _valid = true;
    } catch (e) {
      if (!_disposed) {
        _failed = true;
        _attempt++;
        _failure ??= e is FileSystemException ? 'disk' : 'network';
      }
    } finally {
      try {
        await sink?.close();
      } catch (_) {
        // The write error was already reported as a failed preparation.
      }
      client.close(force: true);
      if (identical(_activeClient, client)) _activeClient = null;
      try {
        if (stage != null && await stage.exists()) {
          await stage.delete(recursive: true);
        }
      } on FileSystemException {
        // A removed or unavailable cache must not crash an exiting GUI.
      }
    }
  }

  void dispose() {
    _disposed = true;
    _activeClient?.close(force: true);
  }
}

/// Adapts a local worker to the existing native speech channel's contract.
class LinuxSpeechChannel extends MethodChannel
    with WidgetsBindingObserver, WindowListener {
  /// Long recordings may need the full recognition budget after capture stops.
  static const finalResultWait = Duration(minutes: 5);

  LinuxSpeechChannel({
    String? executable,
    LinuxSpeechModel? model,
    String Function()? language,
    Future<bool> Function()? isFocused,
    Future<Process> Function(String, List<String>)? spawn,
    this.startWait = const Duration(seconds: 30),
    this.finishWait = finalResultWait,
  }) : executable =
           executable ??
           findBinary(
             'rapp-speech',
             binDir(Platform.environment, Platform.resolvedExecutable),
             Platform.operatingSystem,
           ) ??
           '${binDir(Platform.environment, Platform.resolvedExecutable)}${Platform.pathSeparator}rapp-speech${Platform.operatingSystem == 'windows' ? '.exe' : ''}',
       model = model ?? LinuxSpeechModel(),
       language =
           language ??
           (() => linuxSpeechLanguage(
             PlatformDispatcher.instance.locales,
             languageList: Platform.environment['LANGUAGE'],
           )),
       isFocused = isFocused ?? (() => windowManager.isFocused()),
       _spawn = spawn ?? ((exe, args) => Process.start(exe, args)),
       super('rapp/linux-speech');

  final String executable;
  final LinuxSpeechModel model;
  final String Function() language;
  final Future<bool> Function() isFocused;
  final Future<Process> Function(String, List<String>) _spawn;
  final Duration startWait, finishWait;
  Future<dynamic> Function(MethodCall)? _handler;
  Process? _process;
  Completer<String>? _ready;
  Timer? _finishTimer;
  int _epoch = 0;
  bool _disposed = false, _final = false;

  /// Asked for by another program (`rapp voice`, rapp-voice spec §5): the window need not be in front, nor stay so.
  bool _background = false;
  bool _observing = false;
  Stopwatch? _clock;
  int? _firstPartialMs, _stoppedMs;

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.resumed) _interrupt();
  }

  @override
  void onWindowBlur() => _interrupt();

  void _interrupt() {
    if (_process == null && _ready == null) return;
    if (_background) return;
    unawaited(_cancel());
    _event(_epoch, 'error', {'code': 'interrupted'});
  }

  @override
  void setMethodCallHandler(Future<dynamic> Function(MethodCall)? handler) {
    _handler = handler;
    model.onChange = handler == null ? null : _statusChanged;
    if (handler == null) {
      _disposed = true;
      if (_observing) {
        WidgetsBinding.instance.removeObserver(this);
        windowManager.removeListener(this);
      }
      model.dispose();
      unawaited(_cancel());
    }
  }

  void _event(int epoch, String name, Map<String, Object?> args) {
    // A ready completion must reach VoiceInput.start before the following event.
    Timer.run(() {
      if (!_disposed && epoch == _epoch) {
        unawaited(_handler?.call(MethodCall(name, args)));
      }
    });
  }

  void _line(int epoch, String line) {
    if (_disposed || epoch != _epoch) return;
    try {
      if (line.length > 256 * 1024) throw const FormatException();
      final data = jsonDecode(line) as Map<String, dynamic>;
      switch (data['event']) {
        case 'ready':
          if (!(_ready?.isCompleted ?? true)) _ready!.complete('ok');
        case 'partial':
        case 'final':
          if (data['text'] is! String) throw const FormatException();
          if (_final) return;
          if (data['event'] == 'final') {
            _final = true;
            _finishTimer?.cancel();
            _event(epoch, 'timing', {
              'first_partial_ms': _firstPartialMs,
              'final_ms': _stoppedMs == null
                  ? null
                  : _clock!.elapsedMilliseconds - _stoppedMs!,
            });
            _clock?.stop();
          } else if ((data['text'] as String).isNotEmpty) {
            _firstPartialMs ??= _clock?.elapsedMilliseconds;
          }
          _event(epoch, data['event'] as String, {
            'text': data['text'] as String,
          });
        case 'level':
          if (data['value'] is num) {
            _event(epoch, 'level', {'value': data['value']});
          }
        case 'error':
          if (!(_ready?.isCompleted ?? true)) _ready!.complete('unavailable');
          _event(epoch, 'error', {'code': data['code'] ?? 'unavailable'});
      }
    } catch (_) {
      _event(epoch, 'error', {'code': 'unavailable'});
      _process?.kill();
    }
  }

  Future<String> _start(dynamic arguments) async {
    if (_disposed || _process != null || _ready != null) return 'unavailable';
    // Include model checks and process startup, just as native start does on macOS.
    _clock = Stopwatch()..start();
    _firstPartialMs = _stoppedMs = null;
    if (!_observing) {
      WidgetsBinding.instance.addObserver(this);
      windowManager.addListener(this);
      _observing = true;
    }
    final epoch = ++_epoch;
    final ready = _ready = Completer<String>();
    _background = arguments is Map && arguments['background'] == true;
    try {
      // A delayed hold timer can fire after the main window has lost focus.
      if (!_background && !await isFocused()) return 'cancelled';
      if (epoch != _epoch || _disposed) return 'cancelled';
      final status = await model.readiness();
      if (epoch != _epoch || _disposed) return 'cancelled';
      if (status != 'ok') return status;
      final process = await _spawn(executable, const []);
      if (epoch != _epoch || _disposed) {
        process.kill();
        return 'cancelled';
      }
      _process = process;
      _final = false;
      final outputDone = Completer<void>();
      process.stdout
          .transform(utf8.decoder)
          .transform(const LineSplitter())
          .listen(
            (line) => _line(epoch, line),
            onError: (Object _) {
              _event(epoch, 'error', {'code': 'unavailable'});
              process.kill();
            },
            onDone: () => outputDone.complete(),
          );
      unawaited(process.stderr.drain<void>());
      unawaited(process.stdin.done.catchError((Object _) {}));
      unawaited(
        process.exitCode.then((_) async {
          await outputDone.future;
          if (epoch != _epoch) return;
          _process = null;
          _finishTimer?.cancel();
          if (!ready.isCompleted) ready.complete('unavailable');
          if (!_final) _event(epoch, 'error', {'code': 'unavailable'});
        }),
      );
      process.stdin.writeln(
        jsonEncode({
          'model': model.file.path,
          'language': language(),
          // Bound the startup line and take a fresh snapshot for every recording.
          if (arguments is Map && arguments['hotwords'] is List)
            'hotwords': (arguments['hotwords'] as List)
                .whereType<String>()
                .map((w) => w.trim())
                .where(
                  (w) =>
                      w.isNotEmpty && !w.contains(RegExp(r'[\x00-\x1f\x7f]')),
                )
                .take(100)
                .map((w) => String.fromCharCodes(w.runes.take(64)))
                .toList(),
        }),
      );
      return await ready.future.timeout(
        startWait,
        onTimeout: () {
          process.kill();
          return 'unavailable';
        },
      );
    } on ProcessException {
      return 'unavailable';
    } on FileSystemException {
      return 'unavailable';
    } on PlatformException {
      return 'unavailable';
    } on MissingPluginException {
      return 'unavailable';
    } finally {
      if (identical(_ready, ready)) _ready = null;
    }
  }

  Future<void> _cancel() async {
    ++_epoch;
    _clock?.stop();
    _finishTimer?.cancel();
    final ready = _ready;
    _ready = null;
    if (ready != null && !ready.isCompleted) ready.complete('cancelled');
    final process = _process;
    _process = null;
    if (process != null) {
      // The recorder has a parent-death signal; no microphone process survives.
      process.kill();
      try {
        await process.exitCode.timeout(const Duration(seconds: 2));
      } on TimeoutException {
        process.kill(ProcessSignal.sigkill);
      }
    }
  }

  void _statusChanged() {
    unawaited(model.status().then((m) {
      if (!_disposed) unawaited(_handler?.call(MethodCall('status', m)));
    }));
  }

  @override
  Future<T?> invokeMethod<T>(String method, [dynamic arguments]) async {
    switch (method) {
      case 'status':
        return await model.status() as T;
      case 'download':
        await model.download();
        return null;
      case 'start':
        return await _start(arguments) as T;
      case 'stop':
        if (_process == null || _final || _stoppedMs != null) return null;
        _stoppedMs = _clock?.elapsedMilliseconds;
        final epoch = _epoch;
        _process?.stdin.writeln('{"cmd":"stop"}');
        _finishTimer?.cancel();
        _finishTimer = Timer(finishWait, () {
          _event(epoch, 'error', {'code': 'unavailable'});
          _process?.kill();
        });
      case 'cancel':
        await _cancel();
    }
    return null;
  }
}
