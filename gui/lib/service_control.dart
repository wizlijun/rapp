// Start/stop/restart rapp-service with the platform's own tools (§4).
// Command construction and the plist are pure; only [ServiceController] runs anything.
import 'dart:io';

import 'l10n/root/root_now.dart';
import 'paths.dart';
import 'system_open.dart';

enum ServiceAction { start, stop, restart }

const serviceLabel = 'com.rapp.service';

final _winVersionDirRe = RegExp(r'^app-[0-9]+(\.[0-9]+){0,3}$');

/// Resolves `rapp-svc.exe` for Windows service control.
///
/// When [serviceExe] lives inside `<install>\app-<ver>\rapp-service.exe` and
/// `<install>\current` points to a valid installed version whose `rapp-svc.exe`
/// exists on disk, prefer that current version so an older still-open GUI does
/// not launch a stale supervisor and downgrade the installation. Otherwise fall
/// back to the sibling `rapp-svc.exe` beside [serviceExe].
String _windowsSvcExe(String serviceExe) {
  final idx = serviceExe.lastIndexOf(RegExp(r'[\\/]'));
  if (idx < 0) return 'rapp-svc.exe';
  final sep = serviceExe[idx];
  final verDir = serviceExe.substring(0, idx);
  final parentIdx = verDir.lastIndexOf(RegExp(r'[\\/]'));
  if (parentIdx > 0) {
    final verLeaf = verDir.substring(parentIdx + 1);
    if (_winVersionDirRe.hasMatch(verLeaf)) {
      final installDir = verDir.substring(0, parentIdx);
      final currentFile = File('$installDir${sep}current');
      try {
        if (currentFile.existsSync()) {
          final cur = currentFile.readAsStringSync().trim();
          if (_winVersionDirRe.hasMatch(cur)) {
            final candidate = '$installDir$sep$cur${sep}rapp-svc.exe';
            if (File(candidate).existsSync()) return candidate;
          }
        }
      } on FileSystemException {
        // Fall back to the sibling supervisor beside serviceExe.
      }
    }
  }
  return '$verDir${sep}rapp-svc.exe';
}

class ShellCommand {
  const ShellCommand(this.exe, this.args, {this.detached = false, this.check = true, this.retries = 1, this.okIf});
  final String exe;
  final List<String> args;

  /// Launch and forget (Windows service start) instead of waiting for exit.
  final bool detached;

  /// Ignore the exit code (bootout of an agent that is not loaded exits 3).
  final bool check;

  /// Run again with a 1 s pause after a nonzero exit (launchd teardown race).
  final int retries;

  /// After a nonzero exit, this command exiting 0 means the goal is met anyway
  /// (bootstrap of an agent launchd already loaded).
  final ShellCommand? okIf;

  @override
  String toString() => [exe, ...args].join(' ');
}

String launchAgentPlistPath(String home) => '$home/Library/LaunchAgents/$serviceLabel.plist';

/// macOS system mode: the pkg installs the agent for every user here (root-owned).
const systemAgentPlist = '/Library/LaunchAgents/$serviceLabel.plist';

/// The system service is installed (macOS): start only loads the agent, the GUI writes no plist.
bool systemInstalled(bool Function(String path) exists) => exists(systemAgentPlist);

String linuxServiceUnitPath(Map<String, String> env) {
  final config = env['XDG_CONFIG_HOME'];
  return '${config == null || config.isEmpty ? '${env['HOME']}/.config' : config}/systemd/user/rapp-service.service';
}

// systemd has its own quoting and %-specifier expansion, independent of a shell.
String _unitQuote(String s) =>
    '"${s.replaceAll('\\', r'\\').replaceAll('"', r'\"').replaceAll('%', '%%').replaceAll('\n', r'\n').replaceAll('\r', r'\r')}"';

/// Both installed and portable bundles use the executable the GUI is running beside.
/// Do not bake the resolved data root into the unit: a restart must reread data-root.
String linuxServiceUnit(String serviceExe, Map<String, String> env) {
  // StartLimitIntervalSec=0: systemd stops bringing a service back after 5 starts in 10 s; launchd's KeepAlive never
  // gives up, and neither does this (one that is already running exits 0, which on-failure leaves alone).
  final b = StringBuffer('[Unit]\nDescription=rApp data and connection service\nStartLimitIntervalSec=0\n\n'
      '[Service]\nType=simple\n')
    // ':' disables $ expansion. env execs the binary without a shell, allowing
    // characters systemd rejects in the executable field (e.g. quoted paths).
    ..writeln('ExecStart=:/usr/bin/env -- ${_unitQuote(serviceExe)}')
    ..writeln('Restart=on-failure\nRestartSec=2\nUMask=0077');
  for (final key in ['RAPP_HOME', 'RAPP_BIN_DIR', 'RAPP_LOG_DIR', 'XDG_CONFIG_HOME', 'XDG_STATE_HOME']) {
    // Empty assignments also clear stale values inherited by the user manager.
    b.writeln('Environment=${_unitQuote('$key=${env[key] ?? ''}')}');
  }
  b.writeln('\n[Install]\nWantedBy=default.target');
  return b.toString();
}

