// The root slice's words in English and 日本語 (i18n spec §4 S3): words made outside a widget follow [rootNow]'s
// language (the tray menu, the schedule of a 定时任务); a widget's follow the app's delegates.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/host_settings_model.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/root/root_now.dart';
import 'package:rapp/pos/pos_reporter.dart';
import 'package:rapp/pos/pos_settings_row.dart';
import 'package:rapp/tray_menu.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/tokens.dart';

import '../pos/pos_reporter_test.dart' show FakeSource;

SessionEntry _e(String id, String device, String app, {Lamp lamp = Lamp.active}) =>
    SessionEntry(sid: 1, id: id, app: app, appName: app, device: device, path: 'lan', lamp: lamp);

List<String> _labels(List items) => [for (final i in items) if (i.type != 'separator') i.label as String];

void main() {
  tearDown(() => rootLanguageForTest = null);

  test('under a test, without a language picked, the words stay Chinese', () {
    expect(_labels(trayItems(const [])), ['显示 rApp', '没有打开的会话', '退出']);
  });

  test('the tray menu in English and 日本語', () {
    rootLanguageForTest = AppLanguage.en;
    expect(_labels(trayItems(const [])), ['Show rApp', 'No open sessions', 'Quit']);
    expect(_labels(trayItems([_e('1', 'air', 'Notes', lamp: Lamp.disconnected)])),
        ['Show rApp', 'air', '  ● Notes (disconnected)', 'Quit']);
    rootLanguageForTest = AppLanguage.ja;
    expect(_labels(trayItems(const [])).first, 'rApp を表示');
  });

  test('a 定时任务 schedule in English: weekdays, months and counts', () {
    rootLanguageForTest = AppLanguage.en;
    expect(cronWhen({'kind': 'cron', 'expr': '0 9 * * *'}), 'Every day at 09:00');
    expect(cronWhen({'kind': 'cron', 'expr': '30 18 * * 1-5'}), 'Weekdays at 18:30');
    expect(cronWhen({'kind': 'cron', 'expr': '0 9,21 * * 1'}), 'Every Mon at 09:00, 21:00');
    expect(cronWhen({'kind': 'every', 'every': '1m'}), 'Every minute');
    expect(cronWhen({'kind': 'every', 'every': '30m'}), 'Every 30 minutes');
    expect(cronWhen({'kind': 'at', 'at': '2026-12-12T15:00'}), 'Once on Dec 12 at 15:00');
    rootLanguageForTest = AppLanguage.ja;
    expect(cronWhen({'kind': 'cron', 'expr': '0 9,21 * * 1'}), '毎週月曜 09:00、21:00');
  });

  testWidgets('a widget follows the app: 汇报位置 in English', (tester) async {
    final tmp = Directory.systemTemp.createTempSync('root_words_test');
    addTearDown(() => tmp.deleteSync(recursive: true));
    final r = PosReporter(
      localDir: tmp.path,
      device: () => '537063009',
      os: 'ios',
      source: FakeSource(),
      canFetch: () => true,
      clock: () => DateTime(2026, 12, 14, 14, 30),
    );
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      locale: const Locale('en'),
      supportedLocales: supportedLocales,
      localizationsDelegates: l10nDelegates,
      home: Scaffold(body: SizedBox(width: 600, child: PosSettingsRow(reporter: r))),
    ));
    expect(find.text('Report location'), findsOneWidget);
    expect(find.text('汇报位置'), findsNothing);
  });
}
