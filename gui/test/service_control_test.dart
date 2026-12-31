import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/service_control.dart';

void main() {
  const plist = '/Users/u/Library/LaunchAgents/com.rapp.service.plist';

  test('plist path', () {
    expect(launchAgentPlistPath('/Users/u'), plist);
  });

  group('macOS', () {
    List<String> cmd(ServiceAction a) => serviceCommands(
      a,
      os: 'macos',
      uid: 501,
      home: '/Users/u',
      serviceExe: '/A/rapp.app/Contents/MacOS/rapp-service',
    ).map((c) => c.toString()).toList();

    test('start clears a stale registration, then bootstraps with retries', () {
      final c = serviceCommands(ServiceAction.start,
          os: 'macos', uid: 501, home: '/Users/u', serviceExe: '/A/rapp.app/Contents/MacOS/rapp-service');
      expect(c.map((c) => c.toString()), [
        'launchctl bootout gui/501/com.rapp.service',
        'launchctl bootstrap gui/501 $plist',
      ]);
      expect(c[0].check, isFalse, reason: 'not loaded on a normal start: bootout exits 3');
      expect(c[1].check, isTrue);
      expect(c[1].retries, 5, reason: 'launchd teardown race reports exit 5');
    });
    test('stop boots it out by label', () {
      expect(cmd(ServiceAction.stop), ['launchctl bootout gui/501/com.rapp.service']);
    });
    test('restart kickstarts with -k', () {
      expect(cmd(ServiceAction.restart), ['launchctl kickstart -k gui/501/com.rapp.service']);
    });

    group('system mode', () {
      const sysPlist = '/Library/LaunchAgents/com.rapp.service.plist';
      List<ShellCommand> sys(ServiceAction a) => serviceCommands(a,
          os: 'macos', uid: 501, home: '/Users/u', serviceExe: '/A/rapp.app/Contents/MacOS/rapp-service', system: true);

      test('systemInstalled looks for the system agent plist', () {
        expect(systemAgentPlist, sysPlist);
        expect(systemInstalled((p) => p == sysPlist), isTrue);
        expect(systemInstalled((p) => false), isFalse);
      });

      test('start only bootstraps the system agent; loaded already counts as started', () {
        final c = sys(ServiceAction.start);
        expect(c.map((c) => c.toString()), ['launchctl bootstrap gui/501 $sysPlist']);
        expect(c.single.retries, 5);
        expect(c.single.okIf.toString(), 'launchctl print gui/501/com.rapp.service');
      });

      test('stop and restart are the same as before', () {
        expect(sys(ServiceAction.stop).map((c) => '$c'), cmd(ServiceAction.stop));
        expect(sys(ServiceAction.restart).map((c) => '$c'), cmd(ServiceAction.restart));
      });

      ServiceController ctrl(List<String> calls, int Function(String) exit, Directory home) => ServiceController(
            serviceExe: '/A/rapp.app/Contents/MacOS/rapp-service',
            env: {'HOME': home.path},
            os: 'macos',
            exists: (p) => p == sysPlist,
            runProcess: (e, a) async {
              final line = '$e ${a.join(' ')}';
              calls.add(line);
              return ProcessResult(0, e == 'id' ? 0 : exit(line), e == 'id' ? '501\n' : '', 'boom');
            },
          );

      test('controller start writes no plist and treats already loaded as success', () async {
        final home = Directory.systemTemp.createTempSync('rapp-sys');
        addTearDown(() => home.deleteSync(recursive: true));
        final calls = <String>[];
        // bootstrap says "service already loaded" (exit 5); print finds it loaded.
        final c = ctrl(calls, (l) => l.contains('bootstrap') ? 5 : 0, home);
        expect(await c.run(ServiceAction.start), isNull);
        expect(calls, ['id -u', 'launchctl bootstrap gui/501 $sysPlist', 'launchctl print gui/501/com.rapp.service']);
        expect(File('${home.path}/Library/LaunchAgents/com.rapp.service.plist').existsSync(), isFalse);
        expect(Directory('${home.path}/Library').existsSync(), isFalse);
      });

      test('controller start reports a bootstrap that fails and is not loaded', () async {
        final home = Directory.systemTemp.createTempSync('rapp-sys');
        addTearDown(() => home.deleteSync(recursive: true));
        final calls = <String>[];
        final c = ctrl(calls, (l) => 5, home);
        final err = await c.run(ServiceAction.start);
        expect(err, contains('launchctl bootstrap gui/501 $sysPlist → exit 5'));
        expect(calls.where((l) => l.contains('bootstrap')), hasLength(5));
      }, timeout: const Timeout(Duration(seconds: 20)));
    });
  });

  group('linux', () {
    for (final a in ServiceAction.values) {
      test('${a.name} uses systemctl --user', () {
        final c = serviceCommands(
          a,
          os: 'linux',
          uid: 1000,
          home: '/home/u',
          serviceExe: '/opt/rapp/rapp-service',
        );
        expect(c.single.exe, 'systemctl');
        expect(c.single.args, [
          '--user',
          if (a == ServiceAction.start) ...['enable', '--now'] else a.name,
          'rapp-service.service',
        ]);
      });
    }
  });

  group('Linux service installation', () {
    late Directory tmp;
    late Map<String, String> env;
    late List<String> calls;
    setUp(() {
      tmp = Directory.systemTemp.createTempSync('rapp-systemd-');
      env = {
        'HOME': tmp.path,
        'XDG_CONFIG_HOME': '${tmp.path}/config',
        'RAPP_HOME': '${tmp.path}/custom data',
      };
      calls = [];
    });
    tearDown(() => tmp.deleteSync(recursive: true));

    ServiceController controller({String exe = '/portable/rapp-service', int reloadExit = 0}) =>
        ServiceController(
          serviceExe: exe,
          env: env,
          os: 'linux',
          runProcess: (cmd, args) async {
            calls.add('$cmd ${args.join(' ')}');
            expect(File(linuxServiceUnitPath(env)).existsSync(), isTrue);
            return ProcessResult(0, args.contains('daemon-reload') ? reloadExit : 0, '', '');
          },
        );

    test('start writes the unit before reloading and enabling it', () async {
      expect(await controller().run(ServiceAction.start), isNull);
      expect(calls, ['systemctl --user daemon-reload', 'systemctl --user enable --now rapp-service.service']);
      final unit = File(linuxServiceUnitPath(env)).readAsStringSync();
      final escapedTmp = tmp.path.replaceAll(r'\', r'\\');
      expect(unit, contains('ExecStart=:/usr/bin/env -- "/portable/rapp-service"'));
      expect(unit, contains('Environment="RAPP_HOME=$escapedTmp/custom data"'));
      expect(unit, contains('Environment="XDG_CONFIG_HOME=$escapedTmp/config"'));
      expect(unit, contains('UMask=0077'));
      expect(unit, contains('WantedBy=default.target'));
    });

    test('a service that keeps failing is always brought back (linux-parity #4), as launchd\'s KeepAlive does', () async {
      expect(await controller().run(ServiceAction.start), isNull);
      final unit = File(linuxServiceUnitPath(env)).readAsStringSync();
      final unitPart = unit.substring(0, unit.indexOf('[Service]'));
      // systemd gives up after 5 starts in 10 s unless told not to; the setting belongs in [Unit].
      expect(unitPart, contains('StartLimitIntervalSec=0'));
      expect(unit, contains('Restart=on-failure'));
    });

    test('the first open starts the service by itself (linux-parity #4), as the Mac package does on install', () async {
      expect(await controller().firstStart(), isNull);
      expect(calls, ['systemctl --user daemon-reload', 'systemctl --user enable --now rapp-service.service']);
      // Once there is a unit, the owner's 启动 / 停止 decides: a stopped service stays stopped.
      calls.clear();
      expect(await controller().firstStart(), isNull);
      expect(calls, isEmpty);
    });

    test('restart creates a missing unit and follows a moved bundle', () async {
      expect(await controller().run(ServiceAction.restart), isNull);
      expect(calls.last, 'systemctl --user restart rapp-service.service');
      env.remove('RAPP_HOME');
      expect(await controller(exe: '/new location/rapp-service').run(ServiceAction.restart), isNull);
      final unit = File(linuxServiceUnitPath(env)).readAsStringSync();
      expect(unit, contains('ExecStart=:/usr/bin/env -- "/new location/rapp-service"'));
      expect(unit, contains('Environment="RAPP_HOME="'));
      expect(unit, isNot(contains('/custom data')));
    });

    test('reload failure does not attempt to start a stale service', () async {
      expect(await controller(reloadExit: 1).run(ServiceAction.start), contains('exit 1'));
      expect(calls, ['systemctl --user daemon-reload']);
    });

    test('stop does not create or rewrite a unit', () async {
      final c = ServiceController(
        serviceExe: '/unused',
        env: env,
        os: 'linux',
        runProcess: (cmd, args) async {
          calls.add('$cmd ${args.join(' ')}');
          return ProcessResult(0, 0, '', '');
        },
      );
      expect(await c.run(ServiceAction.stop), isNull);
      expect(calls, ['systemctl --user stop rapp-service.service']);
      expect(File(linuxServiceUnitPath(env)).existsSync(), isFalse);
    });

    test('a configuration write error is returned to the UI', () async {
      File(env['XDG_CONFIG_HOME']!).writeAsStringSync('not a directory');
      expect(await controller().run(ServiceAction.start), startsWith('服务配置没写成功：'));
      expect(calls, isEmpty);
    });

    test('systemd accepts a portable path with spaces, quotes, dollars and percent signs', () async {
      final exe = '${tmp.path}/100% \$app "quoted"';
      Link(exe).createSync('/usr/bin/true');
      final unit = File('${tmp.path}/rapp-service.service');
      unit.writeAsStringSync(linuxServiceUnit(exe, {'RAPP_HOME': '${tmp.path}/data % "quoted"\nline'}));
      final r = await Process.run('/usr/bin/systemd-analyze', ['--user', 'verify', '--man=no', unit.path]);
      expect(r.exitCode, 0, reason: '${r.stderr}');
    }, skip: !Platform.isLinux || !File('/usr/bin/systemd-analyze').existsSync());

    test('unit quoting preserves literal specifiers, dollars, quotes and newlines', () {
      final unit = linuxServiceUnit('/tmp/100%/\$app "x"/rapp-service', {
        'RAPP_HOME': '/tmp/a\nb%"c\\d',
        'SECRET': 'do-not-copy',
      });
      expect(unit, contains(r'ExecStart=:/usr/bin/env -- "/tmp/100%%/$app \"x\"/rapp-service"'));
      expect(unit, contains(r'Environment="RAPP_HOME=/tmp/a\nb%%\"c\\d"'));
      expect(unit, isNot(contains('do-not-copy')));
      expect(
        linuxServiceUnitPath({'HOME': '/u', 'XDG_CONFIG_HOME': ''}),
        '/u/.config/systemd/user/rapp-service.service',
      );
    });
  });

  group('windows', () {
    const exe = r'C:\rapp\app-0.1.0\rapp-service.exe';
    const svcExe = r'C:\rapp\app-0.1.0\rapp-svc.exe';
    List<ShellCommand> cmd(ServiceAction a) =>
        serviceCommands(a, os: 'windows', uid: 0, home: r'C:\Users\u', serviceExe: exe);

    test('windows_service_commands_use_rapp_svc_ctl', () {
      for (final a in ServiceAction.values) {
        final c = cmd(a);
        expect(c.single.exe, svcExe);
        expect(c.single.args, ['ctl', a.name]);
        expect(c.single.detached, isFalse);
      }
    });

    test('start launches rapp-svc user detached and retries once when ctl exits 2', () async {
      final calls = <String>[];
      final detached = <String>[];
      var attempt = 0;
      final ctrl = ServiceController(
        serviceExe: exe,
        env: const {'USERPROFILE': r'C:\Users\u'},
        os: 'windows',
        supervisorStartDelay: Duration.zero,
        runProcess: (e, a) async {
          calls.add('$e ${a.join(' ')}');
          attempt++;
          return ProcessResult(0, attempt == 1 ? 2 : 0, '', '');
        },
        startDetached: (e, a) async {
          detached.add('$e ${a.join(' ')}');
        },
      );
      expect(await ctrl.run(ServiceAction.start), isNull);
      expect(calls, ['$svcExe ctl start', '$svcExe ctl start']);
      expect(detached, ['$svcExe user']);
    });

    test('windows_service_commands_follow_current_version_when_present', () {
      final tmp = Directory.systemTemp.createTempSync('rapp-win-cur-');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final sep = Platform.pathSeparator;
      final oldDir = Directory('${tmp.path}${sep}app-0.15.74')..createSync();
      final newDir = Directory('${tmp.path}${sep}app-0.15.80')..createSync();
      File('${oldDir.path}${sep}rapp-service.exe').writeAsStringSync('old');
      File('${oldDir.path}${sep}rapp-svc.exe').writeAsStringSync('old');
      final newSvc = '${newDir.path}${sep}rapp-svc.exe';
      File(newSvc).writeAsStringSync('new');
      File('${tmp.path}${sep}current').writeAsStringSync('app-0.15.80');

      final c = serviceCommands(
        ServiceAction.start,
        os: 'windows',
        uid: 0,
        home: tmp.path,
        serviceExe: '${oldDir.path}${sep}rapp-service.exe',
      );
      expect(c.single.exe, newSvc);
      expect(c.single.args, ['ctl', 'start']);
    });

    test('windows_service_commands_ignore_bad_or_missing_current', () {
      final tmp = Directory.systemTemp.createTempSync('rapp-win-bad-cur-');
      addTearDown(() => tmp.deleteSync(recursive: true));
      final sep = Platform.pathSeparator;
      final oldDir = Directory('${tmp.path}${sep}app-0.15.74')..createSync();
      final oldSvc = '${oldDir.path}${sep}rapp-svc.exe';
      File(oldSvc).writeAsStringSync('old');
      File('${tmp.path}${sep}current').writeAsStringSync(r'..\evil');

      final c = serviceCommands(
        ServiceAction.start,
        os: 'windows',
        uid: 0,
        home: tmp.path,
        serviceExe: '${oldDir.path}${sep}rapp-service.exe',
      );
      expect(c.single.exe, oldSvc);
    });
  });

  group('openFolderCommand', () {
    test('open on macOS, explorer.exe on Windows, xdg-open elsewhere', () {
      expect('${openFolderCommand('/l', 'macos')}', 'open /l');
      expect('${openFolderCommand(r'C:\l', 'windows')}', r'explorer.exe C:\l');
      expect('${openFolderCommand('/l', 'linux')}', 'xdg-open /l');
    });
  });

  group('launchAgentPlist', () {
    test('sends launchd stdout and stderr to the log file when given', () {
      final p = launchAgentPlist('/x/rapp-service', logPath: '/Users/u/Library/Logs/rapp/launchd.log');
      expect(
        p,
        contains('<key>StandardOutPath</key>\n\t<string>/Users/u/Library/Logs/rapp/launchd.log</string>'),
      );
      expect(
        p,
        contains('<key>StandardErrorPath</key>\n\t<string>/Users/u/Library/Logs/rapp/launchd.log</string>'),
      );
    });

    test('runs rapp-service with RunAtLoad and KeepAlive', () {
      final p = launchAgentPlist('/Applications/rapp.app/Contents/MacOS/rapp-service');
      expect(p, startsWith('<?xml version="1.0" encoding="UTF-8"?>'));
      expect(p, contains('<key>Label</key>\n\t<string>com.rapp.service</string>'));
      expect(
        p,
        contains(
          '<key>ProgramArguments</key>\n\t<array>\n'
          '\t\t<string>/Applications/rapp.app/Contents/MacOS/rapp-service</string>\n'
          '\t</array>',
        ),
      );
      expect(p, contains('<key>RunAtLoad</key>\n\t<true/>'));
      expect(p, contains('<key>KeepAlive</key>\n\t<true/>'));
      expect(p, isNot(contains('EnvironmentVariables')));
      expect(p, isNot(contains('StandardOutPath')));
      expect(p.trimRight(), endsWith('</plist>'));
    });

    test('escapes XML and passes environment when given', () {
      final p = launchAgentPlist('/tmp/a&b<c>/rapp-service', environment: {'RAPP_HOME': '/tmp/h'});
      expect(p, contains('<string>/tmp/a&amp;b&lt;c&gt;/rapp-service</string>'));
      expect(
        p,
        contains(
          '<key>EnvironmentVariables</key>\n\t<dict>\n\t\t<key>RAPP_HOME</key>\n\t\t<string>/tmp/h</string>\n\t</dict>',
        ),
      );
    });
  });

  test('ensurePrivateDir creates the folder, and tightens an existing one, to 0700', () {
    if (Platform.isWindows) return;
    final tmp = Directory.systemTemp.createTempSync('rapp-logs');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final fresh = '${tmp.path}/a/logs';
    ensurePrivateDir(fresh);
    String mode(String p) => (FileStat.statSync(p).mode & 0x1ff).toRadixString(8);
    expect(mode(fresh), '700');
    final open = Directory('${tmp.path}/open')..createSync();
    Process.runSync('chmod', ['755', open.path]);
    ensurePrivateDir(open.path);
    expect(mode(open.path), '700');
  });

  test('private_dir_is_a_no_op_on_windows', () {
    final tmp = Directory.systemTemp.createTempSync('rapp-logs-win');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final fresh = '${tmp.path}${Platform.pathSeparator}nested${Platform.pathSeparator}logs';
    final ran = <String>[];
    final out = ensurePrivateDir(
      fresh,
      os: 'windows',
      runSync: (exe, args) {
        ran.add('$exe ${args.join(' ')}');
        return ProcessResult(0, 0, '', '');
      },
    );
    expect(out, fresh);
    expect(Directory(fresh).existsSync(), isTrue);
    expect(ran, isEmpty);
  });
}
