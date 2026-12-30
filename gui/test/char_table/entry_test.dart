// 「圆桌骑士」 (Round table knights): where the character table is opened from (plan Task 16, as 峻哥 set it on 12-29).
// On an iPad it sits in the needs-you list above 「圆桌画布 ›」, on an iPhone at the top of the chat list; only once
// pictures were found (the center service's or a computer's) or some are kept here. On a computer it is whatever deskRtKnightsOpen holds.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:crypto/crypto.dart' show sha256;
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/cache.dart';
import 'package:rapp/char_table/center.dart';
import 'package:rapp/char_table/entry.dart';
import 'package:rapp/char_table/sync.dart';
import 'package:rapp/ios_channel.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/chat_list_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../phone/chat_list_page_test.dart' show FakeSource, h;
import '../ui/helpers.dart';

/// One computer's export, or none.
class _Api implements RtExportApi {
  Map<String, dynamic>? export;
  final asked = <String>[];

  /// While there: the computer does not answer before it completes.
  Completer<void>? held;

  @override
  Future<Map<String, dynamic>> index(String device) async {
    asked.add(device);
    await held?.future;
    final e = export;
    if (e == null) throw RtExportException('none');
    return {...e};
  }

  @override
  Future<({Uint8List data, int size})> chunk(String device, String name, int from, int len) => throw UnimplementedError();
}

/// An export with no pictures: the table shows its placeholders.
const _export = <String, dynamic>{'v': 1, 'made_at': '2026-12-29T00:00:00Z'};

/// A center service with a theme in use.
class _Center implements RtCenter {
  /// How many times it was looked at.
  int looks = 0;

  static final _files = {
    for (final p in ['table-bg', 'table-fg'])
      '$p.webp': {'sha256': '${sha256.convert(utf8.encode(p))}', 'size': p.length, 'parts': 1},
  };

  @override
  Future<Map<String, Object?>> all() async {
    looks++;
    return {
      'rt-theme': {
        'at': 1,
        'data': {
          'v': 1,
          'use': 'th-aaaaaaaa',
          'items': {
            'th-aaaaaaaa': {'name': 'inn', 'status': 'ready'},
          },
        },
      },
      'rt-theme-th-aaaaaaaa': {
        'at': 1,
        'data': {
          'v': 1,
          'id': 'th-aaaaaaaa',
          'config': {'v': 1},
          'files': _files,
        },
      },
    };
  }

  @override
  Future<Object?> doc(String name) async {
    for (final MapEntry(:key, :value) in _files.entries) {
      if (name == 'hfb-aaaaaaaa-${'${value['sha256']}'.substring(0, 16)}-0') {
        return {'data': base64Encode(utf8.encode(key.replaceAll('.webp', '')))};
      }
    }
    return null;
  }
}

class _Heard extends ChangeNotifier {
  void say() => notifyListeners();
}