List<ShellCommand> serviceCommands(
  ServiceAction action, {
  required String os,
  required int uid,
  required String home,
  required String serviceExe,
  bool system = false,
}) {
  switch (os) {
    case 'macos' when system && action == ServiceAction.start:
      // 系统服务装好了：plist 归安装包管，只加载；已经加载过的也算启动了。
      return [
        ShellCommand('launchctl', ['bootstrap', 'gui/$uid', systemAgentPlist],
            retries: 5, okIf: ShellCommand('launchctl', ['print', 'gui/$uid/$serviceLabel'])),
      ];
    case 'macos':
      // bootstrap right after bootout fails with "Bootstrap failed: 5: Input/output error"
      // while launchd is still tearing the old agent down (same race the pkg postinstall hit).
      // 先 bootout 清掉可能残留的旧注册（没加载时 exit 3，不算失败），再 bootstrap；
      // launchd 拆卸慢时 bootstrap 会报 5，隔 1 秒重试最多 5 次。
      return switch (action) {
        ServiceAction.start => [
          ShellCommand('launchctl', ['bootout', 'gui/$uid/$serviceLabel'], check: false),
          ShellCommand('launchctl', ['bootstrap', 'gui/$uid', launchAgentPlistPath(home)], retries: 5),
        ],
        ServiceAction.stop => [ShellCommand('launchctl', ['bootout', 'gui/$uid/$serviceLabel'])],
        ServiceAction.restart => [ShellCommand('launchctl', ['kickstart', '-k', 'gui/$uid/$serviceLabel'])],
      };
    case 'windows':
      final svcExe = _windowsSvcExe(serviceExe);
      return switch (action) {
        ServiceAction.start => [ShellCommand(svcExe, const ['ctl', 'start'])],
        ServiceAction.stop => [ShellCommand(svcExe, const ['ctl', 'stop'])],
        ServiceAction.restart => [ShellCommand(svcExe, const ['ctl', 'restart'])],
      };
    default:
      return [
        ShellCommand('systemctl', [
          '--user',
          if (action == ServiceAction.start) ...['enable', '--now'] else action.name,
          'rapp-service.service',
        ]),
      ];
  }
}

String _xml(String s) =>
    s.replaceAll('&', '&amp;').replaceAll('<', '&lt;').replaceAll('>', '&gt;').replaceAll('"', '&quot;');

/// Creates [path] if needed and makes it owner-only (observability spec §3: logs are 0700).
/// On Windows, private ACLs are set by `rapp-service` (§13.2), so Dart runs no process.
String ensurePrivateDir(
  String path, {
  String? os,
  ProcessResult Function(String, List<String>)? runSync,
}) {
  Directory(path).createSync(recursive: true);
  if ((os ?? Platform.operatingSystem) != 'windows') {
    (runSync ?? Process.runSync)('chmod', ['700', path]);
  }
  return path;
}

ShellCommand openFolderCommand(String dir, String os) =>
    systemOpenCommand(dir, OpenKind.folder, os) ?? ShellCommand('xdg-open', [dir]);

/// LaunchAgent that keeps [serviceExe] running for the logged-in user; with [logPath],
/// launchd sends the service's stdout and stderr there.
String launchAgentPlist(String serviceExe, {Map<String, String> environment = const {}, String? logPath}) {
  final b = StringBuffer()
    ..writeln('<?xml version="1.0" encoding="UTF-8"?>')
    ..writeln(
      '<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">',
    )
    ..writeln('<plist version="1.0">')
    ..writeln('<dict>')
    ..writeln('\t<key>Label</key>')
    ..writeln('\t<string>$serviceLabel</string>')
    ..writeln('\t<key>ProgramArguments</key>')
    ..writeln('\t<array>')
    ..writeln('\t\t<string>${_xml(serviceExe)}</string>')
    ..writeln('\t</array>');
  if (environment.isNotEmpty) {
    b
      ..writeln('\t<key>EnvironmentVariables</key>')
      ..writeln('\t<dict>');
    for (final e in environment.entries) {
      b
        ..writeln('\t\t<key>${_xml(e.key)}</key>')
        ..writeln('\t\t<string>${_xml(e.value)}</string>');
    }
    b.writeln('\t</dict>');
  }
  if (logPath != null) {
    for (final k in ['StandardOutPath', 'StandardErrorPath']) {
      b
        ..writeln('\t<key>$k</key>')
        ..writeln('\t<string>${_xml(logPath)}</string>');
    }
  }
  b
    ..writeln('\t<key>RunAtLoad</key>')
    ..writeln('\t<true/>')
    ..writeln('\t<key>KeepAlive</key>')
    ..writeln('\t<true/>')
    ..writeln('</dict>')
    ..writeln('</plist>');
  return b.toString();
}

