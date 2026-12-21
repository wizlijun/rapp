// The documents a device keeps open (live documents step 2 spec §5.3): the page, and who has the way to it.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/devices_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/view/docs_list.dart';

import '../fakes.dart';
import '../ui/helpers.dart' show wrap;
import 'fake_desk.dart';

void main() {
  testWidgets('each by its title, when it changed and where it is; a tap opens it', (t) async {
    final opened = <String>[];
    await openPage(
        t,
        (_) => DocumentsPage(
            device: 'mini',
            load: () async => [
                  OpenDocument.fromJson({'path': '/w/plan.md', 'addr': 'rapp://m1/term:pty:a//w/plan.md', 'title': 'The plan', 'at': 1})!,
                  OpenDocument.fromJson({'path': '/w/b.md', 'addr': 'rapp://m1/term:pty:b//w/b.md', 'title': ''})!,
                ],
            open: (_, d) => opened.add('${d.term} ${d.path}')));
    expect(find.text('The plan'), findsOneWidget);
    expect(find.textContaining('/w/plan.md'), findsOneWidget);
    expect(find.text('b.md'), findsOneWidget, reason: 'without a title, its name');
    await t.tap(find.byKey(const Key('document-/w/plan.md')));
    expect(opened, ['term:pty:a /w/plan.md']);
  });

  testWidgets('none, and none to be had', (t) async {
    await openPage(t, (_) => DocumentsPage(device: 'mini', load: () async => [], open: (_, _) {}));
    expect(find.text('mini 上没有打开的文档'), findsOneWidget);
  });

  testWidgets('a device that cannot be reached is said to be', (t) async {
    await openPage(t, (_) => DocumentsPage(device: 'mini', load: () async => throw HubException('offline'), open: (_, _) {}));
    expect(find.text('没能从 mini 取到'), findsOneWidget);
  });

  testWidgets('a tap that opens nothing says why', (t) async {
    final note = ValueNotifier<String?>(null);
    addTearDown(note.dispose);
    await openPage(
        t,
        (_) => DocumentsPage(
            device: 'mini',
            load: () async => [
                  OpenDocument.fromJson({'path': '/w/a.md', 'addr': 'rapp://m1/term:pty:a//w/a.md'})!,
                  OpenDocument.fromJson({'path': '/w/b.md', 'addr': 'rapp://m1/term:pty:a//w/b.md'})!,
                ],
            noteOf: (_) => note,
            open: (_, d) => note.value = 'offline'));
    await t.tap(find.byKey(const Key('document-/w/b.md')));
    await t.pump();
    expect(find.text('offline'), findsOneWidget, reason: 'by the one that was tapped');
  });

  testWidgets('what has not got to the device is a tap away, whatever it is about', (t) async {
    final desk = FakeDesk()
      ..items = [
        {'mid': 'm1', 'path': '/w/closed.md', 'kind': 'edit', 'state': 'stuck', 'why': 'no session', 'text': 'my words'},
      ];
    final work = workOf(desk);
    await openPage(t, (_) => DocumentsPage(device: 'mini', load: () async => throw HubException('offline'), open: (_, _) {}, unsent: work));
    await t.tap(find.text('1 处还没送出去'));
    await t.pumpAndSettle();
    expect(find.text('my words'), findsOneWidget);
    expect(find.text('那个终端结束了，改不了了'), findsOneWidget);
    // Gone meanwhile: neither page still says so.
    desk.items = [];
    work.moved();
    await t.pumpAndSettle();
    expect(find.text('my words'), findsNothing);
    await t.pageBack();
    await t.pumpAndSettle();
    expect(find.byKey(const Key('documents-unsent')), findsNothing);
    await t.pumpWidget(const SizedBox());
    await openPage(t, (_) => DocumentsPage(device: 'mini', load: () async => [], open: (_, _) {}, unsent: work));
    expect(find.byKey(const Key('documents-unsent')), findsNothing);
  });

  test('one without an address cannot be opened, and is left out', () {
    expect(OpenDocument.fromJson({'path': '/w/a.md'}), isNull);
    expect(OpenDocument.fromJson({'path': '/w/a.md', 'addr': 'rapp://m1/term%3Apty%3Aa//w/a.md'})!.term, 'term:pty:a');
  });

  test('only for a phone or tablet, and a device whose component is on and knows of them', () async {
    final tmp = Directory.systemTemp.createTempSync('docs_list'), t = FakeTransport(), before = caps;
    final state = MainState(hub: HubClient(t), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
    addTearDown(() {
      caps = before;
      state.dispose();
      tmp.deleteSync(recursive: true);
    });
    Future<bool> lists(Object? component, {bool desktop = false}) async {
      caps = PlatformCaps(hasService: desktop, canvas: CanvasHost.none);
      t.emit({'event': 'components', 'id': 'd1', 'components': [?component]});
      await pumpEventQueue();
      return listsDocuments(state, 'd1');
    }

    expect(await lists({'id': 'docs', 'on': true, 'config_version': 1}), isTrue);
    expect(await lists({'id': 'docs', 'on': true, 'config_version': 1}, desktop: true), isFalse);
    expect(await lists({'id': 'docs', 'on': false, 'config_version': 1}), isFalse);
    expect(await lists({'id': 'docs', 'on': true, 'config_version': 0}), isFalse, reason: 'a device of step 1');
    expect(await lists({'id': 'docs', 'on': true}), isFalse);
    expect(await lists(null), isFalse);
    // Words that did not get there have to be found, whatever became of the component.
    t.emit({'event': 'docs_out', 'devices': {'d1': 2}});
    expect(await lists({'id': 'docs', 'on': false}), isTrue);
    t.emit({'event': 'docs_out', 'devices': <String, Object?>{}});
    expect(await lists({'id': 'docs', 'on': false}), isFalse);
  });

  group('the way there', () {
    late FakeTransport tr;
    late MainState s;
    late PlatformCaps before;
    late Directory tmp;
    setUp(() {
      before = caps;
      caps = PlatformCaps.forOs('ios');
      tmp = Directory.systemTemp.createTempSync('docs_way');
      tr = FakeTransport();
      s = MainState(hub: HubClient(tr), data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort());
    });
    tearDown(() {
      caps = before;
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    Future<void> show(WidgetTester t, Widget page, {required bool on}) async {
      t.view.physicalSize = const Size(1194, 834);
      t.view.devicePixelRatio = 1;
      addTearDown(t.view.reset);
      tr.emit({'event': 'hosts', 'hosts': [{'id': 'd1', 'name': 'mini'}]});
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      tr.emit({'event': 'components', 'id': 'd1', 'components': [{'id': 'docs', 'on': on, 'config_version': 1}]});
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await t.pumpWidget(wrap(page));
      await t.pump();
    }

    /// Answers what the page asks.
    Future<void> comes(WidgetTester t) async {
      await t.pump();
      await t.pump(const Duration(milliseconds: 400));
      final ask = tr.sent.last;
      expect(ask, {'cmd': 'doc_read', 'req': anything, 'id': 'd1', 'what': 'list'});
      tr.emit({'event': 'doc_read', 'req': ask['req'], 'ok': true, 'docs': [{'path': '/w/a.md', 'addr': 'rapp://d1/term:pty:a//w/a.md', 'title': 'The plan'}]});
      await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await t.pump();
      expect(find.text('The plan'), findsOneWidget);
    }

    for (final on in [true, false]) {
      testWidgets('on a tablet, in the menu of the device (component ${on ? 'on' : 'off'})', (t) async {
        s.toggleOverview();
        await show(t, SizedBox(width: 1194, height: 700, child: Overview(state: s)), on: on);
        await t.tap(find.byKey(const Key('column-d1-menu')));
        await t.pump();
        await t.pump(const Duration(milliseconds: 400));
        final row = find.byKey(const Key('column-menu-documents-d1'));
        expect(row, on ? findsOneWidget : findsNothing);
        if (!on) return;
        expect(find.descendant(of: row, matching: find.text('文档')), findsOneWidget);
        await t.tap(row);
        await comes(t);
      });

      testWidgets('on a phone, under the device (component ${on ? 'on' : 'off'})', (t) async {
        final nav = PhoneNav(s);
        addTearDown(nav.dispose);
        await show(t, DeviceList(state: s, nav: nav), on: on);
        final row = find.byKey(const Key('phone-documents-d1'));
        expect(row, on ? findsOneWidget : findsNothing);
        if (!on) return;
        await t.tap(row);
        await comes(t);
      });
    }
  });
}