void main() {
  late Directory tmp;
  late MainState s;
  late _Api api;
  late _Heard heard;
  late List<String> online;
  late CharTableCache cache;
  _Center? center;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('char_entry');
    s = MainState(hub: null, data: DataDir('${tmp.path}/data'), prefs: UiPrefs(), port: FakeSessionPort());
    api = _Api();
    heard = _Heard();
    online = ['m1'];
    center = null;
    cache = CharTableCache(Directory('${tmp.path}/char-table'));
    charTableShowUnfound = false;
  });
  tearDown(() {
    charTableEntry.value?.dispose();
    charTableEntry.value = null;
    deskRtKnightsOpen.value = null;
    charTableShowUnfound = false;
    heard.dispose();
    s.dispose();
    tmp.deleteSync(recursive: true);
  });

  /// The entry as iOS makes it; its page a stand-in.
  CharTableEntry entry() {
    final e = CharTableEntry(
      heard: heard,
      sync: CharTableSync(api: api, cache: cache, online: () => online, center: () => center),
      page: (_) => const Scaffold(body: Text('the character table', key: Key('fake-char-table-page'))),
    );
    charTableEntry.value = e;
    return e;
  }

  /// The entry made and its first look done, out of the test's fake time (the look reads files).
  Future<CharTableEntry> made(WidgetTester tester) async => (await tester.runAsync(() async {
        final e = entry();
        await e.find();
        return e;
      }))!;

  /// The needs-you list, as on an iPad (or a computer): not the phone form.
  Future<void> needs(WidgetTester tester) async {
    tester.view.physicalSize = const Size(1000, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(wrap(SizedBox(
      width: 1000,
      height: 1400,
      child: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
    )));
    s.toggleCorner(Corner.needs);
    await tester.pump();
  }

  /// The chat list, as on an iPhone.
  Future<PhoneNav> chats(WidgetTester tester) async {
    final nav = PhoneNav(s);
    addTearDown(nav.dispose);
    await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(
            body: ChatListPage(state: s, nav: nav, source: FakeSource([h('a', 0), h('b', 1)]), refresh: const Duration(hours: 1)))));
    await tester.pump();
    await tester.pump();
    return nav;
  }

  final knightsPad = find.byKey(const Key('needs-char-table'));
  final canvas = find.byKey(const Key('needs-roundtable'));
  final knightsPhone = find.byKey(const Key('chat-char-table'));

  group('on an iPhone or iPad', () {
    testWidgets('no row until an export is found', (tester) async {
      final e = await made(tester);
      expect(api.asked, ['m1']);
      expect(charTableShown(e.sync), isFalse);
      await needs(tester);
      expect(canvas, findsOneWidget);
      expect(knightsPad, findsNothing);
      await chats(tester);
      expect(find.byKey(const Key('everyone-row')), findsOneWidget);
      expect(knightsPhone, findsNothing);
    });

    testWidgets('a row once one is found: on an iPad in the needs-you list above 「圆桌画布 ›」, and it opens the page',
        (tester) async {
      api.export = _export;
      await needs(tester);
      expect(knightsPad, findsNothing);
      final e = await made(tester);
      expect(charTableShown(e.sync), isTrue);
      await tester.pump();
      expect(knightsPad, findsOneWidget);
      expect(find.descendant(of: knightsPad, matching: find.text('圆桌骑士 ›')), findsOneWidget);
      expect(find.descendant(of: canvas, matching: find.text('圆桌画布 ›')), findsOneWidget);
      expect(tester.getTopLeft(knightsPad).dy, lessThan(tester.getTopLeft(canvas).dy));
      await tester.tap(knightsPad);
      await tester.pumpAndSettle();
      expect(s.corner, isNull);
      expect(find.byKey(const Key('fake-char-table-page')), findsOneWidget);
    });

    testWidgets('a row once one is found: on an iPhone at the top of the chat list, above 大群, and it opens the page',
        (tester) async {
      api.export = _export;
      await made(tester);
      await chats(tester);
      expect(knightsPhone, findsOneWidget);
      expect(find.descendant(of: knightsPhone, matching: find.text('圆桌骑士')), findsOneWidget);
      expect(tester.getTopLeft(knightsPhone).dy, lessThan(tester.getTopLeft(find.byKey(const Key('everyone-row'))).dy));
      await tester.tap(knightsPhone);
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('fake-char-table-page')), findsOneWidget);
    });

    testWidgets('a cached index alone shows the row', (tester) async {
      await tester.runAsync(() => cache.commit(_export, from: 'm1', at: DateTime(2026, 12, 29)));
      online = [];
      final e = entry();
      expect(e.sync.from, isNull);
      expect(charTableShown(e.sync), isTrue);
      await needs(tester);
      expect(knightsPad, findsOneWidget);
    });

    testWidgets('debug builds show it with nothing found', (tester) async {
      charTableShowUnfound = true;
      online = [];
      entry();
      await needs(tester);
      expect(knightsPad, findsOneWidget);
    });

    test('looks again when a device comes online, not on every change', () async {
      online = [];
      final e = entry();
      heard.say();
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(api.asked, isEmpty);
      online = ['m1'];
      heard.say();
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(api.asked, ['m1']);
      heard.say();
      online = ['m1'];
      heard.say();
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(api.asked, ['m1']);
      online = ['m1', 'm2'];
      heard.say();
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(api.asked, ['m1', 'm1', 'm2']);
      expect(e.shown, isFalse);
    });
  });

  group('with a center service', () {
    /// Until [test] holds, a second at most.
    Future<void> until(bool Function() test) async {
      for (var i = 0; i < 100 && !test(); i++) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
      }
    }

    testWidgets('no computer online, a theme there: the row is there', (tester) async {
      online = [];
      center = _Center();
      await needs(tester);
      expect(knightsPad, findsNothing);
      await tester.runAsync(() async {
        final e = entry();
        await until(() => e.shown);
      });
      await tester.pump();
      expect(knightsPad, findsOneWidget);
      expect(api.asked, isEmpty);
      await chats(tester);
      expect(knightsPhone, findsOneWidget);
    });

    test('looks when the app starts, and again each time the center service is connected, not on every change', () async {
      online = [];
      final e = entry();
      heard.say();
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(e.shown, isFalse);
      final c = center = _Center();
      heard.say();
      heard.say();
      await until(() => e.shown);
      expect(e.shown, isTrue);
      heard.say();
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(c.looks, 1);
      center = null;
      heard.say();
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(e.shown, isTrue, reason: 'what is kept here stays');
      center = c;
      heard.say();
      await until(() => c.looks == 2);
      expect(c.looks, 2);
      expect(api.asked, isEmpty);
    });

    test('connected while the first look still waits for a computer: it is asked after that', () async {
      final held = api.held = Completer<void>();
      final e = entry();
      await until(() => api.asked.isNotEmpty);
      final c = center = _Center();
      heard.say();
      await Future<void>.delayed(const Duration(milliseconds: 50));
      expect(c.looks, 0);
      held.complete();
      await until(() => e.shown);
      expect(e.shown, isTrue);
      expect(c.looks, 1);
    });

    test('put away while a look runs: nothing is told', () async {
      online = [];
      center = _Center();
      final e = entry();
      var told = 0;
      e.addListener(() => told++);
      charTableEntry.value = null;
      e.dispose();
      await Future<void>.delayed(const Duration(milliseconds: 100));
      expect(told, 0);
    });
  });

  group('on a computer', () {
    testWidgets('no row while nothing opens it; set, it shows above 「圆桌画布 ›」 and a tap calls it', (tester) async {
      await needs(tester);
      expect(canvas, findsOneWidget);
      expect(knightsPad, findsNothing);
      var opened = 0;
      deskRtKnightsOpen.value = () => opened++;
      await tester.pump();
      expect(knightsPad, findsOneWidget);
      expect(tester.getTopLeft(knightsPad).dy, lessThan(tester.getTopLeft(canvas).dy));
      await tester.tap(knightsPad);
      await tester.pump();
      expect(opened, 1);
      expect(s.corner, isNull);
      deskRtKnightsOpen.value = null;
      s.toggleCorner(Corner.needs);
      await tester.pump();
      expect(knightsPad, findsNothing);
    });
  });

  test("iOS's cache is Application Support/rapp/char-table, kept out of backups once it is made", () async {
    const channel = MethodChannel('test/char-entry-backup');
    final calls = <MethodCall>[];
    final m = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    m.setMockMethodCallHandler(channel, (c) async => calls.add(c));
    addTearDown(() => m.setMockMethodCallHandler(channel, null));
    final c = charTableCacheOf('${tmp.path}/rapp', IosChannel(channel));
    expect(c.root.path, '${tmp.path}/rapp/char-table');
    expect(calls, isEmpty);
    await c.commit(_export, from: 'm1', at: DateTime(2026, 12, 29));
    expect(calls.map((c) => [c.method, c.arguments]), [
      ['excludeFromBackup', {'path': '${tmp.path}/rapp/char-table'}],
    ]);
  });

  test("Android's cache is <files>/rapp/char-table (the app keeps no backups: allowBackup is false)", () async {
    final c = charTableCacheAt('${tmp.path}/rapp');
    expect(c.root.path, '${tmp.path}/rapp/char-table');
    expect(c.noBackup, isNull);
  });

  test('the words are there in en, zh and ja', () {
    final en = lookupChatL10n(const Locale('en')), zh = lookupChatL10n(const Locale('zh')), ja = lookupChatL10n(const Locale('ja'));
    expect([en.charTable, zh.charTable, ja.charTable], ['Round table knights', '圆桌骑士', '円卓の騎士']);
    expect([en.rtTitle, zh.rtTitle, ja.rtTitle], ['Round table canvas', '圆桌画布', '円卓キャンバス']);
  });
}