/// Runs the commands for real. Used only by the 启动/停止/重启 buttons.
class ServiceController {
  ServiceController({
    required this.serviceExe,
    required this.env,
    String? os,
    Future<ProcessResult> Function(String, List<String>)? runProcess,
    Future<void> Function(String, List<String>)? startDetached,
    this.supervisorStartDelay = const Duration(milliseconds: 500),
    bool Function(String path)? exists,
  }) : os = os ?? Platform.operatingSystem,
       exists = exists ?? ((p) => File(p).existsSync()),
       runProcess = runProcess ?? Process.run,
       startDetached = startDetached ??
           ((exe, args) => Process.start(exe, args, mode: ProcessStartMode.detached).then((_) {}));
  final String serviceExe;
  final Map<String, String> env;
  final String os;
  final Future<ProcessResult> Function(String, List<String>) runProcess;
  final Future<void> Function(String, List<String>) startDetached;
  final Duration supervisorStartDelay;
  final bool Function(String path) exists;

  /// Linux, the GUI opening: the first time (no unit written yet) starts the service, as the Mac package does when it
  /// installs. Afterwards the owner's 启动 / 停止 in 本机 decides, and a stopped service stays stopped. Null when there
  /// was nothing to do or it started, else the error [run] gives.
  Future<String?> firstStart() async {
    if (os != 'linux' || File(linuxServiceUnitPath(env)).existsSync()) return null;
    return run(ServiceAction.start);
  }

  /// Returns null on success, else a short error text.
  Future<String?> run(ServiceAction action) async {
    final home = env['HOME'] ?? env['USERPROFILE'] ?? '';
    var uid = 0;
    final system = os == 'macos' && systemInstalled(exists);
    try {
      if (os == 'macos') {
        uid = int.tryParse((await runProcess('id', ['-u'])).stdout.toString().trim()) ?? 0;
        if (action == ServiceAction.start && !system) _writePlist(home);
      }
      final commands = <ShellCommand>[];
      if (os == 'linux' && action != ServiceAction.stop) {
        final unit = File(linuxServiceUnitPath(env));
        final content = linuxServiceUnit(serviceExe, env);
        if (!unit.existsSync() || unit.readAsStringSync() != content) {
          unit.parent.createSync(recursive: true);
          final tmp = File('${unit.path}.tmp');
          tmp.writeAsStringSync(content, flush: true);
          tmp.renameSync(unit.path);
        }
        commands.add(const ShellCommand('systemctl', ['--user', 'daemon-reload']));
      }
      commands.addAll(serviceCommands(action, os: os, uid: uid, home: home, serviceExe: serviceExe, system: system));
      for (final c in commands) {
        try {
          if (c.detached) {
            await startDetached(c.exe, c.args);
            continue;
          }
          var r = await runProcess(c.exe, c.args);
          if (os == 'windows' && action == ServiceAction.start && r.exitCode == 2) {
            await startDetached(c.exe, const ['user']);
            await Future<void>.delayed(supervisorStartDelay);
            r = await runProcess(c.exe, c.args);
          }
          Future<bool> met() async {
            final ok = c.okIf;
            return ok != null && (await runProcess(ok.exe, ok.args)).exitCode == 0;
          }

          var done = r.exitCode == 0 || await met();
          for (var n = 1; !done && n < c.retries; n++) {
            await Future<void>.delayed(const Duration(seconds: 1));
            r = await runProcess(c.exe, c.args);
            done = r.exitCode == 0 || await met();
          }
          if (!done && c.check) {
            final msg = '${r.stderr}'.trim();
            return '$c → exit ${r.exitCode}${msg.isEmpty ? '' : ': $msg'}';
          }
        } on ProcessException catch (e) {
          return '$c: ${e.message}';
        }
      }
      return null;
    } on FileSystemException catch (e) {
      return rootNow.serviceControlConfigFailed(e.osError?.message ?? e.message);
    } on ProcessException catch (e) {
      return rootNow.serviceControlCommandFailed(e.message);
    }
  }

  /// The GUI owns the plist (§4); rewrite it when the bundle moved.
  void _writePlist(String home) {
    final rappHome = env['RAPP_HOME'];
    // launchd opens the log before the service runs, so its folder must already exist.
    final logs = Directory(ensurePrivateDir(logDir({...env, 'HOME': home}, 'macos')));
    final content = launchAgentPlist(
      serviceExe,
      environment: {if (rappHome != null && rappHome.isNotEmpty) 'RAPP_HOME': rappHome},
      logPath: '${logs.path}/launchd.log',
    );
    final f = File(launchAgentPlistPath(home));
    if (f.existsSync() && f.readAsStringSync() == content) return;
    f.parent.createSync(recursive: true);
    f.writeAsStringSync(content);
  }
}
