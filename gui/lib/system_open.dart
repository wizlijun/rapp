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

/// Runs it. False when the command could not start or exited non-zero.
Future<bool> openWithSystem(
  String target,
  OpenKind kind, {
  String? os,
  Future<ProcessResult> Function(String, List<String>)? runProcess,
  Future<Process> Function(String, List<String>, {ProcessStartMode mode})? startProcess,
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
  final cmd = systemOpenCommand(target, kind, effectiveOs);
  if (cmd == null) return false;
  try {
    if (effectiveOs == 'windows') {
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
