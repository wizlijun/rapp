// 清除网页数据 in the settings (built-in browser spec §16): asked first, says what came of it, and tells when this device
// keeps no logins anyway.
import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/mobile_channel.dart';
import 'package:rapp/view/web_data_row.dart';

import '../ui/helpers.dart';

class _Channel extends Fake implements MobileChannel {
  var clears = 0;
  var keeps = true;
  Object? fails;

  @override
  Future<void> clearWebData() async {
    clears++;
    if (fails case final e?) throw e;
  }

  @override
  Future<bool> webKeepsLogin() async => keeps;
}

void main() {
  late _Channel ch;
  setUp(() => ch = _Channel());

  Future<void> row(WidgetTester t) async {
    await t.pumpWidget(wrap(WebDataRow(style: const TextStyle(), channel: ch)));
    await t.pumpAndSettle();
  }

  Future<void> ask(WidgetTester t) async {
    await t.tap(find.byKey(const Key('web-data-clear')));
    await t.pumpAndSettle();
  }

  testWidgets('it asks first; 取消 clears nothing', (t) async {
    await row(t);
    expect(find.text('清除网页数据'), findsOneWidget);
    await ask(t);
    expect(find.text('清除网页数据？'), findsOneWidget);
    expect(find.text('网页里的登录会退出'), findsOneWidget);
    await t.tap(find.byKey(const Key('web-data-cancel')));
    await t.pumpAndSettle();
    expect(find.text('清除网页数据？'), findsNothing);
    expect(ch.clears, 0);
  });

  testWidgets('清除 clears once and says so', (t) async {
    await row(t);
    await ask(t);
    await t.tap(find.byKey(const Key('web-data-ok')));
    await t.pumpAndSettle();
    expect(ch.clears, 1);
    expect(find.text('网页数据已清除'), findsOneWidget);
  });

  testWidgets('when it cannot, it says it did not', (t) async {
    ch.fails = StateError('pages are open');
    await row(t);
    await ask(t);
    await t.tap(find.byKey(const Key('web-data-ok')));
    await t.pumpAndSettle();
    expect(ch.clears, 1);
    expect(find.text('没有清掉'), findsOneWidget);
    expect(find.text('网页数据已清除'), findsNothing);
  });

  testWidgets('a device that keeps no logins says so under the row', (t) async {
    const note = '这台设备的网页不留登录，关掉浏览器就清掉';
    await row(t);
    expect(find.text(note), findsNothing);
    ch = _Channel()..keeps = false;
    await t.pumpWidget(const SizedBox());
    await row(t);
    expect(find.text(note), findsOneWidget);
  });
}
