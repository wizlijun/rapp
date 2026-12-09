import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/system_open.dart';

void main() {
  test('command_per_os', () {
    for (final kind in OpenKind.values) {
      expect(systemOpenCommand('/tmp/a', kind, 'ios'), isNull);

      final mac = systemOpenCommand('/tmp/a', kind, 'macos')!;
      expect(mac.exe, 'open');
      expect(mac.args, ['/tmp/a']);

      final linux = systemOpenCommand('/tmp/a', kind, 'linux')!;
      expect(linux.exe, 'xdg-open');
      expect(linux.args, ['/tmp/a']);
    }

    final winFolder = systemOpenCommand(r'C:\Users\u', OpenKind.folder, 'windows')!;
    expect(winFolder.exe, 'explorer.exe');
    expect(winFolder.args, [r'C:\Users\u']);

    final winFile = systemOpenCommand(r'C:\Users\u\a.txt', OpenKind.file, 'windows')!;
    expect(winFile.exe, 'rundll32.exe');
    expect(winFile.args, ['url.dll,FileProtocolHandler', r'C:\Users\u\a.txt']);

    final winUrl = systemOpenCommand('https://example.com', OpenKind.url, 'windows')!;
    expect(winUrl.exe, 'rundll32.exe');
    expect(winUrl.args, ['url.dll,FileProtocolHandler', 'https://example.com']);
  });

  test('url_with_ampersand_is_one_argument', () {
    const url = 'https://a/?x=1&y=2';
    final cmd = systemOpenCommand(url, OpenKind.url, 'windows')!;
    expect(cmd.exe, 'rundll32.exe');
    expect(cmd.args, ['url.dll,FileProtocolHandler', url]);
    expect(cmd.args.last, url);
  });

  test('path_with_space_is_one_argument', () {
    const path = r'C:\Users\张 三\My Docs\a b.txt';
    final folder = systemOpenCommand(path, OpenKind.folder, 'windows')!;
    expect(folder.args, [path]);
    final file = systemOpenCommand(path, OpenKind.file, 'windows')!;
    expect(file.args, ['url.dll,FileProtocolHandler', path]);
    final mac = systemOpenCommand('/Users/张 三/a b.txt', OpenKind.file, 'macos')!;
    expect(mac.args, ['/Users/张 三/a b.txt']);
    final linux = systemOpenCommand('/home/张 三/a b.txt', OpenKind.file, 'linux')!;
    expect(linux.args, ['/home/张 三/a b.txt']);
  });

  test('revealInFolder shows the file in its folder', () async {
    final runs = <(String, List<String>)>[];
    var code = 0;
    Future<bool> reveal(String path, String os) => revealInFolder(
          path,
          os: os,
          runProcess: (exe, args) async {
            runs.add((exe, args));
            return ProcessResult(1, code, '', '');
          },
          startProcess: (exe, args, {mode = ProcessStartMode.normal}) async {
            runs.add((exe, args));
            throw const ProcessException('explorer.exe', []);
          },
        );
    expect(await reveal('/c/a b/x.command', 'macos'), isTrue);
    expect(await reveal('/c/a b/x.run', 'linux'), isTrue);
    expect(await reveal(r'C:\c\a b\x.exe', 'windows'), isFalse);
    expect(await reveal(r'C:\c\a,b\x, y.exe', 'windows'), isFalse);
    expect(await reveal(r'C:\c\a,b.exe', 'windows'), isFalse);
    code = 1;
    expect(await reveal('/c/x.command', 'macos'), isFalse);
    expect(await reveal('/c/x.apk', 'android'), isFalse);
    expect(runs.map((r) => r.$1), [
      'open',
      'xdg-open',
      // The whole command line: a path is in quotes whatever is in it, else a comma ends it.
      r'explorer.exe /select,"C:\c\a b\x.exe"',
      r'explorer.exe /select,"C:\c\a,b\x, y.exe"',
      r'explorer.exe /select,"C:\c\a,b.exe"',
      'open',
    ]);
    expect(runs.map((r) => r.$2), [
      ['-R', '/c/a b/x.command'],
      ['/c/a b'],
      <String>[],
      <String>[],
      <String>[],
      ['-R', '/c/x.command'],
    ]);
  });

  test('openWithSystem checks exit code on unix and detached start on windows', () async {
    final prev = caps;
    caps = PlatformCaps.forOs('linux');
    addTearDown(() => caps = prev);

    String? seenExe;
    List<String>? seenArgs;
    final ok = await openWithSystem(
      '/tmp/x',
      OpenKind.folder,
      os: 'linux',
      runProcess: (exe, args) async {
        seenExe = exe;
        seenArgs = args;
        return ProcessResult(1, 0, '', '');
      },
    );
    expect(ok, isTrue);
    expect(seenExe, 'xdg-open');
    expect(seenArgs, ['/tmp/x']);

    final fail = await openWithSystem(
      '/tmp/x',
      OpenKind.folder,
      os: 'linux',
      runProcess: (exe, args) async => ProcessResult(1, 1, '', 'err'),
    );
    expect(fail, isFalse);

    final winFail = await openWithSystem(
      r'C:\Users\u',
      OpenKind.folder,
      os: 'windows',
      startProcess: (exe, args, {mode = ProcessStartMode.normal}) async =>
          throw const ProcessException('explorer.exe', []),
    );
    expect(winFail, isFalse);
  });
}
