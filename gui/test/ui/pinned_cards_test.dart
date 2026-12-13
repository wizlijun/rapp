// SF-261213-21: a ★ app is pinned, and one thing has one card everywhere, however it is open.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/labels.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/devices_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/overview.dart';
import 'package:rapp/ui/pinned_cards.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/sessions_tab.dart';
import 'package:rapp/tray_menu.dart';
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late FakeTransport t;
  late MainState s;
  late Directory tmp;
  late FakeStateSync sync;
  var sid = 0;

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('pinned_cards_test');
    sid = 0;
  });

  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> boot(WidgetTester tester) async {
    tester.view.physicalSize = const Size(1194, 834);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.resetPhysicalSize);
    addTearDown(tester.view.resetDevicePixelRatio);
    // Last in, first run: the lists go before the state, so one that failed half way leaves none that still listens.
    addTearDown(() => s.dispose());
    addTearDown(() => tester.pumpWidget(const SizedBox()));
    t = FakeTransport();
    t.onSend = (m) {
      if (m['cmd'] == 'hosts') {
        t.emit({
          'event': 'hosts',
          'req': m['req'],
          'hosts': [
            {'id': 'm1', 'name': 'mini'},
          ],
        });
      } else if (m['cmd'] == 'apps') {
        t.emit({
          'event': 'apps',
          'req': m['req'],
          'id': m['id'],
          'path': 'lan',
          'apps': [
            {'app': 'desktop:', 'name': '桌面'},
            {'app': 'com.x.Notes', 'name': 'Notes'},
            {'app': 'com.x.Safari', 'name': 'Safari'},
          ],
        });
      } else if (m['cmd'] == 'open') {
        t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
      }
    };
    sync = FakeStateSync(tmp.path)..status = StateStatus.connected;
    s = MainState(
      hub: HubClient(t),
      data: DataDir(tmp.path),
      prefs: UiPrefs(),
      clock: () => DateTime(2026, 11, 13, 12),
      stateSync: sync,
    );
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
    });
    s.toggleOverview();
  }

  Future<void> open(WidgetTester tester, String app) async {
    await tester.runAsync(() async {
      s.openOrSwitch('m1', app, app);
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
  }

  /// Its device ends session [key] (the hub says it closed).
  Future<void> close(WidgetTester tester, String key) async {
    final sid = s.entryFor(key)!.sid;
    await tester.runAsync(() async {
      t.emit({'event': 'closed', 'sid': sid});
      for (var i = 0; i < 4; i++) {
        await flush();
      }
    });
  }

  void elsewhere(String app) {
    sync.desks = [
      {
        'fp': 'appB',
        'device': 'Mac',
        'at': 200,
        'sessions': [
          {'id': 'm1', 'app': app, 'name': app},
        ],
      },
    ];
    s.notifyListeners();
  }

  void label(String app) {
    s.hub!.labels['m1'] = LabelTable(1, {app: const SessionLabel(title: '写周报')});
    s.notifyListeners();
  }

  /// How many cards on screen stand for [key]: session cards and 常用 / default cards.
  int cards(String key) =>
      find.byWidgetPredicate((w) => w is SessionBlock && w.entry.key == key).evaluate().length +
      find.byWidgetPredicate((w) => w is FavoriteBlock && w.favorite.key == key).evaluate().length;

  Future<void> overview(WidgetTester tester) async {
    await tester.pumpWidget(wrap(SizedBox(width: 1194, height: 800, child: Overview(state: s))));
    await tester.pump();
  }

  Future<void> sideList(WidgetTester tester) async {
    await tester.pumpWidget(wrap(SizedBox(width: 360, height: 800, child: SessionsTab(state: s))));
    await tester.pump();
  }

  Future<void> phone(WidgetTester tester) async {
    await tester.pumpWidget(wrap(SizedBox(width: 400, height: 800, child: DeviceList(state: s, nav: PhoneNav(s)))));
    await tester.pump();
  }

  Future<void> end(WidgetTester tester) async {
    for (final e in [...s.entries]) {
      s.endSession(e.key);
    }
    await tester.pumpWidget(const SizedBox());
    await tester.pump(const Duration(seconds: 10));
  }

  group('pinFavorites, the one test of which card stands for what', () {
    SessionEntry e(String app, {String id = 'm1', String? openOn}) =>
        SessionEntry(sid: 1, id: id, app: app, appName: app, device: 'mini', path: 'lan', lamp: Lamp.active, openOn: openOn);
    AppRef f(String app, {String id = 'm1'}) => AppRef(id, app, app);

    test('★ in ★ order, the first starred on top; each takes its session out of the rest', () {
      final r = pinFavorites([f('b'), f('a'), f('c')], [e('x'), e('a'), e('b', openOn: '在 Mac 上开着')]);
      expect([for (final p in r.pins) (p.favorite.bundle, p.entry?.app)], [('b', 'b'), ('a', 'a'), ('c', null)]);
      expect([for (final x in r.rest) x.app], ['x']);
    });

    test('same thing = same device and app; another device\'s is not it', () {
      final r = pinFavorites([f('a')], [e('a', id: 'm2')]);
      expect(r.pins.single.entry, isNull);
      expect(r.rest.single.id, 'm2');
    });

    test('a second card of a pinned thing stays after, as its own (a first window takes the pin)', () {
      final first = e('a'), second = e('a');
      final r = pinFavorites([f('a')], [first, e('x'), second]);
      expect(identical(r.pins.single.entry, first), isTrue);
      expect([for (final x in r.rest) identical(x, second) ? 'second' : x.app], ['x', 'second']);
    });

    test('taken (the 终端 / 桌面 card, the Host, its crew) gets no place; a ★ listed twice is placed once', () {
      final r = pinFavorites([f('desktop:'), f('a'), f('a')], [e('desktop:'), e('a')], taken: {'m1/desktop:'});
      expect([for (final p in r.pins) p.favorite.bundle], ['a']);
      expect([for (final x in r.rest) x.app], ['desktop:']);
      expect(idleFavoritesOf([f('a'), f('b')], [e('a')]).map((x) => x.bundle), ['b']);
    });
  });

  group('repro: a ★ app open elsewhere has two cards', () {
    for (final (what, app) in [('桌面', 'desktop:'), ('串流 app', 'com.x.Notes')]) {
      testWidgets(what, (tester) async {
        await boot(tester);
        s.toggleFavorite('m1', app, app);
        elsewhere(app);
        final where = <String, int>{};
        await overview(tester);
        where['overview'] = cards('m1/$app');
        await sideList(tester);
        where['side'] = cards('m1/$app');
        await phone(tester);
        where['phone'] = cards('m1/$app');
        expect(where, {'overview': 1, 'side': 1, 'phone': 1});
        await end(tester);
      });
    }
  });

  // ---- the matrix: {桌面, 串流 app} × {没开, 本机开, 别处开, 有标注} × {总览, 项目视图, 侧栏常用, 手机设备页} ----

  /// The cards of [scope] (a finder) that stand for something, top to bottom: (thing, open?).
  List<(String, bool)> order(Finder scope) {
    final found = <(double, String, bool)>[];
    for (final el in find.descendant(of: scope, matching: find.byWidgetPredicate((w) => w is SessionBlock || w is FavoriteBlock)).evaluate()) {
      final w = el.widget;
      final box = el.renderObject! as RenderBox;
      if (!box.hasSize || !box.attached) continue;
      final y = box.localToGlobal(Offset.zero).dy;
      found.add(w is SessionBlock ? (y, w.entry.key, true) : (y, (w as FavoriteBlock).favorite.key, false));
    }
    found.sort((a, b) => a.$1.compareTo(b.$1));
    return [for (final (_, k, o) in found) (k, o)];
  }

  /// Puts [app] in state [how]: 'none', 'local', 'elsewhere', 'label'. Safari is open here in every case, a card that
  /// would sit above a ★ put at the end.
  Future<void> setUpCell(WidgetTester tester, String app, String how) async {
    await boot(tester);
    await open(tester, 'com.x.Safari');
    s.toggleFavorite('m1', app, app);
    switch (how) {
      case 'local':
        await open(tester, app);
      case 'elsewhere':
        elsewhere(app);
      case 'label':
        label(app);
    }
  }

  const hows = ['none', 'local', 'elsewhere', 'label'];
  for (final (what, app) in [('桌面', 'desktop:'), ('串流 app', 'com.x.Notes')]) {
    final thing = 'm1/$app';
    // Where its one card sits in the 桌面 group: the 桌面 itself is the group's card; a ★ app right under it.
    final at = app == 'desktop:' ? 0 : 1;
    for (final how in hows) {
      final opened = how != 'none';
      testWidgets('$what · $how · 总览设备栏: one card, pinned, open when open', (tester) async {
        await setUpCell(tester, app, how);
        await overview(tester);
        s.openColumnMore('m1-desk', true);
        await tester.pump();
        expect(cards(thing), 1);
        final desk = order(find.byKey(const Key('column-m1-desk')));
        expect(desk[at], (thing, opened), reason: '$desk');
        expect(desk.indexWhere((c) => c.$1 == 'm1/com.x.Safari'), greaterThan(at));
        await end(tester);
      });

      testWidgets('$what · $how · 项目视图 (in it, and not: 其他 N): one card', (tester) async {
        await setUpCell(tester, app, how);
        final inP = s.createProject('有它')!;
        s.addMember(inP.id, const AppRef('m1', 'com.x.Safari', 'Safari'));
        s.addMember(inP.id, AppRef('m1', app, app));
        final outP = s.createProject('没它')!;
        s.addMember(outP.id, const AppRef('m1', 'com.x.Safari', 'Safari'));
        await overview(tester);
        s.switchProject(inP.id);
        await tester.pump();
        expect(cards(thing), 1, reason: 'in the project');
        final desk = order(find.byKey(const Key('column-m1-desk')));
        // A member app has its card (dashed, 「打开」) even when it is not open: that card is in the ★'s place.
        expect(desk[at], (thing, opened || app != 'desktop:'), reason: '$desk');
        s.switchProject(outP.id);
        s.openColumnOther('m1', true);
        s.openColumnMore('m1-desk', true);
        await tester.pump();
        // Not in it: a ★ of another project is not pinned here; open, it is once, in 「其他 N」 (the 桌面 is pinned
        // whatever the project).
        expect(cards(thing), app == 'desktop:' || opened ? 1 : 0, reason: 'not in the project');
        await end(tester);
      });

      testWidgets('$what · $how · 侧栏常用: one card, in 桌面 · 常用, open when open', (tester) async {
        await setUpCell(tester, app, how);
        await sideList(tester);
        expect(cards(thing), 1);
        final title = tester.getTopLeft(find.byKey(const Key('group-favorites-desk'))).dy;
        final card = find.byWidgetPredicate((w) =>
            (w is SessionBlock && w.entry.key == thing) || (w is FavoriteBlock && w.favorite.key == thing));
        expect(tester.getTopLeft(card).dy, greaterThan(title));
        expect(tester.widget(card) is SessionBlock, opened);
        await end(tester);
      });

      testWidgets('$what · $how · 手机设备页: one card, first, open when open', (tester) async {
        await setUpCell(tester, app, how);
        await phone(tester);
        expect(cards(thing), 1);
        final all = order(find.byType(DeviceList));
        expect(all.first, (thing, opened), reason: '$all');
        await end(tester);
      });
    }
  }

  // ---- 打星 → 打开 → 别的设备打开 → 改标注 → 切项目 → 关掉 → 取消星标 ----

  for (final (what, app) in [('桌面', 'desktop:'), ('串流 app', 'com.x.Notes')]) {
    final thing = 'm1/$app';
    testWidgets('$what: every step, every list has at most one card of it, the tray and Dock menus too', (tester) async {
      await boot(tester);
      await open(tester, 'com.x.Safari');
      final inP = s.createProject('有它')!;
      s.addMember(inP.id, AppRef('m1', app, app));
      final outP = s.createProject('没它')!;
      s.addMember(outP.id, const AppRef('m1', 'com.x.Safari', 'Safari'));

      int menu(List<MenuItemLike> items) => items.where((i) => i.key?.endsWith(thing) ?? false).length;
      List<MenuItemLike> tray() => [
            for (final i in trayItems(s.entries,
                favorites: menuFavorites(s.favorites, hostName: s.deviceName, offline: s.deviceOffline)))
              MenuItemLike(i.key),
          ];
      List<MenuItemLike> dock() => [
            for (final i in dockItems(s.entries,
                favorites: menuFavorites(s.favorites, hostName: s.deviceName, offline: s.deviceOffline)))
              MenuItemLike(i.key),
          ];

      /// Every list: [want] cards (1 unless said), open or not as [opened].
      Future<void> check(String step, {required bool opened, int want = 1, int? side, int? phoneWant}) async {
        await overview(tester);
        s.openColumnOther('m1', true);
        s.openColumnMore('m1-desk', true);
        await tester.pump();
        final ov = cards(thing);
        final pinnedOpen = order(find.byKey(const Key('column-m1-desk'))).where((c) => c.$1 == thing).firstOrNull?.$2;
        await sideList(tester);
        if (find.byKey(const Key('other-fold')).evaluate().isNotEmpty) {
          await tester.tap(find.byKey(const Key('other-fold')));
          await tester.pump();
        }
        final sd = cards(thing);
        await phone(tester);
        final ph = cards(thing);
        expect((ov, sd, ph, menu(tray()) <= 1, menu(dock()) <= 1),
            (want, side ?? want, phoneWant ?? want, true, true),
            reason: step);
        if (want == 1 && pinnedOpen != null) expect(pinnedOpen, opened, reason: step);
      }

      s.toggleFavorite('m1', app, app);
      await check('打星', opened: false);
      await open(tester, app);
      await check('打开', opened: true);
      expect(menu(tray()), 1);
      elsewhere(app);
      await check('别的设备也打开', opened: true);
      label(app);
      await check('改标注', opened: true);
      s.switchProject(inP.id);
      await check('切到有它的项目', opened: true);
      s.switchProject(outP.id);
      await check('切到没它的项目', opened: true);
      s.leaveProject();
      await close(tester, thing);
      await check('本机关掉（别处还开着、有标注）', opened: true);
      s.toggleFavorite('m1', app, app);
      // Open elsewhere still: it stays, as its session's card.
      await check('取消星标（还开着）', opened: true);
      sync.desks = [];
      s.hub!.labels['m1'] = const LabelTable(2, {});
      s.notifyListeners();
      // Not open, not starred: gone; the 桌面 card of the column stays (pinned whatever).
      await check('都关了', opened: false, want: app == 'desktop:' ? 1 : 0, side: 0, phoneWant: 0);
      expect(menu(tray()), 0);
      // Starred again, not open: its 常用 card, and once in the menus.
      s.toggleFavorite('m1', app, app);
      await check('再打星', opened: false, phoneWant: 1);
      expect(menu(tray()), 1);
      await end(tester);
    });
  }
}

/// A menu item's key, the only part the menus' checks read.
class MenuItemLike {
  MenuItemLike(this.key);
  final String? key;
}
