// Open a file, folder or URL with the platform's own program (spec §10.1).
import 'dart:io';

import 'mobile_channel.dart';
import 'platform_caps.dart';
import 'service_control.dart' show ShellCommand;

enum OpenKind { folder, file, url }

/// The command that opens [target]; null on iOS / Android (the caller goes through [mobileChannel]).
ShellCommand? systemOpenCommand(String target, OpenKind kind, String os) => switch (os) {
      'ios' || 'android' => null,
      'macos' => ShellCommand('open', [target]),
      'windows' => switch (kind) {
          OpenKind.folder => ShellCommand('explorer.exe', [target], check: false),
          OpenKind.file || OpenKind.url => ShellCommand('rundll32.exe', ['url.dll,FileProtocolHandler', target]),
        },
      _ => ShellCommand('xdg-open', [target]),
    };

typedef RunProcess = Future<ProcessResult> Function(String, List<String>);
typedef StartProcess = Future<Process> Function(String, List<String>, {ProcessStartMode mode});

/// Runs it. False when the command could not start or exited non-zero.
Future<bool> openWithSystem(
  String target,
  OpenKind kind, {
  String? os,
  RunProcess? runProcess,
  StartProcess? startProcess,
}) async {
  if (kind == OpenKind.url ? caps.systemLinks : caps.systemOpen) {
    try {
      if (kind == OpenKind.url) {
        await mobileChannel.openUrl(target);
      } else {
        await mobileChannel.share(target);
      }
      return true;
    } catch (_) {
      return false;
    }
  }
  final effectiveOs = os ?? Platform.operatingSystem;
  return _run(systemOpenCommand(target, kind, effectiveOs), effectiveOs, runProcess, startProcess);
}

/// Opens the file [path] in the platform's text editor (TextEdit on macOS, Notepad on Windows), whatever its name.
/// False when that could not start or the OS has no fixed editor.
Future<bool> openInTextEditor(String path, {String os = 'macos', RunProcess? runProcess, StartProcess? startProcess}) {
  final cmd = switch (os) {
    'macos' => ShellCommand('open', ['-t', path]),
    'windows' => ShellCommand('notepad.exe', [path]),
    _ => null,
  };
  return _run(cmd, os, runProcess, startProcess);
}

/// Opens [url] in this device's browser; without one nothing happens.
Future<void> openUrl(String url) => openWithSystem(url, OpenKind.url);

/// Shows the file [path] in the file manager, without opening it: selected in its folder, on Linux just its folder.
/// False when that could not start, and on iOS / Android, which have none.
Future<bool> revealInFolder(String path, {String? os, RunProcess? runProcess, StartProcess? startProcess}) {
  final effectiveOs = os ?? Platform.operatingSystem;
  final cmd = switch (effectiveOs) {
    'ios' || 'android' => null,
    'macos' => ShellCommand('open', ['-R', path]),
    // The path is always in quotes, else a comma in it ends it. Process quotes an argument as it sees fit, but leaves a
    // program with quotes in it as it is: this is the whole command line. No name on Windows has a quote in it.
    'windows' => ShellCommand('explorer.exe /select,"$path"', const [], check: false),
    _ => systemOpenCommand(File(path).parent.path, OpenKind.folder, effectiveOs),
  };
  return _run(cmd, effectiveOs, runProcess, startProcess);
}

Future<bool> _run(ShellCommand? cmd, String os, RunProcess? runProcess, StartProcess? startProcess) async {
  if (cmd == null) return false;
  try {
    if (os == 'windows') {
      // explorer.exe exits 1 on success and rundll32 launches asynchronously:
      // starting the process without throwing counts as success on Windows.
      final starter =
          startProcess ?? (exe, args, {mode = ProcessStartMode.normal}) => Process.start(exe, args, mode: mode);
      await starter(cmd.exe, cmd.args, mode: ProcessStartMode.detached);
      return true;
    }
    final runner = runProcess ?? Process.run;
    final res = await runner(cmd.exe, cmd.args);
    return !cmd.check || res.exitCode == 0;
  } catch (_) {
    return false;
  }
}
