import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/pages/permissions_panel.dart';
import 'package:rapp/pages/trust_page.dart';
import 'package:rapp/trust_model.dart';
import 'package:rapp/ui/tokens.dart';

class _Fake implements TrustSource {
  _Fake(this.view);
  final TrustView view;
  @override
  String get deviceName => 'mac';
  @override
  Future<TrustView> load() async => view;
  @override
  Future<TrustView> set(String kind, {required bool open, String? text}) async => view;
  @override
  Future<TrustView> decline(String kind, {String? text}) async => view;
  @override
  Future<TrustView> regret(AuditLine line) async => view;
}

Widget _en(Widget home) => MaterialApp(
      localizationsDelegates: l10nDelegates,
      supportedLocales: supportedLocales,
      locale: const Locale('en'),
      theme: themeDataFor(RappTheme.matrix),
      home: home,
    );

void main() {
  testWidgets('the auto-approve page in English', (tester) async {
    await tester.pumpWidget(_en(TrustPage(
      source: _Fake(const TrustView(
        open: [TrustOpen('app:m1/grok-bot')],
        recent: [AuditLine(1, 'send', 'person', 'denied', kinds: ['ls'])],
      )),
      deviceNameOf: (id) => id == 'm1' ? 'mini' : null,
    )));
    await tester.pumpAndSettle();
    expect(find.text('Auto-approve · mac'), findsOneWidget);
    expect(find.text('Let Host use Grok Bot on mini'), findsOneWidget);
    expect(find.text('Revoke'), findsOneWidget);
    expect(find.text('Recent'), findsOneWidget);
    expect(find.textContaining('You  Denied'), findsOneWidget);
  });

  testWidgets('the permission guide in English', (tester) async {
    await tester.pumpWidget(_en(Scaffold(body: PermissionGuideDialog(permissions: null, onOpenSettings: (_) async {}))));
    await tester.pumpAndSettle();
    expect(find.text("Service isn't running"), findsOneWidget);
    expect(find.text('Later'), findsOneWidget);
    expect(find.text('Done'), findsOneWidget);
  });
}
