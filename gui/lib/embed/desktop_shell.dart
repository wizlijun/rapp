// Platform-specific desktop shell ties for worker-backed sessions (spec §10.2).
import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';

import '../platform_caps.dart';
import '../system_open.dart';
import 'linux_clipboard.dart';
import 'session_worker.dart';

/// Platform ties needed by [LinuxSessionPort] and the main window: clipboard, file picker,
/// file drop channel, window hide/close, file reveal, graceful worker shutdown, and paths.
abstract class DesktopShell {
  /// Native channel for clipboard, file picker, file drop and (on Linux) detach; null when absent.
  MethodChannel? get channel;

  Future<LinuxCopy?> readClipboard();
  Future<bool> writeClipboard(LinuxCopy copy);
  Future<List<String>> chooseFiles();
  Future<void> hideWindow();
  Future<void> closeWindow();
  Future<bool> reveal(String path);

  /// Ask the worker to stop: close stdin, wait [grace], then kill. Returns the exit code.
  Future<int> stopWorker(Process p, {Duration grace = const Duration(seconds: 2)});

  /// Same graceful stop sequence for a [SessionWorker] wrapper.
  Future<int> stopSessionWorker(SessionWorker worker, {Duration grace = const Duration(seconds: 2)});

  Map<String, String> workerEnvironment(String locale);
  String join(String a, String b);

  static DesktopShell forCaps(PlatformCaps caps) =>
      caps.desktopChannel == 'rapp/windows' ? WindowsDesktopShell() : LinuxDesktopShell();
}

Future<int> _stopProcessGracefully(Process p, Duration grace) async {
  unawaited(p.stdin.close().catchError((Object _) {}));
  try {
    return await p.exitCode.timeout(grace);
  } on TimeoutException {
    p.kill(ProcessSignal.sigkill);
    return await p.exitCode;
  }
}

Future<int> _stopWorkerGracefully(SessionWorker worker, Duration grace) async {
  unawaited(worker.closeInput().catchError((Object _) {}));
  try {
    return await worker.exitCode.timeout(grace);
  } on TimeoutException {
    worker.kill(ProcessSignal.sigkill);
    return await worker.exitCode;
  }
}

class LinuxDesktopShell implements DesktopShell {
  LinuxDesktopShell({MethodChannel? channel}) : _channel = channel ?? const MethodChannel('rapp/linux');

  final MethodChannel _channel;

  @override
  MethodChannel get channel => _channel;

  @override
  Future<LinuxCopy?> readClipboard() async {
    try {
      return LinuxCopy.fromMap(await _channel.invokeMethod<Object?>('clipboard_read'));
    } on MissingPluginException {
      final text = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
      return text == null ? null : LinuxCopy('text', text: text, uti: 'public.utf8-plain-text');
    }
  }

  @override
  Future<bool> writeClipboard(LinuxCopy copy) async {
    if (copy.kind == 'text') {
      await Clipboard.setData(ClipboardData(text: copy.text!));
      return true;
    }
    if (copy.kind == 'files') {
      for (final path in copy.files) {
        if (!await File(path).exists()) return false;
      }
    }
    return await _channel.invokeMethod<bool>('clipboard_write', copy.toMap()) ?? false;
  }

  @override
  Future<List<String>> chooseFiles() async =>
      List<String>.from(await _channel.invokeMethod<List<Object?>>('choose_files') ?? []);

  @override
  Future<void> hideWindow() => _channel.invokeMethod<void>('hide_window');

  @override
  Future<void> closeWindow() => _channel.invokeMethod<void>('close_window');

  @override
  Future<bool> reveal(String path) => openWithSystem(path, OpenKind.folder);

  @override
  Future<int> stopWorker(Process p, {Duration grace = const Duration(seconds: 2)}) =>
      _stopProcessGracefully(p, grace);

  @override
  Future<int> stopSessionWorker(SessionWorker worker, {Duration grace = const Duration(seconds: 2)}) =>
      _stopWorkerGracefully(worker, grace);

  @override
  Map<String, String> workerEnvironment(String locale) => locale.isEmpty ? const {} : {'LANGUAGE': locale};

  @override
  String join(String a, String b) => a.endsWith('/') ? '$a$b' : '$a/$b';
}

class WindowsDesktopShell implements DesktopShell {
  WindowsDesktopShell({MethodChannel? channel}) : _channel = channel ?? const MethodChannel('rapp/windows');

  final MethodChannel _channel;

  @override
  MethodChannel get channel => _channel;

  @override
  Future<LinuxCopy?> readClipboard() async {
    try {
      return LinuxCopy.fromMap(await _channel.invokeMethod<Object?>('clipboard_read'));
    } on MissingPluginException {
      final text = (await Clipboard.getData(Clipboard.kTextPlain))?.text;
      return text == null ? null : LinuxCopy('text', text: text, uti: 'public.utf8-plain-text');
    }
  }

  @override
  Future<bool> writeClipboard(LinuxCopy copy) async {
    if (copy.kind == 'files') {
      for (final path in copy.files) {
        if (!await File(path).exists()) return false;
      }
    }
    try {
      return await _channel.invokeMethod<bool>('clipboard_write', copy.toMap()) ?? false;
    } on MissingPluginException {
      if (copy.kind == 'text') {
        await Clipboard.setData(ClipboardData(text: copy.text!));
        return true;
      }
      return false;
    }
  }

  @override
  Future<List<String>> chooseFiles() async =>
      List<String>.from(await _channel.invokeMethod<List<Object?>>('choose_files') ?? []);

  @override
  Future<void> hideWindow() => _channel.invokeMethod<void>('hide_window');

  @override
  Future<void> closeWindow() => _channel.invokeMethod<void>('close_window');

  @override
  Future<bool> reveal(String path) => openWithSystem(path, OpenKind.folder);

  @override
  Future<int> stopWorker(Process p, {Duration grace = const Duration(seconds: 2)}) =>
      _stopProcessGracefully(p, grace);

  @override
  Future<int> stopSessionWorker(SessionWorker worker, {Duration grace = const Duration(seconds: 2)}) =>
      _stopWorkerGracefully(worker, grace);

  @override
  Map<String, String> workerEnvironment(String locale) => const {};

  @override
  String join(String a, String b) => (a.endsWith('\\') || a.endsWith('/')) ? '$a$b' : '$a\\$b';
}
