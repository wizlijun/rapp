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

  test('the canvas web view is listed where it is used', () async {
    expect(names(TargetPlatform.windows), contains('WebView2 SDK（Microsoft）'));
    expect(names(TargetPlatform.windows), isNot(contains('WebKitGTK')));
    expect(names(TargetPlatform.linux), contains('WebKitGTK'));
    expect(names(TargetPlatform.linux), isNot(contains('WebView2 SDK（Microsoft）')));
    expect(names(TargetPlatform.macOS), isNot(anyOf(contains('WebKitGTK'), contains('WebView2 SDK（Microsoft）'))));
    final texts = [
      await for (final e in projectLicenses(TargetPlatform.windows, store: false))
        if (e.packages.contains('WebView2 SDK（Microsoft）')) e.paragraphs.map((p) => p.text).join('\n'),
    ];
    expect(texts, hasLength(1));
    expect(texts.single, startsWith('Copyright (C) Microsoft Corporation.'));
  });

  test('every project but Flutter brings its licence text', () async {
    for (final p in TargetPlatform.values) {
      final got = <String>{};
      await for (final e in projectLicenses(p, store: false)) {
        expect(e.paragraphs, isNotEmpty);
        got.addAll(e.packages);
      }
      // WebKitGTK is the system's own (Linux), not in the package: no text of ours.
      expect(got, names(p).toSet()..remove('Flutter')..remove('WebKitGTK'), reason: '$p');
    }
  });

  test('lists rapp-roundtable and the PSD2Live web player', () async {
    // The Character table's bundle (gui/assets/pages/char-table) is in every app's assets.
    for (final p in TargetPlatform.values) {
      expect(names(p), containsAll(['rapp-roundtable', 'PSD2Live 网页播放器']), reason: '$p');
      expect(names(p, store: true), containsAll(['rapp-roundtable', 'PSD2Live 网页播放器']), reason: '$p');
    }
    final texts = <String, String>{
      await for (final e in projectLicenses(TargetPlatform.iOS, store: true))
        for (final n in e.packages)
          if (n == 'rapp-roundtable' || n == 'PSD2Live 网页播放器') n: e.paragraphs.map((p) => p.text).join('\n'),
    };
    expect(texts.keys, unorderedEquals(['rapp-roundtable', 'PSD2Live 网页播放器']));
    expect(texts['rapp-roundtable'], allOf(startsWith('MIT License'), contains('rapp-roundtable contributors')));
    expect(texts['PSD2Live 网页播放器'], allOf(startsWith('MIT License'), contains('PSD2Live contributors')));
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
