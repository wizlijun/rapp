// 取到本机的文件 on a computer, a tablet and the phone, and its row in the settings (session-resources spec §6.5, §16).
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/files/from_list.dart';
import 'package:rapp/files/from_store.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/files_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/phone/widgets.dart' show phoneTap, phoneWhen;
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/share_link_doc.dart';
import 'package:rapp/term/files_api.dart' show FilesApi;
import 'package:rapp/term/link_api.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/resources_tab.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/view/doc_actions.dart';
import 'package:rapp/view/reader.dart' show readerHere, readerView;
import 'package:rapp/view/show_copy.dart' show textEditor;

import '../fakes.dart';

/// Makes links and remembers whom it was asked for what; nothing else is asked of it here.
class _Links extends Fake implements FilesApi, LinkApi {
  final calls = <(String, String?, String)>[];
  @override
  Future<Linked> link(String device, {String? term, required String path, required Map<String, Object> settings}) async {
    calls.add((device, term, path));
    return const Linked('https://s.example/x');
  }
}

class _Store implements FromStore {
  List<FromFile> files = [];

  /// What clearing does not delete.
  List<FromFile> stay = [];
  var lists = 0, clears = 0, deletes = true;
  final deleted = <FromFile>[];

  /// When set, a read is answered by the test.
  Completer<List<FromFile>>? held;

  @override
  String get dataRoot => throw UnimplementedError();
  @override
  Future<List<FromFile>> list() {
    lists++;
    return held?.future ?? Future.value(List.of(files));
  }

  @override
  Future<int> bytes() async => files.fold<int>(0, (n, f) => n + f.size);
  @override
  Future<bool> delete(FromFile f) async {
    deleted.add(f);
    return deletes && files.remove(f);
  }

  @override
  Future<({int freed, bool left})> clear({DateTime? now}) async {
    clears++;
    final n = await bytes();
    files = [...stay];
    return (freed: n - await bytes(), left: stay.isNotEmpty);
  }
}

