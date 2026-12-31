// The character table's page (iOS spec §10, §11, §14; plan Tasks 12 and 13): sideways on an iPhone while it is on top,
// the web view of rapp/char-table in the app's language, a seat's chat over half a pad's window or pushed on a phone,
// and a way back when the page broke.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/char_table_controller.dart';
import 'package:rapp/char_table/char_table_pane.dart';
import 'package:rapp/char_table/char_table_page.dart';
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/l10n/language.dart';
import 'package:rapp/ui/tokens.dart';

import '../roundtable/fake_rt.dart';
import 'fake_char_table.dart';

const _sideways = ['DeviceOrientation.landscapeLeft', 'DeviceOrientation.landscapeRight'];

void main() {
  late FakeCharTablePane pane;
  late FakeSync sync;
  late FakeChat chat;
  late List<List<String>> turns;

  setUp(() {
    pane = FakeCharTablePane();
    sync = FakeSync();
    chat = FakeChat([hostJson('a', 0), hostJson('b', 1)]);
    turns = [];
  });

  Future<NavigatorState> open(WidgetTester tester, {required bool pad, bool withChat = true}) async {
    tester.view.physicalSize = pad ? const Size(1200, 800) : const Size(844, 390);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'SystemChrome.setPreferredOrientations') turns.add([...(call.arguments as List).cast<String>()]);
      return null;
    });
    addTearDown(() => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    final nav = GlobalKey<NavigatorState>();
    await tester.pumpWidget(MaterialApp(
      navigatorKey: nav,
      theme: themeDataFor(RappTheme.matrix),
      home: const Scaffold(body: Text('home')),
    ));
    nav.currentState!.push(MaterialPageRoute<void>(
      builder: (_) => CharTablePage(
        pad: pad,
        make: () => CharTableController(
            source: chat, metrics: () async => const MetricBoard(), pane: pane, sync: sync, pad: pad),
        chat: withChat
            ? (context, device, host, {required onClose, required over}) => Column(children: [
                  Text('chat $device', key: Key('chat-$device')),
                  TextButton(key: const Key('chat-close'), onPressed: onClose, child: const Text('x')),
                ])
            : null,
      ),
    ));
    await tester.pumpAndSettle();
    pane.say(const CharTableReady());
    await tester.pump();
    return nav.currentState!;
  }

  testWidgets('on a phone the page asks for landscape and releases it with [] when covered or left, and asks again when '
      'back on top', (tester) async {
    final nav = await open(tester, pad: false);
    expect(turns, [_sideways]);
    nav.push(MaterialPageRoute<void>(builder: (_) => const Scaffold(body: Text('over'))));
    await tester.pumpAndSettle();
    expect(turns.last, isEmpty, reason: 'covered: let go, nothing forced');
    expect(pane.callsOf('visible').last, false);
    nav.pop();
    await tester.pumpAndSettle();
    expect(turns.last, _sideways);
    expect(pane.callsOf('visible').last, true);
    nav.pop();
    await tester.pumpAndSettle();
    expect(turns.last, isEmpty, reason: 'left');
    expect(turns, hasLength(4));
    expect(pane.closed, isTrue);
  });

  testWidgets('on a pad it leaves orientation alone', (tester) async {
    final nav = await open(tester, pad: true);
    nav.push(MaterialPageRoute<void>(builder: (_) => const Scaffold(body: Text('over'))));
    await tester.pumpAndSettle();
    expect(pane.callsOf('visible').last, false, reason: 'covered all the same');
    nav.pop();
    await tester.pumpAndSettle();
    nav.pop();
    await tester.pumpAndSettle();
    expect(turns, isEmpty);
  });

  testWidgets('the app going to the background stops the table', (tester) async {
    await open(tester, pad: true);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.hidden);
    await tester.pump();
    expect(pane.callsOf('visible').last, false);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.resumed);
    await tester.pump();
    expect(pane.callsOf('visible').last, true);
  });

  test('the view is rapp/char-table with the app\'s language', () {
    currentLanguageForTest = AppLanguage.ja;
    addTearDown(() => currentLanguageForTest = null);
    final p = ChannelCharTablePane();
    final v = p.view();
    expect(v, isA<UiKitView>());
    final ui = v as UiKitView;
    expect(ui.viewType, 'rapp/char-table');
    expect(ui.creationParams, {'id': p.id, 'lang': 'ja'});
    expect(ChannelCharTablePane().id, isNot(p.id));
  });

  test('on Android the view is an AndroidView of rapp/char-table, with the same params', () {
    currentLanguageForTest = AppLanguage.zh;
    charTableOnAndroid = true;
    addTearDown(() {
      currentLanguageForTest = null;
      charTableOnAndroid = false;
    });
    final p = ChannelCharTablePane();
    final v = p.view();
    expect(v, isA<AndroidView>());
    final a = v as AndroidView;
    expect(a.viewType, 'rapp/char-table');
    expect(a.creationParams, {'id': p.id, 'lang': 'zh'});
  });

  test("the page's own address: rapp-chars://table/ on iOS, a made-up http one on Android (no custom scheme there)", () {
    expect(charTableBase, 'rapp-chars://table/');
    charTableOnAndroid = true;
    addTearDown(() => charTableOnAndroid = false);
    expect(charTableBase, 'http://table.rapp-chars.invalid/');
    expect(charTableAndroidBase, 'http://table.rapp-chars.invalid/');
  });

  test('a tablet is a window whose shortest side is 600 or more, as the phone form has it', () {
    expect(charTablePadOf(const Size(1280, 800)), isTrue);
    expect(charTablePadOf(const Size(800, 1280)), isTrue);
    expect(charTablePadOf(const Size(960, 600)), isTrue);
    expect(charTablePadOf(const Size(840, 900)), isTrue, reason: 'a fold open');
    expect(charTablePadOf(const Size(400, 900)), isFalse, reason: 'a fold shut');
    expect(charTablePadOf(const Size(915, 412)), isFalse, reason: 'a phone sideways');
  });

  test("the shell's events are read as the page's", () {
    expect(charTableEventOf({'what': 'ready'}), const CharTableReady());
    expect(charTableEventOf({'what': 'do', 'url': 'rapp-do:open?key=seat%3A183996212'}), const CharTableOpen('seat:183996212'));
    expect(charTableEventOf({'what': 'do', 'url': 'rapp-do:open?key=summary'}), const CharTableOpen('summary'));
    expect(charTableEventOf({'what': 'do', 'url': 'rapp-do:place?key=summary'}), isNull);
    expect(charTableEventOf({'what': 'do', 'url': 'https://x/open?key=summary'}), isNull);
    expect(charTableEventOf({'what': 'do', 'url': 'rapp-do:open'}), isNull);
    expect(charTableEventOf({'what': 'failed'}), const CharTableFailed());
    expect(charTableEventOf({'what': 'power', 'lowPower': true, 'thermal': 'fair'}),
        const CharTablePowerChanged(lowPower: true, thermal: 'fair'));
    expect(charTableEventOf({'what': 'power'}), const CharTablePowerChanged(lowPower: false, thermal: 'nominal'));
    expect(charTableEventOf({'what': 'later'}), isNull);
  });

  testWidgets('on a pad the chat slides over half the window and the others dim', (tester) async {
    await open(tester, pad: true);
    pane.say(const CharTableOpen('seat:a'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('chat-a')), findsOneWidget);
    final panel = tester.getRect(find.byKey(const Key('char-table-chat')));
    expect(panel.width, 600);
    expect(panel.right, 1200);
    expect(pane.callsOf('focus'), ['a']);
    expect(find.byKey(const ValueKey(('fake-char-table', 0))), findsOneWidget, reason: 'the table is still there');
    expect(turns, isEmpty);
    // Another seat while it is open: that one's chat.
    pane.say(const CharTableOpen('seat:b'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('chat-b')), findsOneWidget);
    expect(find.byKey(const Key('chat-a')), findsNothing);
    expect(pane.callsOf('focus'), ['a', 'b']);
    await tester.tap(find.byKey(const Key('chat-close')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('char-table-chat')), findsNothing);
    expect(pane.callsOf('focus').last, isNull);
  });

  testWidgets('on a phone it is pushed', (tester) async {
    await open(tester, pad: false);
    pane.say(const CharTableOpen('seat:a'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('chat-a')), findsOneWidget);
    expect(find.byKey(const Key('char-table-chat')), findsNothing, reason: 'a page of its own, not over the table');
    expect(turns.last, isEmpty, reason: 'the lock is let go while the chat is on top');
    expect(pane.callsOf('visible').last, false);
    expect(pane.callsOf('focus'), isEmpty);
    await tester.tap(find.byKey(const Key('chat-close')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('chat-a')), findsNothing);
    expect(turns.last, _sideways, reason: 'locked again on return');
    expect(pane.callsOf('visible').last, true);
  });

  testWidgets('a seat opens nothing while there is no chat', (tester) async {
    await open(tester, pad: true, withChat: false);
    pane.say(const CharTableOpen('seat:a'));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('char-table-chat')), findsNothing);
  });

  testWidgets('a page that broke says so, and a tap makes it again', (tester) async {
    await open(tester, pad: true);
    expect(find.byKey(const Key('char-table-failed')), findsNothing);
    pane.say(const CharTableFailed());
    await tester.pump();
    expect(find.byKey(const Key('char-table-failed')), findsOneWidget);
    await tester.tap(find.byKey(const Key('char-table-failed')));
    await tester.pump();
    expect(pane.reopened, 1);
    expect(find.byKey(const Key('char-table-failed')), findsNothing);
    expect(find.byKey(const ValueKey(('fake-char-table', 1))), findsOneWidget, reason: 'the view is made again');
  });

  testWidgets('a stand-in table until the page is ready and fed, then it fades out', (tester) async {
    tester.view.physicalSize = const Size(844, 390);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: CharTablePage(
        pad: true,
        make: () => CharTableController(
            source: chat, metrics: () async => const MetricBoard(), pane: pane, sync: sync, pad: true),
      ),
    ));
    await tester.pump();
    double shown() => tester.widget<AnimatedOpacity>(
        find.ancestor(of: find.byKey(const Key('char-table-laying')), matching: find.byType(AnimatedOpacity))).opacity;
    expect(find.byKey(const Key('char-table-laying')), findsOneWidget);
    expect(shown(), 1);
    expect(find.text('正在摆桌子…'), findsOneWidget);
    pane.say(const CharTableReady());
    await tester.pumpAndSettle();
    expect(pane.feeds, isNotEmpty);
    expect(shown(), 0);
    // It never takes a tap from the table.
    expect(
        tester
            .widget<IgnorePointer>(find.ancestor(
                of: find.byKey(const Key('char-table-laying')), matching: find.byType(IgnorePointer)).first)
            .ignoring,
        isTrue);
  });

  for (final pad in [false, true]) {
    testWidgets('${pad ? 'a pad' : 'a phone'}: nothing in the top left, where the TV is; a close in the top right, inside the '
        'safe area, that leaves the table', (tester) async {
      sync.fromIs = 'x';
      final nav = await open(tester, pad: pad);
      // A notch on the right of a phone on its side; a pad's status bar.
      tester.view.padding = pad ? const FakeViewPadding(top: 24) : const FakeViewPadding(right: 47);
      await tester.pump();
      expect(find.byKey(const Key('char-table-back')), findsNothing);
      expect(find.byKey(const Key('char-table-title')), findsNothing);
      expect(find.byKey(const Key('char-table-from')), findsNothing);
      expect(find.byIcon(Icons.chevron_left), findsNothing);
      expect(find.text('圆桌骑士'), findsNothing);
      expect(find.text('Round table knights'), findsNothing);
      expect(find.textContaining('Mac x'), findsNothing);
      final close = tester.getRect(find.byKey(const Key('char-table-close')));
      final width = pad ? 1200.0 : 844.0;
      expect(close.size, const Size.square(charTableCloseSize));
      expect(close.right, width - (pad ? 0 : 47) - charTableCloseInset, reason: 'clear of the notch');
      expect(close.top, (pad ? 24 : 0) + charTableCloseInset, reason: 'under the status bar');
      // Inside the 60×60 the page keeps clear from the safe area's top right corner (round table v0.3.27).
      expect(charTableCloseInset + charTableCloseSize, lessThanOrEqualTo(60));
      expect(find.descendant(of: find.byKey(const Key('char-table-close')), matching: find.byIcon(Icons.close)),
          findsOneWidget);
      await tester.tap(find.byKey(const Key('char-table-close')));
      await tester.pumpAndSettle();
      expect(find.text('home'), findsOneWidget);
      expect(find.byType(CharTablePage), findsNothing);
      expect(nav.canPop(), isFalse);
      expect(pane.closed, isTrue);
    });
  }

  testWidgets("the system's back (iOS's swipe, Android's back key) still leaves the table", (tester) async {
    await open(tester, pad: false);
    expect(find.byType(CharTablePage), findsOneWidget);
    await tester.binding.handlePopRoute();
    await tester.pumpAndSettle();
    expect(find.text('home'), findsOneWidget);
    expect(find.byType(CharTablePage), findsNothing);
    expect(pane.closed, isTrue);
  });

  testWidgets('a debug build opens the probe page from a long press on the close', (tester) async {
    await open(tester, pad: true);
    await tester.longPress(find.byKey(const Key('char-table-close')));
    await tester.pumpAndSettle();
    expect(find.text('gl=32'), findsOneWidget);
    expect(find.text('live=3'), findsOneWidget);
    expect(find.byType(CharTablePage), findsOneWidget, reason: 'a long press does not leave');
    await tester.tap(find.text('wasm=1'));
    await tester.pumpAndSettle();
    expect(pane.callsOf('probe'), ['wasm=1']);
  });
}
