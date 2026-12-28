// The C++ of the Windows runner and of what the desktop shells share is ASCII only (SF-261228-01): MSVC reads a source in
// the machine's code page, and on a Chinese Windows (936) one character it cannot read is C4819, an error under /WX.
// The runner is built with /utf-8 too (windows/runner/CMakeLists.txt); words a person sees come from Dart, or are
// written as escapes.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';

const _sources = {'.c', '.cc', '.cpp', '.cxx', '.h', '.hh', '.hpp', '.inl'};

/// The C++ files under [roots] with a byte over 0x7F, each with the line of its first one: `path:line`.
List<String> nonAscii(List<String> roots) {
  final bad = <String>[];
  for (final root in roots) {
    final dir = Directory(root);
    if (!dir.existsSync()) continue;
    for (final f in dir.listSync(recursive: true).whereType<File>()) {
      final path = f.path.replaceAll(r'\', '/');
      // Flutter's own, made on each build.
      if (path.contains('/flutter/ephemeral/')) continue;
      final dot = path.lastIndexOf('.');
      if (dot < 0 || !_sources.contains(path.substring(dot).toLowerCase())) continue;
      var line = 1;
      for (final b in f.readAsBytesSync()) {
        if (b == 0x0A) line++;
        if (b > 0x7F) {
          bad.add('$path:$line');
          break;
        }
      }
    }
  }
  return bad;
}

void main() {
  test('the C++ in windows/ and desktop/ is ASCII only', () {
    expect(Directory('windows').existsSync() && Directory('desktop').existsSync(), isTrue, reason: 'run from gui/');
    expect(nonAscii(['windows', 'desktop']), isEmpty,
        reason: 'non-ASCII in C++ (the first line of each file): write it in ASCII, or as an escape');
  });

  test('the check finds one character, and only in C++', () {
    final dir = Directory.systemTemp.createTempSync('ascii');
    addTearDown(() => dir.deleteSync(recursive: true));
    File('${dir.path}/ok.cpp').writeAsStringSync('// fine\nint x;\n');
    File('${dir.path}/a.h').writeAsBytesSync([0x2F, 0x2F, 0x0A, 0x2F, 0x2F, 0x20, 0xC2, 0xA7, 0x0A]);
    File('${dir.path}/notes.md').writeAsBytesSync([0xC2, 0xA7]);
    expect(nonAscii([dir.path]).map((p) => p.split('/').last), ['a.h:2']);
  });
}
