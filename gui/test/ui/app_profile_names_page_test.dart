// The app profile page with a built-in's names (names: {en, zh, ja}): the name box shows the built-in's name in the
// app's language, and only a name the person types themselves is saved.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/app_profile.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/pages/app_profile_page.dart';
import 'package:rapp/ui/app_profile_store.dart';

import 'helpers.dart';

const _term = 'com.apple.Terminal';

void main() {
  late Directory dir;
  setUp(() => dir = Directory.systemTemp.createTempSync('apps'));
  tearDown(() => dir.deleteSync(recursive: true));

  AppProfileStore store() => AppProfileStore(dir.path, builtin: [
        AppProfile(ids: [_term], name: '终端', names: {'en': 'Terminal', 'zh': '终端', 'ja': 'ターミナル'}, fps: 15),
      ]);

  Future<void> open(WidgetTester tester, AppProfileStore s) async {
    tester.view.physicalSize = const Size(1200, 2400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(wrap(Builder(
      builder: (c) => TextButton(onPressed: () => openAppProfilePage(c, s, appId: _term), child: const Text('go')),
    )));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
  }

  String nameBox(WidgetTester tester) => tester.widget<TextField>(find.byKey(const Key('name-field'))).controller!.text;

  testWidgets('an older save that kept the Chinese name: the box shows English and saving keeps no name', (tester) async {
    currentLanguageForTest = AppLanguage.en;
    final s = store()..put(AppProfile(ids: [_term], name: '终端', fps: 5));
    await open(tester, s);
    expect(nameBox(tester), 'Terminal');
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(s.mineFor(_term)!.name, isNull);
    expect(s.mineFor(_term)!.fps, 5);
    expect(s.resolve(_term).name, 'Terminal');
  });

  testWidgets('typing the built-in name back is no name; a new name is the person\'s', (tester) async {
    currentLanguageForTest = AppLanguage.ja;
    final s = store();
    await open(tester, s);
    expect(nameBox(tester), 'ターミナル');
    await tester.enterText(find.byKey(const Key('name-field')), 'Terminal');
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(s.mineFor(_term)?.name, isNull);

    await open(tester, s);
    await tester.enterText(find.byKey(const Key('name-field')), 'My shell');
    await tester.tap(find.text('保存'));
    await tester.pumpAndSettle();
    expect(s.mineFor(_term)!.name, 'My shell');
    currentLanguageForTest = AppLanguage.en;
    expect(s.resolve(_term).name, 'My shell');
  });
}
