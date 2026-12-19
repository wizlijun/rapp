// S4 group B: the app 配置 page and its section show English under an English locale.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/app_profile.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/pages/app_profile_page.dart';
import 'package:rapp/pages/app_profiles_section.dart';
import 'package:rapp/ui/app_profile_store.dart';
import 'package:rapp/ui/tokens.dart';

const _chrome = 'com.google.Chrome';

void main() {
  late Directory dir;
  setUp(() => dir = Directory.systemTemp.createTempSync('apps'));
  tearDown(() => dir.deleteSync(recursive: true));

  AppProfileStore store() => AppProfileStore(dir.path, builtin: [
        AppProfile(ids: [_chrome], name: 'Google Chrome', mode: 'color16', density: 'adaptive', fps: 15, tested: false),
      ]);

  Widget app(Widget home) => MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        localizationsDelegates: l10nDelegates,
        supportedLocales: supportedLocales,
        locale: const Locale('en'),
        home: Scaffold(body: home),
      );

  testWidgets('the app profile page reads in English', (tester) async {
    tester.view.physicalSize = const Size(1200, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final s = store();
    await tester.pumpWidget(app(Builder(
      builder: (c) => TextButton(onPressed: () => openAppProfilePage(c, s, appId: _chrome), child: const Text('go')),
    )));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
    expect(find.text('App profile · Google Chrome'), findsOneWidget);
    expect(find.text('Not tested'), findsOneWidget);
    expect(find.text('Full color'), findsOneWidget);
    expect(find.text('Window rules'), findsOneWidget);
    expect(find.text('Writing panel: bottom center (default)'), findsOneWidget);
    expect(find.text('Save'), findsOneWidget);
    expect(find.text('Cancel'), findsOneWidget);
  });

  testWidgets('the app profiles section reads in English', (tester) async {
    tester.view.physicalSize = const Size(1200, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(app(SingleChildScrollView(child: AppProfilesSection(store: store(), openFolder: (_) async {}))));
    await tester.pumpAndSettle();
    expect(find.text('App profiles'), findsOneWidget);
    expect(find.text('Open profiles folder'), findsOneWidget);
    expect(find.text('Edit'), findsWidgets);
  });
}
