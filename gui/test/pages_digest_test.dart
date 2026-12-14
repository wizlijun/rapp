// The pages that ship (gui/assets/pages/reader, gui/assets/pages/canvas) are built from gui/pages: each source.sha256 is the
// digest of that source, made the way gui/pages/digest.mjs makes it. The release gate has no Node; this test is how it knows.
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart';
import 'package:flutter_test/flutter_test.dart';

/// The files of [pages] that the build reads, by their path from there.
List<String> _sources(Directory pages) {
  const top = ['package.json', 'package-lock.json', 'build.mjs', 'digest.mjs', 'tsconfig.json'];
  final out = <String>[...top.where((f) => File('${pages.path}/$f').existsSync())];
  for (final dir in ['src', 'static']) {
    final d = Directory('${pages.path}/$dir');
    if (!d.existsSync()) continue;
    for (final f in d.listSync(recursive: true).whereType<File>()) {
      out.add(f.path.substring(pages.path.length + 1).replaceAll(r'\', '/'));
    }
  }
  return out..sort();
}

String sourceDigest(Directory pages) {
  final all = StringBuffer();
  for (final path in _sources(pages)) {
    all.write('$path\x00${sha256.convert(File('${pages.path}/$path').readAsBytesSync())}\n');
  }
  return sha256.convert(utf8.encode(all.toString())).toString();
}

void main() {
  for (final page in ['reader', 'canvas']) {
    test('the shipped $page is built from the source in gui/pages', () {
      final shipped = File('assets/pages/$page/source.sha256').readAsStringSync().trim();
      expect(shipped, sourceDigest(Directory('pages')),
          reason: 'gui/pages changed and was not built again: cd gui/pages && npm ci && npm run build');
    });
  }
}