void main() {
  late Directory tmp;
  late MainState s;
  late _Store store;
  late List<String> opened, shown;
  late bool opens;
  late List<MethodCall> native;

  /// Who the app asks for files and links; null: as on the machine.
  FilesApi? files;
  final saved = caps;
  final at = DateTime(2026, 12, 8, 9, 5);

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('from_list_test');
    store = _Store();
    opened = [];
    shown = [];
    opens = true;
    native = [];
    files = null;
    caps = PlatformCaps.forOs('macos');
  });
  tearDown(() async {
    caps = saved;
    s.dispose();
    for (var i = 0; i < 10; i++) {
      try {
        if (tmp.existsSync()) tmp.deleteSync(recursive: true);
        break;
      } on FileSystemException {
        await Future<void>.delayed(const Duration(milliseconds: 50));
      }
    }
  });

  /// A file that is really there, got [ago] minutes before [at].
  FromFile file(String name, {String device = '111', int ago = 0, String? source = '', int size = 2048, bool there = true}) {
    final path = '${tmp.path}/$device-$name';
    if (there) File(path).writeAsStringSync('text');
    return FromFile(
        device: device, path: path, source: source == '' ? '/w/$name' : source, at: at.subtract(Duration(minutes: ago)), size: size);
  }

  Future<void> boot(WidgetTester tester) async {
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('rapp/ios'), (c) async {
      native.add(c);
      return null;
    });
    addTearDown(
        () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(const MethodChannel('rapp/ios'), null));
    final t = FakeTransport();
    final hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await tester.pump();
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), files: files);
  }

  Future<void> show(WidgetTester tester, {bool phone = false, Size size = const Size(700, 2000), double scale = 1, Widget? child}) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await boot(tester);
    final list = child ??
        FromList(
          state: s,
          phone: phone,
          store: store,
          openLocal: (p) async {
            opened.add(p);
            return opens;
          },
          reveal: (p) async {
            shown.add(p);
            return true;
          },
        );
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (c, child) => MediaQuery(data: MediaQuery.of(c).copyWith(textScaler: TextScaler.linear(scale)), child: child!),
      home: Scaffold(body: phone ? ControlMetrics(minHeight: phoneTap, gap: 12, child: list) : list),
    ));
    await tester.pumpAndSettle();
  }

  Future<void> press(WidgetTester tester, FromFile f, String what) async {
    await tester.tap(find.byKey(Key('from-$what-${f.path}')));
    await tester.pumpAndSettle();
  }

  double y(WidgetTester tester, FromFile f) => tester.getTopLeft(find.byKey(Key('from-${f.path}'))).dy;

  testWidgets('by device, each with its name or its id, in the order of the store', (tester) async {
    final a = file('a.md'), b = file('b.md', device: '999', ago: 1), c = file('c.png', ago: 2, source: null, size: 5);
    store.files = [a, b, c];
    await show(tester);
    expect(find.text('取到本机的文件'), findsOneWidget);
    expect(tester.widget<Text>(find.byKey(const Key('from-device-111'))).data, 'mini');
    expect(tester.widget<Text>(find.byKey(const Key('from-device-999'))).data, '999');
    expect([y(tester, a) < y(tester, c), y(tester, c) < y(tester, b)], [true, true]);
    String when(FromFile f) => phoneWhen(f.at.millisecondsSinceEpoch ~/ 1000, DateTime.now());
    for (final (f, words) in [
      (a, ['111-a.md', '/w/a.md', 'mini · ${when(a)} · 2 KB']),
      (b, ['999-b.md', '/w/b.md', '999 · ${when(b)} · 2 KB']),
      (c, ['111-c.png', '送来的', 'mini · ${when(c)} · 5 B']),
    ]) {
      for (final w in words) {
        expect(find.descendant(of: find.byKey(Key('from-${f.path}')), matching: find.text(w)), findsOneWidget, reason: w);
      }
    }
    expect(find.text('分享'), findsNothing);
    expect(find.text('显示位置'), findsNWidgets(3));
  });

  testWidgets('nothing here', (tester) async {
    await show(tester);
    expect(find.text('还没有从别的设备取来的文件'), findsOneWidget);
  });

  testWidgets('100 of a device, then the rest when asked for', (tester) async {
    store.files = [
      for (var i = 0; i < 130; i++) file('$i.md', ago: i, there: false),
      for (var i = 0; i < 100; i++) file('$i.md', device: '999', ago: 200 + i, there: false),
    ];
    await show(tester, size: const Size(700, 60000));
    expect(find.text('打开'), findsNWidgets(200));
    expect(find.byKey(const Key('from-more-999')), findsNothing);
    await tester.tap(find.text('还有 30 个'));
    await tester.pumpAndSettle();
    expect(find.text('打开'), findsNWidgets(230));
    expect(find.textContaining('还有'), findsNothing);
  });

  testWidgets('read when it comes on show and when the files may have changed, the last read counts', (tester) async {
    await show(tester);
    expect(store.lists, 1);
    await tester.pump(const Duration(hours: 1));
    expect(store.lists, 1);
    final slow = store.held = Completer();
    s.copiesChanged();
    store.held = null;
    final a = file('a.md');
    store.files = [a];
    s.copiesChanged();
    await tester.pumpAndSettle();
    slow.complete([]);
    await tester.pumpAndSettle();
    expect(store.lists, 3);
    expect(find.byKey(Key('from-${a.path}')), findsOneWidget);
  });

  testWidgets('a computer opens with the system, and only shows what could run', (tester) async {
    final a = file('a.md'), run = file('x.command');
    store.files = [a, run];
    await show(tester);
    // The bit of the file is looked up on the disk.
    Future<void> real(FromFile f, String what) async {
      await tester.runAsync(() async {
        await tester.tap(find.byKey(Key('from-$what-${f.path}')));
        await Future<void>.delayed(const Duration(milliseconds: 50));
      });
      await tester.pumpAndSettle();
    }

    await real(a, 'open');
    expect([opened, shown, s.hint], [[a.path], isEmpty, '']);
    await real(run, 'open');
    expect([opened, shown, s.hint], [[a.path], [run.path], '这个文件能运行，没有直接打开']);
    await press(tester, a, 'reveal');
    expect(shown, [run.path, a.path]);
    opens = false;
    // No app has it: text goes to the text editor.
    final edited = <String>[];
    final saved = textEditor;
    textEditor = (p) async {
      edited.add(p);
      return true;
    };
    addTearDown(() => textEditor = saved);
    await real(a, 'open');
    if (Platform.isMacOS || Platform.isWindows) {
      expect(edited, [a.path]);
    } else {
      expect([edited, shown, s.hint], [isEmpty, [run.path, a.path, a.path], '这个格式打不开，已在文件夹里显示，可以另存到别处']);
    }
  });

  testWidgets('a tablet or phone opens it in the app and says from when it is', (tester) async {
    caps = PlatformCaps.forOs('ios');
    final made = <Object?>[];
    readerHere = true;
    readerView = (params, created) {
      made.add(params['path']);
      return const SizedBox.expand();
    };
    final a = file('a.md'), sent = file('b.txt', source: null), pdf = file('c.pdf');
    store.files = [a, sent, pdf];
    await show(tester);
    expect(find.text('显示位置'), findsNothing);
    for (final (f, words) in [(a, '这是 12月8日 09:05 取的'), (sent, '这是 12月8日 09:05 送来的')]) {
      await tester.tap(find.byKey(Key('from-open-${f.path}')));
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      // Markdown and text are the reader's (built-in browser spec §10, segment 1), which says from when it is.
      expect((made.last, find.text(words).evaluate().length), (f.path, 1));
      await tester.tap(find.byKey(DocAction.back.key));
      await tester.pumpAndSettle();
    }
    await press(tester, pdf, 'open');
    // The hub can have the device make a link: 分享 is a menu.
    await press(tester, a, 'share');
    await tester.tap(find.byKey(const Key('share-file')));
    await tester.pumpAndSettle();
    expect([for (final c in native) c.method], ['openFile', 'share']);
  });

  group('分享外链', () {
    late _Links links;
    setUp(() {
      links = _Links();
      files = links;
    });

    Future<void> ready(WidgetTester tester) async {
      tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (c) async => null);
      addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
      s.shareLinkDoc.set(base: 'https://s.example', key: 'k', expiry: ShareExpiry.d30);
    }

    testWidgets('on a phone a copy asks the device it came from, by its path there', (tester) async {
      caps = PlatformCaps.forOs('ios');
      final a = file('a.md');
      store.files = [a];
      await show(tester, phone: true);
      await ready(tester);
      await press(tester, a, 'share');
      expect(find.text('分享文件'), findsOneWidget);
      await tester.tap(find.byKey(const Key('share-link')));
      await tester.pumpAndSettle();
      expect(links.calls, [('111', null, '/w/a.md')]);
      expect(find.text('链接已复制，30 天后失效'), findsOneWidget);
      expect(native, isEmpty, reason: 'the file itself is not shared');
      await press(tester, a, 'share');
      await tester.tap(find.byKey(const Key('share-file')));
      await tester.pumpAndSettle();
      expect([for (final c in native) c.method], ['share']);
    });

    testWidgets('a copy sent here, or from a device not known or out of reach, is only shared', (tester) async {
      caps = PlatformCaps.forOs('ios');
      final sent = file('a.md', source: null), unknown = file('b.md', device: '999');
      store.files = [sent, unknown];
      await show(tester, phone: true);
      await ready(tester);
      for (final f in [sent, unknown]) {
        await press(tester, f, 'share');
        expect(find.byKey(const Key('share-link')), findsNothing);
      }
      expect([for (final c in native) c.method], ['share', 'share']);
      expect(links.calls, isEmpty);
    });

    testWidgets('a computer has 显示位置 and 分享外链 under 分享, for a file a link can be made of', (tester) async {
      final a = file('a.md'), pdf = file('c.pdf'), sent = file('b.md', source: null);
      store.files = [a, pdf, sent];
      await show(tester);
      await ready(tester);
      for (final f in [pdf, sent]) {
        expect(find.byKey(Key('from-share-${f.path}')), findsNothing);
        expect(find.byKey(Key('from-reveal-${f.path}')), findsOneWidget);
      }
      expect(find.byKey(Key('from-reveal-${a.path}')), findsNothing);
      await press(tester, a, 'share');
      await tester.tap(find.byKey(const Key('share-file')));
      await tester.pumpAndSettle();
      expect(shown, [a.path], reason: 'the first item is 显示位置');
      await press(tester, a, 'share');
      expect(find.text('显示位置'), findsNWidgets(3));
      await tester.tap(find.byKey(const Key('share-link')));
      await tester.pumpAndSettle();
      expect(links.calls, [('111', null, '/w/a.md')]);
    });

    testWidgets('the page a copy opens on asks the same', (tester) async {
      caps = PlatformCaps.forOs('ios');
      readerHere = true;
      readerView = (params, created) => const SizedBox.expand();
      final a = file('a.md');
      store.files = [a];
      await show(tester, phone: true);
      await ready(tester);
      await tester.tap(find.byKey(Key('from-open-${a.path}')));
      await tester.pump();
      await tester.pump(const Duration(seconds: 1));
      await tester.tap(find.byKey(DocAction.share.key));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('share-link')));
      await tester.pumpAndSettle();
      expect(links.calls, [('111', null, '/w/a.md')]);
    });
  });

  testWidgets('deleting asks first', (tester) async {
    final a = file('a.md'), b = file('b.md', ago: 1);
    store.files = [a, b];
    await show(tester);
    await press(tester, a, 'delete');
    expect(find.text('删掉本机这一份？'), findsOneWidget);
    await tester.tap(find.byKey(const Key('from-cancel')));
    await tester.pumpAndSettle();
    expect(store.deleted, isEmpty);
    await press(tester, a, 'delete');
    await tester.tap(find.byKey(const Key('from-ok')));
    await tester.pumpAndSettle();
    expect(store.deleted, [a]);
    expect(find.byKey(Key('from-${a.path}')), findsNothing);
    store.deletes = false;
    await press(tester, b, 'delete');
    await tester.tap(find.byKey(const Key('from-ok')));
    await tester.pumpAndSettle();
    expect((find.byKey(Key('from-${b.path}')).evaluate().length, s.hint), (1, '没有删掉'));
  });

  testWidgets('one that went in the meantime: the person is told, and it is no longer listed', (tester) async {
    for (final os in ['macos', 'ios']) {
      caps = PlatformCaps.forOs(os);
      final a = file('a.md', there: false);
      store.files = [a];
      await show(tester, phone: os == 'ios');
      store.files = [];
      await press(tester, a, 'open');
      os == 'ios' ? expect(find.text('文件已经不在了'), findsOneWidget) : expect(s.hint, '文件已经不在了');
      expect(find.byKey(Key('from-${a.path}')), findsNothing);
      await tester.pumpWidget(const SizedBox());
      if (os == 'macos') s.dispose();
    }
    expect([opened, native], [isEmpty, isEmpty]);
  });

  for (final (size, scale) in [(const Size(390, 844), 1.0), (const Size(844, 390), 1.0), (const Size(320, 568), 2.0)]) {
    testWidgets('on a phone of $size, letters x$scale', (tester) async {
      caps = PlatformCaps.forOs('ios');
      final a = file('a-long-name-without-end-${'x' * 80}.md', source: '/w/${'directory/' * 20}a.md');
      store.files = [a];
      await show(tester, phone: true, size: size, scale: scale);
      expect(tester.takeException(), isNull);
      for (final what in ['open', 'share', 'delete']) {
        final b = find.byKey(Key('from-$what-${a.path}'));
        await tester.ensureVisible(b);
        expect(tester.getSize(b).height, greaterThanOrEqualTo(phoneTap));
      }
      await press(tester, a, 'delete');
      expect(tester.takeException(), isNull);
      expect(tester.getSize(find.byKey(const Key('from-ok'))).height, greaterThanOrEqualTo(phoneTap));
    });
  }

  testWidgets('settings: what they take up, and 清空 after a question', (tester) async {
    store.files = [file('a.md', size: 3 * 1024 * 1024)];
    await boot(tester);
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(body: FromSizeRow(state: s, style: const TextStyle(), store: store)),
    ));
    await tester.pumpAndSettle();
    expect(find.text('取到本机的文件 · 3.0 MB'), findsOneWidget);
    final clear = find.byKey(const Key('from-clear'));
    for (final ok in [false, true]) {
      await tester.tap(clear);
      await tester.pumpAndSettle();
      expect(find.text('清空取来和送来的文件？原设备上的不动'), findsOneWidget);
      await tester.tap(find.byKey(Key(ok ? 'from-ok' : 'from-cancel')));
      await tester.pumpAndSettle();
      expect(store.clears, ok ? 1 : 0);
    }
    expect(find.text('取到本机的文件 · 0 B'), findsOneWidget);
    expect(tester.widget<RappButton>(clear).onPressed, isNull);
    store.files = [file('b.md')];
    s.copiesChanged();
    await tester.pumpAndSettle();
    expect(find.text('取到本机的文件 · 2 KB'), findsOneWidget);
  });

  testWidgets('settings: the previews count in what they take up', (tester) async {
    final tmp = Directory.systemTemp.createTempSync('from_row_test');
    addTearDown(() => tmp.deleteSync(recursive: true));
    File('${tmp.path}/files/from/1/d/a.png')
      ..createSync(recursive: true)
      ..writeAsBytesSync([1, 2, 3]);
    File('${tmp.path}/files/previews/1/d/a.png.jpg')
      ..createSync(recursive: true)
      ..writeAsBytesSync([1, 2, 3, 4, 5]);
    await boot(tester);
    await tester.runAsync(() async {
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(body: FromSizeRow(state: s, style: const TextStyle(), store: FromStore(tmp.path))),
      ));
      await Future<void>.delayed(const Duration(milliseconds: 500));
      await tester.pump();
    });
    expect(find.text('取到本机的文件 · 8 B'), findsOneWidget);
  });

  testWidgets('settings: 清空 says when something stayed', (tester) async {
    for (final phone in [false, true]) {
      store.files = store.stay = [];
      await boot(tester);
      await tester.pumpWidget(MaterialApp(
        theme: themeDataFor(RappTheme.matrix),
        home: Scaffold(body: FromSizeRow(state: s, style: const TextStyle(), phone: phone, store: store)),
      ));
      for (final stays in [false, true]) {
        final a = file('a.md');
        store.files = [a, file('b.md')];
        store.stay = [if (stays) a];
        s.copiesChanged();
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('from-clear')));
        await tester.pumpAndSettle();
        await tester.tap(find.byKey(const Key('from-ok')));
        await tester.pumpAndSettle();
        expect(find.text('取到本机的文件 · ${stays ? '2 KB' : '0 B'}'), findsOneWidget);
        const words = '有些文件没有删掉';
        expect([s.hint, find.text(words).evaluate().length], [stays && !phone ? words : '', stays && phone ? 1 : 0]);
      }
      await tester.pumpWidget(const SizedBox());
      if (!phone) s.dispose();
    }
  });

  /// From the disk, by the pages themselves.
  Future<void> fromDisk(WidgetTester tester, Finder f) async {
    for (var i = 0; i < 100 && f.evaluate().isEmpty; i++) {
      await tester.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 20)));
      await tester.pump();
    }
    expect(f, findsOneWidget);
  }

  testWidgets('the 资源 tab and the phone page show those in the data root, also once it has moved', (tester) async {
    for (final (root, name) in [('one', 'a.md'), ('two', 'b.md')]) {
      File('${tmp.path}/$root/files/from/111/w/$name').createSync(recursive: true);
    }
    for (final phone in [false, true]) {
      await boot(tester);
      s.data = DataDir('${tmp.path}/one');
      final nav = PhoneNav(s);
      tester.view.physicalSize = const Size(700, 2400);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.runAsync(() => tester.pumpWidget(MaterialApp(
            theme: themeDataFor(RappTheme.matrix),
            home: Scaffold(body: phone ? FilesPage(state: s, nav: nav) : ResourcesTab(state: s)),
          )));
      await fromDisk(tester, find.text('/w/a.md'));
      await tester.runAsync(() async => s.relocate(DataDir('${tmp.path}/two')));
      await fromDisk(tester, find.text('/w/b.md'));
      expect(find.text('/w/a.md'), findsNothing);
      await tester.pumpWidget(const SizedBox());
      nav.dispose();
      if (!phone) s.dispose();
    }
  });
}
