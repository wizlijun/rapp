// Group D of the pages slice in English (i18n spec §2.1): the licences page, the forgot-password question and the
// words made outside a widget.
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/app_lock/idle.dart';
import 'package:rapp/app_lock/wipe_flow.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/l10n/pages/pages_l10n.dart';
import 'package:rapp/pages/licenses_page.dart';
import 'package:rapp/ui/tokens.dart';

Widget _en(Widget child) => MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      localizationsDelegates: l10nDelegates,
      supportedLocales: supportedLocales,
      locale: const Locale('en'),
      home: Scaffold(body: child),
    );

void main() {
  testWidgets('the licences page in English: names with plain brackets, the use and the licence', (tester) async {
    debugDefaultTargetPlatformOverride = TargetPlatform.windows;
    try {
      await tester.pumpWidget(_en(const OpenLicensesPage()));
      await tester.pumpAndSettle();
      expect(find.text('Open source licenses'), findsOneWidget);
      expect(find.text('sherpa-onnx (k2-fsa)'), findsOneWidget);
      expect(find.text('Runs the speech models on this device. MIT license'), findsOneWidget);
      expect(find.textContaining('模型'), findsNothing);
    } finally {
      debugDefaultTargetPlatformOverride = null;
    }
  });

  testWidgets('忘了密码 asks in English', (tester) async {
    await tester.pumpWidget(_en(WipeConfirm(onYes: () {}, onNo: () {})));
    expect(find.textContaining("This deletes rApp's data on this device"), findsOneWidget);
    expect(find.text('Cancel'), findsOneWidget);
    expect(find.text('Erase'), findsOneWidget);
  });

  test('words made outside a widget, in English and by default in Chinese', () {
    final en = lookupPagesL10n(const Locale('en'));
    expect(idleNoticeText(1, en), 'Locking in 1 second. Move to keep it open.');
    expect(idleNoticeText(30, en), 'Locking in 30 seconds. Move to keep it open.');
    expect(idleNoticeText(30), '30 秒后锁上，动一下就不锁');
    expect(lastWipeText(['a', 'b'], en), "The last erase didn't finish: a; b");
    expect(lastWipeText(['a', 'b']), '上次没清完：a；b');
  });
}
