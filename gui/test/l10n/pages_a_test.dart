import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/pages/data_section.dart';
import 'package:rapp/pages/rename_device.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/tokens.dart';

Widget _en(Widget home) => MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      localizationsDelegates: l10nDelegates,
      supportedLocales: supportedLocales,
      locale: const Locale('en'),
      home: Scaffold(body: home),
    );

void main() {
  testWidgets('数据目录 in English', (t) async {
    final saved = caps;
    caps = PlatformCaps.forOs('macos');
    addTearDown(() => caps = saved);
    final tmp = Directory.systemTemp.createTempSync('rapp-pages-a');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final d = DataDir(tmp.path);
    Directory(d.localDir).createSync(recursive: true);
    await t.pumpWidget(_en(SizedBox(width: 600, child: DataSection(data: d, openFolder: (_) async {}))));
    expect(find.text('Data folder'), findsOneWidget);
    expect(find.text('Location'), findsOneWidget);
    expect(find.text('Open data folder'), findsOneWidget);
    expect(find.text('数据目录'), findsNothing);
  });

  testWidgets('改名 box in English, a bad name told in English', (t) async {
    await t.pumpWidget(_en(Builder(
      builder: (context) => TextButton(onPressed: () => askDeviceName(context, 'Den'), child: const Text('open')),
    )));
    await t.tap(find.text('open'));
    await t.pumpAndSettle();
    expect(find.text('Rename'), findsOneWidget);
    expect(find.text('New name'), findsOneWidget);
    await t.enterText(find.byKey(const Key('name-field')), '  ');
    await t.tap(find.text('Save'));
    await t.pump();
    expect(find.text('Names are 1–64 characters, on one line'), findsOneWidget);
    await t.tap(find.text('Cancel'));
    await t.pumpAndSettle();
  });
}
