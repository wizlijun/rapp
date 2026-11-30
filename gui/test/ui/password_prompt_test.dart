import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart' show HubException;
import 'package:rapp/ui/password_prompt.dart';

import 'helpers.dart';

void main() {
  Future<void> open(WidgetTester tester, Future<void> Function(String) login) async {
    await tester.pumpWidget(wrap(Builder(
      builder: (context) => TextButton(
        onPressed: () => askDevicePassword(context, device: 'Mac mini', login: login),
        child: const Text('go'),
      ),
    )));
    await tester.tap(find.text('go'));
    await tester.pumpAndSettle();
  }

  testWidgets('wrong password stays open', (tester) async {
    final tried = <String>[];
    await open(tester, (pw) async {
      tried.add(pw);
      if (tried.length == 1) throw HubException('bad password');
    });
    expect(find.text('输入 Mac mini 的密码'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('device-password')), 'wrong');
    await tester.pump();
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(find.byType(AlertDialog), findsOneWidget);
    expect(find.text('密码不对'), findsOneWidget);

    await tester.enterText(find.byKey(const Key('device-password')), 'right');
    await tester.pump();
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(find.byType(AlertDialog), findsNothing);
    expect(tried, ['wrong', 'right']);
  });

  testWidgets('an empty password is never sent', (tester) async {
    final tried = <String>[];
    await open(tester, (pw) async => tried.add(pw));
    await tester.tap(find.text('确定'));
    await tester.pumpAndSettle();
    expect(tried, isEmpty);
    expect(find.byType(AlertDialog), findsOneWidget);
  });

  testWidgets('取消 closes without logging in', (tester) async {
    final tried = <String>[];
    await open(tester, (pw) async => tried.add(pw));
    await tester.enterText(find.byKey(const Key('device-password')), 'x');
    await tester.tap(find.text('取消'));
    await tester.pumpAndSettle();
    expect(find.byType(AlertDialog), findsNothing);
    expect(tried, isEmpty);
  });
}
