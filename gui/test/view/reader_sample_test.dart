// The sample document (gui/lib/dev/reader_sample.dart) has every way of showing Markdown the reader page has, so that one
// document shows them all on a phone, a Mac and Windows (SF-261228-01). With RAPP_SAMPLE_OUT set, it is written there too
// (示例.md and 图.svg), for the Mac's harness and the Windows gate.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/dev/reader_sample.dart';

void main() {
  test('the sample has each thing the reader draws', () {
    final s = readerSample;
    for (final part in [
      '```mermaid\nflowchart', '```mermaid\nsequenceDiagram', r'$E = mc^2$', r'$$', '```dart', '```dockerfile', '```nginx',
      '```powershell', '```protobuf', '[^1]', '==等号高亮==', '^^尖号高亮^^', '{==有批注的话==}{>>这是批注<<}', '<details>',
      '![本地的图](图.svg)', '![网上的图](https://', '- [x]',
    ]) {
      expect(s, contains(part));
    }
    final wide = s.split('\n').firstWhere((l) => l.startsWith('| 列1 |'));
    expect('|'.allMatches(wide).length, greaterThan(61), reason: 'more columns than the Flutter viewer takes');
    expect(s.length, lessThan(64 * 1024));
  });

  test('written out where RAPP_SAMPLE_OUT says', () {
    final out = Platform.environment['RAPP_SAMPLE_OUT'];
    if (out == null || out.isEmpty) return;
    Directory(out).createSync(recursive: true);
    File('$out/示例.md').writeAsStringSync(readerSample);
    File('$out/图.svg').writeAsStringSync(readerSamplePicture);
  });
}
