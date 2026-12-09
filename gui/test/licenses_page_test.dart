import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/licenses_page.dart';

import 'ui/helpers.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  List<String> names(TargetPlatform p, {bool store = false}) => [for (final o in openProjects(p, store: store)) o.name];

  test('each platform lists only what its app has', () {
    for (final p in [TargetPlatform.macOS, TargetPlatform.iOS, TargetPlatform.android, TargetPlatform.windows]) {
      expect(names(p).first, 'X-ASR', reason: '$p');
    }
    expect(names(TargetPlatform.linux), isNot(contains('X-ASR')));
    expect(names(TargetPlatform.windows), containsAll(['X-ASR', 'ONNX Runtime（Microsoft）', 'ConPTY（Microsoft）']));
    expect(names(TargetPlatform.windows), isNot(contains('voicekey')));
    expect(names(TargetPlatform.android), contains('voicekey'));
    expect(names(TargetPlatform.iOS), contains('雾凇拼音'));
    expect(names(TargetPlatform.iOS, store: true), isNot(contains('雾凇拼音')));
  });

  test('every project but Flutter brings its licence text', () async {
    for (final p in TargetPlatform.values) {
      final got = <String>{};
      await for (final e in projectLicenses(p, store: false)) {
        expect(e.paragraphs, isNotEmpty);
        got.addAll(e.packages);
      }
      expect(got, names(p).toSet()..remove('Flutter'), reason: '$p');
    }
  });

  testWidgets('the page says the model is not in the package, and opens the full texts', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.iOS;
    try {
      await tester.pumpWidget(wrap(const OpenLicensesPage()));
      expect(find.textContaining('模型不在安装包里'), findsOneWidget);
      await tester.scrollUntilVisible(find.byKey(const Key('licenses-full')), 200,
          scrollable: find.descendant(of: find.byKey(const Key('licenses-page')), matching: find.byType(Scrollable)));
      await tester.ensureVisible(find.byKey(const Key('licenses-full')));
      await tester.pump();
      await tester.tap(find.byKey(const Key('licenses-full')));
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      expect(find.byType(LicensePage), findsOneWidget);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });
}
