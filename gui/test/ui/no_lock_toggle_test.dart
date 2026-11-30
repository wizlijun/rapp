import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/load_model.dart';
import 'package:rapp/ui/no_lock_toggle.dart';
import 'package:rapp/ui/tokens.dart';

import 'helpers.dart';

DeviceLoad noLockLoad({bool? on, bool held = true}) => DeviceLoad(at: 1, term: true, noLock: on, noLockHeld: held);

const _off = '没人连着时，会按系统设置熄屏、锁屏';
const _held = '一直亮着，不会自动锁屏';
const _lid = '合上笔记本盖子仍会睡眠';
const _retry = '没能保持唤醒，正在重试';

void main() {
  Future<void> show(WidgetTester tester, DeviceLoad? load,
      {bool mac = true, Future<void> Function(bool on)? onSet, void Function(String)? say}) async {
    await tester.pumpWidget(wrap(SizedBox(
      width: 220,
      child: NoLockToggle(id: 'm1', load: load, mac: mac, onSet: onSet ?? (_) async {}, say: say ?? (_) {}),
    )));
  }

  Switch sw(WidgetTester tester) => tester.widget<Switch>(find.byKey(const Key('no-lock-switch-m1')));

  String tip(WidgetTester tester) => tester.widget<Tooltip>(find.byKey(const Key('no-lock-m1'))).message!;

  testWidgets('no_lock_toggle_is_one_word_and_a_switch_with_the_rest_on_long_press', (tester) async {
    await show(tester, noLockLoad(on: false));
    expect(find.text('不锁屏'), findsOneWidget);
    expect(find.text(_off), findsNothing);
    expect(tip(tester), _off);
    expect(tester.widget<Tooltip>(find.byKey(const Key('no-lock-m1'))).triggerMode, TooltipTriggerMode.longPress);
    expect(sw(tester).value, isFalse);
    // One line: no taller than the switch.
    expect(tester.getSize(find.byKey(const Key('no-lock-m1'))).height, 24);

    await show(tester, noLockLoad(on: true));
    expect(tip(tester), '$_held\n$_lid');
    expect(sw(tester).value, isTrue);

    await show(tester, noLockLoad(on: true), mac: false);
    expect(tip(tester), _held);

    await show(tester, noLockLoad(on: true, held: false));
    expect(tip(tester), _retry);
    final t = RappTokens.of(tester.element(find.byType(NoLockToggle)));
    expect(tester.widget<Text>(find.text('不锁屏')).style!.color, t.warn);

    await tester.longPress(find.text('不锁屏'));
    await tester.pump(const Duration(milliseconds: 200));
    expect(find.text(_retry), findsOneWidget);
    await tester.pump(const Duration(seconds: 3));
  });

  testWidgets('a tap on the word flips it too', (tester) async {
    final asked = <bool>[];
    await show(tester, noLockLoad(on: false), onSet: (on) async => asked.add(on));
    await tester.tap(find.text('不锁屏'));
    await tester.pump();
    expect(asked, [true]);
  });

  testWidgets('no_lock_toggle_absent_without_key', (tester) async {
    await show(tester, noLockLoad(on: null));
    expect(find.byKey(const Key('no-lock-m1')), findsNothing);
    expect(find.text('不锁屏'), findsNothing);
    await show(tester, null);
    expect(find.byKey(const Key('no-lock-m1')), findsNothing);
    await show(tester, noLockLoad(on: false));
    expect(find.byKey(const Key('no-lock-m1')), findsOneWidget);
  });

  test('noLockFor: only the 桌面 card of a device that can do it', () {
    Widget? w(String app, DeviceLoad? load) =>
        noLockFor(app, id: 'm1', load: load, mac: true, onSet: (_) async {}, say: (_) {});
    expect(w('desktop:', noLockLoad(on: false)), isA<NoLockToggle>());
    expect(w('desktop:2', noLockLoad(on: false)), isNull);
    expect(w('com.apple.Notes', noLockLoad(on: true)), isNull);
    expect(w('desktop:', noLockLoad(on: null)), isNull);
    expect(w('desktop:', null), isNull);
  });

  testWidgets('no_lock_toggle_busy_then_follows', (tester) async {
    final gate = Completer<void>();
    final asked = <bool>[];
    await show(tester, noLockLoad(on: false), onSet: (on) {
      asked.add(on);
      return gate.future;
    });
    await tester.tap(find.byKey(const Key('no-lock-switch-m1')));
    await tester.pump();
    expect(asked, [true]);
    expect(sw(tester).onChanged, isNull);
    expect(sw(tester).value, isFalse);
    gate.complete();
    await tester.pump();
    // The request went through: on, before the snapshot says so.
    expect(sw(tester).value, isTrue);
    expect(sw(tester).onChanged, isNotNull);
    // A snapshot that still says off within 15 s does not flip it back.
    await show(tester, noLockLoad(on: false), onSet: (_) async {});
    expect(sw(tester).value, isTrue);
    await show(tester, noLockLoad(on: true), onSet: (_) async {});
    expect(sw(tester).value, isTrue);
    // Followed: from here the snapshot rules.
    await show(tester, noLockLoad(on: false), onSet: (_) async {});
    expect(sw(tester).value, isFalse);
  });

  testWidgets('a pending value the snapshots never confirm goes after 15 s', (tester) async {
    await show(tester, noLockLoad(on: false));
    await tester.tap(find.byKey(const Key('no-lock-switch-m1')));
    await tester.pump();
    expect(sw(tester).value, isTrue);
    await tester.pump(const Duration(seconds: 14));
    await show(tester, noLockLoad(on: false));
    expect(sw(tester).value, isTrue);
    await tester.pump(const Duration(seconds: 2));
    await show(tester, noLockLoad(on: false));
    expect(sw(tester).value, isFalse);
  });

  testWidgets('no_lock_toggle_refusal_reverts', (tester) async {
    final said = <String>[];
    await show(tester, noLockLoad(on: false), onSet: (_) async => throw HubException('not supported'), say: said.add);
    await tester.tap(find.byKey(const Key('no-lock-switch-m1')));
    await tester.pump();
    await tester.pump();
    expect(said, ['这台设备不能改它的设置']);
    expect(sw(tester).value, isFalse);
    expect(sw(tester).onChanged, isNotNull);
  });

  testWidgets('another failure says 失败 and reverts', (tester) async {
    final said = <String>[];
    await show(tester, noLockLoad(on: true), onSet: (_) async => throw HubException('unknown op'), say: said.add);
    await tester.tap(find.byKey(const Key('no-lock-switch-m1')));
    await tester.pump();
    await tester.pump();
    expect(said, ['失败：unknown op']);
    expect(sw(tester).value, isTrue);
  });

  testWidgets('Linux desktop: 不锁屏 tap does not bubble to parent 桌面 card and omits Mac lid hint',
      variant: TargetPlatformVariant.only(TargetPlatform.linux), (tester) async {
    var cardOpened = 0;
    final asked = <bool>[];
    await tester.pumpWidget(wrap(SizedBox(
      width: 240,
      child: GestureDetector(
        onTap: () => cardOpened++,
        child: Padding(
          padding: const EdgeInsets.all(8),
          child: NoLockToggle(
            id: 'lin1',
            load: noLockLoad(on: true, held: true),
            mac: false,
            onSet: (on) async => asked.add(on),
            say: (_) {},
          ),
        ),
      ),
    )));
    final tooltip = tester.widget<Tooltip>(find.byKey(const Key('no-lock-lin1')));
    expect(tooltip.message, _held);
    expect(tooltip.message, isNot(contains(_lid)));
    await tester.tap(find.byKey(const Key('no-lock-word-lin1')));
    await tester.pump();
    expect(asked, [false]);
    expect(cardOpened, 0);
  });
}
