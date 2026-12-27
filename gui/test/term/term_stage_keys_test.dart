import 'dart:async';
import 'dart:io';
import 'dart:ui';

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/app_profile.dart';
import 'package:rapp/embed/inline_bar.dart';
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/term_layout.dart';
import 'package:rapp/term/term_model.dart';
import 'package:rapp/term/term_painter.dart';
import 'package:rapp/term/term_palette.dart';
import 'package:rapp/term/term_session_port.dart';
import 'package:rapp/term/term_stage.dart';
import 'package:rapp/term/term_wire.dart';
import 'package:rapp/ui/disconnected_stage.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/stage.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/top_bar.dart';
import 'package:rapp/view/beside.dart';
import 'package:rapp/view/show_copy.dart';
import 'package:rapp/view/viewer_page.dart';

import '../fakes.dart';
import '../ui/helpers.dart';

TermScreen scr(List<String> rows, {int rev = 1, int? hist, int? limit, int cx = 0, int cy = 0}) => TermScreen(
      pane: '%3',
      rev: rev,
      cols: 40,
      rows: rows.length,
      cx: cx,
      cy: cy,
      cursor: true,
      alt: false,
      full: true,
      more: false,
      lines: [for (var i = 0; i < rows.length; i++) (i, rows[i])],
      hist: hist,
      limit: limit,
      wrapped: const {},
    );

RemoteWindow win(int id) => RemoteWindow(
      id: id,
      parent: 0,
      kind: WindowKind.normal,
      title: 'p$id',
      rect: Rect.zero,
      titleBar: 0,
      resizable: false,
      focused: true,
      texture: null,
      visible: Rect.zero,
    );

TermPane tp(int n, String command, {bool active = false, bool dead = false}) => TermPane(
      id: '%$n',
      win: '@$n',
      window: command,
      title: command,
      command: command,
      cols: 80,
      rows: 24,
      dead: dead,
      active: active,
    );

/// There is a card, whose copy is at [path].
class _Beside implements Beside {
  _Beside(this.path);
  final String path;
  @override
  Future<({TermFile? card, TermFile? toc})> look() async => (card: TermFile(addr: path, path: path), toc: null);
  @override
  Future<String> fetch(TermFile f) async => path;
  @override
  String? whyNotAsk() => null;
  @override
  Future<void> askForCard() async {}
}

final _macLinux = TargetPlatformVariant.only(TargetPlatform.macOS)..values.add(TargetPlatform.linux);

void main() {
  // INLINE-BAR is off by default since 2026-12-13; these tests are the bar's own, so it is on here.
  setUp(() => inlineBarOn = true);
  tearDown(() => inlineBarOn = false);
  group('the stage on its own', () {
    late Directory tmp;
    late MainState state;
    late RemoteSession session;
    late FakeTermSessionPort port;
    late TermModel model;
    final metrics = TermMetrics.measure(termTextStyle(themeDataFor(RappTheme.matrix).extension<RappTokens>()!));
    final ch = metrics.cellH;

    // The window's shortcuts as main_window.dart binds them on Linux (its builder reads Platform.isMacOS, so it
    // cannot be made to bind Linux's here): each counts when it fires.
    final fired = <String, int>{};
    void hit(String k) => fired[k] = (fired[k] ?? 0) + 1;
    Widget windowKeys(Widget child) => CallbackShortcuts(
          bindings: {
            const SingleActivator(LogicalKeyboardKey.f11): () => hit('fullscreen'),
            const SingleActivator(LogicalKeyboardKey.escape, includeRepeats: false): () => hit('esc'),
            const SingleActivator(LogicalKeyboardKey.enter, control: true, includeRepeats: false): () =>
                hit('composer'),
            const SingleActivator(LogicalKeyboardKey.bracketLeft, control: true): () => hit('prev'),
            const SingleActivator(LogicalKeyboardKey.bracketRight, control: true): () => hit('next'),
            const SingleActivator(LogicalKeyboardKey.keyO, control: true, includeRepeats: false): () =>
                hit('overview'),
          },
          child: Focus(autofocus: true, child: child),
        );

    setUp(() {
      fired.clear();
      tmp = Directory.systemTemp.createTempSync('term_stage_keys_test');
      model = TermModel()..expect('%3');
      port = FakeTermSessionPort()..seed(1, model: model, panes: [tp(3, 'claude', active: true)]);
      state = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), termPort: port);
      session = RemoteSession(1, 'term')..apply(WindowsEvent(1, [win(3)]));
    });
    tearDown(() {
      state.dispose();
      port.dispose();
      tmp.deleteSync(recursive: true);
    });

    Future<void> show(WidgetTester t, {bool frozen = false}) async {
      await t.pumpWidget(wrap(windowKeys(SizedBox(
        width: 800,
        height: 480,
        child: TermStage(state: state, session: session, port: port, frozen: frozen),
      ))));
    }

    /// A click on the grid gives the stage the keyboard.
    Future<void> focusStage(WidgetTester t) async {
      await t.tap(find.byKey(const Key('term-grid')));
      await t.pump();
      expect(Focus.of(t.element(find.byKey(const Key('term-grid')))).hasFocus, isTrue);
      port.calls.clear();
    }

    List<Object?> sent() => [
          for (final c in port.calls)
            if (c.$1 == 'keys') c.$2['keys'] else if (c.$1 == 'type') 'type:${c.$2['text']}',
        ];

    Future<void> chord(WidgetTester t, List<LogicalKeyboardKey> mods, LogicalKeyboardKey key) async {
      for (final m in mods) {
        await t.sendKeyDownEvent(m);
      }
      await t.sendKeyEvent(key);
      for (final m in mods.reversed) {
        await t.sendKeyUpEvent(m);
      }
      await t.pump();
    }

    void clipboard(WidgetTester t, String text) {
      t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
        if (call.method == 'Clipboard.getData') return {'text': text};
        return null;
      });
      addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
    }

    Future<void> pasteKey(WidgetTester t) => defaultTargetPlatform == TargetPlatform.macOS
        ? chord(t, [LogicalKeyboardKey.metaLeft], LogicalKeyboardKey.keyV)
        : chord(t, [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.shiftLeft], LogicalKeyboardKey.keyV);

    TermPainter painter(WidgetTester t) =>
        t.widget<CustomPaint>(find.byKey(const Key('term-grid'))).painter! as TermPainter;

    testWidgets('Ctrl+R, Ctrl+L, Shift+Tab and Up go to the terminal (G2 acceptance)', (t) async {
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyR);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyL);
      await chord(t, [LogicalKeyboardKey.shiftLeft], LogicalKeyboardKey.tab);
      await chord(t, [], LogicalKeyboardKey.arrowUp);
      await chord(t, [], LogicalKeyboardKey.keyX);
      expect(sent(), [
        ['Ctrl-r'],
        ['Ctrl-l'],
        ['Shift-Tab'],
        ['Up'],
        'type:x',
      ]);
      expect(fired, isEmpty);
    }, variant: _macLinux);

    testWidgets('typed while the link is down: the letters go into the writing panel, nothing to the terminal (awake spec §3.2 B)',
        (t) async {
      model.apply(scr(['\$ ']));
      await show(t, frozen: true);
      await focusStage(t);
      await chord(t, [], LogicalKeyboardKey.keyX);
      expect(session.composer.open, isTrue, reason: 'the writing panel opens to show what was typed');
      expect(find.text('连接断了，打的字先放在输入框里，连上后按发送'), findsOneWidget);
      await chord(t, [], LogicalKeyboardKey.keyY);
      // Keys that only mean something to the terminal are neither sent nor kept, Enter and ⌃C least of all.
      await chord(t, [], LogicalKeyboardKey.arrowUp);
      await chord(t, [], LogicalKeyboardKey.enter);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyC);
      expect(sent(), isEmpty);
      session.composer.open = false; // no editor here: the letters stay as the draft
      expect(session.composer.draft, 'xy');
      await t.pump(const Duration(seconds: 5));
    }, variant: _macLinux);

    testWidgets('while a file is looked at no key reaches the terminal below, whatever it asks for', (t) async {
      final file = File('${tmp.path}/a.md')..writeAsStringSync('# One\n\n## Two');
      final beside = _Beside((File('${tmp.path}/a.md.card.md')..writeAsStringSync('the card')).path);
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      final stage = Focus.of(t.element(find.byKey(const Key('term-grid'))));
      unawaited(openViewer(t.element(find.byType(TermStage)), ViewFile(path: file.path, source: '/w/a.md', device: '111', beside: beside)));
      Future<void> type() async {
        for (final k in [LogicalKeyboardKey.keyX, LogicalKeyboardKey.enter, LogicalKeyboardKey.escape, LogicalKeyboardKey.arrowUp]) {
          await chord(t, [], k);
        }
        await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyC);
      }

      await t.pump();
      await type();
      for (var i = 0; i < 500 && (i < 8 || find.byTooltip('卡片').evaluate().isEmpty); i++) {
        await t.runAsync(() => Future<void>.delayed(const Duration(milliseconds: 5)));
        await t.pump(const Duration(milliseconds: 100));
      }
      await type();
      // As it does when it connects again.
      stage.requestFocus();
      await t.pump();
      expect(stage.hasFocus, isFalse);
      await type();
      await t.tap(find.byTooltip('大纲'));
      await t.pumpAndSettle();
      stage.requestFocus();
      await t.pump();
      await type();
      expect([...sent(), ...fired.keys], isEmpty);
      expect(find.byKey(const Key('viewer-outline-list')), findsOneWidget);
      // Esc was for the sheet.
      await t.pumpAndSettle();
      expect(find.byKey(const Key('viewer-outline-list')), findsNothing);
      await type();
      await t.tap(find.byTooltip('卡片'));
      await t.pumpAndSettle();
      expect(find.byKey(const Key('viewer-companion')), findsOneWidget);
      stage.requestFocus();
      await t.pump();
      await type();
      expect([...sent(), ...fired.keys], isEmpty);
      await t.pumpAndSettle();
      expect(find.byKey(const Key('viewer-companion')), findsNothing);
      await type();
      expect([...sent(), ...fired.keys], isEmpty);
      // Back, and they are the terminal's again.
      await t.tap(find.byKey(const Key('doc-back')));
      await t.pumpAndSettle();
      await chord(t, [], LogicalKeyboardKey.keyX);
      expect(sent(), ['type:x']);
    }, variant: const TargetPlatformVariant({TargetPlatform.iOS, TargetPlatform.android}));

    testWidgets('on Linux the window keys go to the terminal and the window does nothing (Review Focus 1)',
        (t) async {
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      await chord(t, [], LogicalKeyboardKey.escape);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.bracketLeft);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.bracketRight);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyO);
      await chord(t, [], LogicalKeyboardKey.f11);
      expect(sent(), [
        ['Esc'],
        ['Ctrl-['],
        ['Ctrl-]'],
        ['Ctrl-o'],
        ['F11'],
      ]);
      expect(fired, isEmpty);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('Ctrl+Enter is not sent: it goes on to the window', (t) async {
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.enter);
      expect(sent(), isEmpty);
      expect(fired, {'composer': 1});
    }, variant: _macLinux);

    testWidgets('with a layout loaded its cell and zoom keys reach the layout, not the pane', (t) async {
      final mac = defaultTargetPlatform == TargetPlatform.macOS;
      final mods = mac
          ? [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.metaLeft]
          : [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.altLeft, LogicalKeyboardKey.shiftLeft];
      model.apply(scr(['\$ ']));
      state.newLayout(LayoutPreset.leftRight);
      await show(t);
      await focusStage(t);
      // Off a Mac Ctrl+Alt+Shift+2 would go out as Ctrl-Alt-@.
      await chord(t, mods, LogicalKeyboardKey.digit2);
      expect(state.focusCell, 2);
      await chord(t, mods, LogicalKeyboardKey.enter);
      expect(state.layoutZoom, isTrue);
      expect(sent(), isEmpty);
      expect(fired, isEmpty);
      // Without a layout the same chord is the pane's again.
      state.unloadLayout();
      await t.pump();
      await chord(t, mods, LogicalKeyboardKey.digit2);
      if (!mac) expect(sent(), [['Ctrl-Alt-@']]);
      await t.pump(const Duration(seconds: 2));
    }, variant: _macLinux);

    testWidgets('with a selection Esc only clears it', (t) async {
      model.apply(scr(['abcdef']));
      await show(t);
      await focusStage(t);
      final g = await t.startGesture(t.getTopLeft(find.byKey(const Key('term-grid'))) + const Offset(2, 2),
          kind: PointerDeviceKind.mouse);
      await g.moveBy(Offset(metrics.cellW * 3, 0));
      await g.up();
      await t.pump();
      expect(find.byKey(const Key('term-copy')), findsOneWidget);
      await chord(t, [], LogicalKeyboardKey.escape);
      expect(find.byKey(const Key('term-copy')), findsNothing);
      expect(sent(), isEmpty);
      await chord(t, [], LogicalKeyboardKey.escape);
      expect(sent(), [
        ['Esc'],
      ]);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    /// Selects `abc` on the first row with the mouse.
    Future<void> selectAbc(WidgetTester t) async {
      final g = await t.startGesture(t.getTopLeft(find.byKey(const Key('term-grid'))) + const Offset(2, 2),
          kind: PointerDeviceKind.mouse);
      await g.moveBy(Offset(metrics.cellW * 3, 0));
      await g.up();
      await t.pump();
    }

    List<String> writes(WidgetTester t) {
      final out = <String>[];
      t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
        if (call.method == 'Clipboard.setData') out.add((call.arguments as Map)['text'] as String);
        if (call.method == 'Clipboard.getData') return {'text': 'pasted'};
        return null;
      });
      addTearDown(() => t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null));
      return out;
    }

    testWidgets('Windows: Ctrl+C with a selection copies it and interrupts nothing; the next one interrupts', (t) async {
      final copied = writes(t);
      model.apply(scr(['abcdef']));
      await show(t);
      await focusStage(t);
      await selectAbc(t);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyC);
      expect(copied, ['abc']);
      expect(sent(), isEmpty);
      expect(find.byKey(const Key('term-copy')), findsNothing, reason: 'the selection is spent');
      expect(find.text('已复制'), findsOneWidget);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyC);
      expect(sent(), [
        ['Ctrl-c'],
      ]);
      expect(copied, ['abc']);
      await t.pump(const Duration(seconds: 4));
    }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

    testWidgets('Windows: a held Ctrl+C that copied never goes on to interrupt', (t) async {
      final copied = writes(t);
      model.apply(scr(['abcdef']));
      await show(t);
      await focusStage(t);
      await selectAbc(t);
      await t.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
      await t.sendKeyDownEvent(LogicalKeyboardKey.keyC);
      await t.sendKeyRepeatEvent(LogicalKeyboardKey.keyC);
      await t.sendKeyRepeatEvent(LogicalKeyboardKey.keyC);
      await t.sendKeyUpEvent(LogicalKeyboardKey.keyC);
      expect(copied, ['abc']);
      expect(sent(), isEmpty);
      // A new press is an interrupt, and its repeats are the pane's.
      await t.sendKeyDownEvent(LogicalKeyboardKey.keyC);
      await t.sendKeyRepeatEvent(LogicalKeyboardKey.keyC);
      await t.sendKeyUpEvent(LogicalKeyboardKey.keyC);
      await t.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
      expect(sent(), [
        ['Ctrl-c'],
        ['Ctrl-c'],
      ]);
      await t.pump(const Duration(seconds: 4));
    }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

    testWidgets('Windows: Ctrl+V and Ctrl+Shift+V paste this computer\'s clipboard', (t) async {
      writes(t);
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyV);
      await t.pumpAndSettle();
      await chord(t, [LogicalKeyboardKey.controlLeft, LogicalKeyboardKey.shiftLeft], LogicalKeyboardKey.keyV);
      await t.pumpAndSettle();
      expect([for (final c in port.calls) if (c.$1 == 'paste') c.$2['data']], ['pasted', 'pasted']);
      expect(sent(), isEmpty, reason: 'no Ctrl-v goes to the program');
      await t.pump(const Duration(seconds: 4));
    }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

    testWidgets('Windows: typing clears a selection, so the next Ctrl+C interrupts (as Windows Terminal)', (t) async {
      final copied = writes(t);
      model.apply(scr(['abcdef']));
      await show(t);
      await focusStage(t);
      await selectAbc(t);
      await chord(t, [], LogicalKeyboardKey.keyX);
      expect(find.byKey(const Key('term-copy')), findsNothing);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyC);
      expect(copied, isEmpty);
      expect(sent(), [
        'type:x',
        ['Ctrl-c'],
      ]);
      await t.pump(const Duration(seconds: 4));
    }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

    testWidgets('Windows: Ctrl+Insert copies a selection, Shift+Insert pastes', (t) async {
      final copied = writes(t);
      model.apply(scr(['abcdef']));
      await show(t);
      await focusStage(t);
      await selectAbc(t);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.insert);
      expect(copied, ['abc']);
      expect(find.byKey(const Key('term-copy')), findsNothing, reason: 'the selection is spent, as with Ctrl+C');
      await chord(t, [LogicalKeyboardKey.shiftLeft], LogicalKeyboardKey.insert);
      await t.pumpAndSettle();
      expect([for (final c in port.calls) if (c.$1 == 'paste') c.$2['data']], ['pasted']);
      expect(sent(), isEmpty);
      await t.pump(const Duration(seconds: 4));
    }, variant: TargetPlatformVariant.only(TargetPlatform.windows));

    testWidgets('Linux: Ctrl+C with a selection and Ctrl+V are still the program\'s', (t) async {
      final copied = writes(t);
      model.apply(scr(['abcdef']));
      await show(t);
      await focusStage(t);
      await selectAbc(t);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyC);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyV);
      expect(copied, isEmpty);
      expect(sent(), [
        ['Ctrl-c'],
        ['Ctrl-v'],
      ]);
      await t.pump(const Duration(seconds: 4));
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('an exited pane gets no keys, text or pastes; the window keys work again (Review Focus 4)',
        (t) async {
      port.paneLists[1] = [tp(3, 'claude', active: true, dead: true)];
      clipboard(t, 'one line');
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyR);
      await chord(t, [], LogicalKeyboardKey.keyX);
      await pasteKey(t);
      await t.pump();
      // Nothing for the terminal to take, so the window's own keys are the window's again.
      await chord(t, [], LogicalKeyboardKey.escape);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.bracketLeft);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.bracketRight);
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyO);
      await chord(t, [], LogicalKeyboardKey.f11);
      expect(port.calls.where((c) => {'keys', 'type', 'paste'}.contains(c.$1)), isEmpty);
      expect(fired, {'esc': 1, 'prev': 1, 'next': 1, 'overview': 1, 'fullscreen': 1});
      await t.pump(const Duration(milliseconds: 400));
      expect(painter(t).waiting, isFalse);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('Tab and the arrows an exited pane lets through keep the focus on the terminal', (t) async {
      port.paneLists[1] = [tp(3, 'claude', active: true, dead: true)];
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      final term = FocusManager.instance.primaryFocus;
      for (final k in [LogicalKeyboardKey.tab, LogicalKeyboardKey.arrowUp, LogicalKeyboardKey.arrowLeft]) {
        await chord(t, [], k);
        await t.pump();
        expect(FocusManager.instance.primaryFocus, term);
      }
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('a letter typed while reading history goes back to the latest', (t) async {
      final rows = [for (var i = 0; i < 10; i++) 'row $i'];
      model.apply(scr(rows, hist: 5, limit: 2000));
      model.applyHistory(const TermHistory(pane: '%3', before: 0, lines: ['h-5', 'h-4', 'h-3', 'h-2', 'h-1'], hist: 5));
      await show(t);
      await focusStage(t);
      final p = TestPointer(1, PointerDeviceKind.mouse);
      await t.sendEventToBinding(p.hover(t.getCenter(find.byKey(const Key('term-grid')))));
      await t.sendEventToBinding(p.scroll(Offset(0, -3 * ch)));
      await t.pump();
      expect(model.offset, greaterThan(0));
      await chord(t, [], LogicalKeyboardKey.keyQ);
      expect(sent(), ['type:q']);
      expect(model.offset, 0);
      expect(find.byKey(const Key('term-latest')), findsNothing);
    }, variant: _macLinux);

    testWidgets('pasting one line sends it as a paste and leaves the writing panel shut', (t) async {
      clipboard(t, 'git status');
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      await pasteKey(t);
      await t.pump();
      expect(port.calls.where((c) => c.$1 == 'paste').map((c) => c.$2).toList(), [
        {'sid': 1, 'data': 'git status', 'enter': false},
      ]);
      expect(session.composer.open, isFalse);
      expect(session.composer.draft, '');
      expect(sent(), isEmpty);
    }, variant: _macLinux);

    testWidgets('a one-line paste is input too: back to the latest, and the ellipsis wait (H3, K6)', (t) async {
      clipboard(t, 'git status');
      final rows = [for (var i = 0; i < 10; i++) 'row $i'];
      model.apply(scr(rows, hist: 5, limit: 2000));
      model.applyHistory(const TermHistory(pane: '%3', before: 0, lines: ['h-5', 'h-4', 'h-3', 'h-2', 'h-1'], hist: 5));
      await show(t);
      await focusStage(t);
      final p = TestPointer(1, PointerDeviceKind.mouse);
      await t.sendEventToBinding(p.hover(t.getCenter(find.byKey(const Key('term-grid')))));
      await t.sendEventToBinding(p.scroll(Offset(0, -3 * ch)));
      await t.pump();
      expect(model.offset, greaterThan(0));
      await pasteKey(t);
      await t.pump();
      expect(port.calls.where((c) => c.$1 == 'paste'), hasLength(1));
      expect(model.offset, 0);
      expect(painter(t).waiting, isFalse);
      await t.pump(const Duration(milliseconds: 350));
      expect(painter(t).waiting, isTrue);
    }, variant: _macLinux);

    testWidgets('pasting three lines opens the writing panel with them instead', (t) async {
      clipboard(t, 'a\nb\nc');
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      final focusTick = session.composer.focusTick;
      await pasteKey(t);
      await t.pump();
      expect(port.calls.where((c) => c.$1 == 'paste'), isEmpty);
      expect(session.composer.open, isTrue);
      expect(session.composer.draft, 'a\nb\nc');
      expect(session.composer.focusTick, greaterThan(focusTick));
      expect(sent(), isEmpty);
    }, variant: _macLinux);

    testWidgets('with the writing panel off, three lines go straight in as one paste (K4)', (t) async {
      clipboard(t, 'a\nb\nc');
      session.setProfile(const ResolvedProfile(name: 'term', composer: false));
      final rows = [for (var i = 0; i < 10; i++) 'row $i'];
      model.apply(scr(rows, hist: 5, limit: 2000));
      model.applyHistory(const TermHistory(pane: '%3', before: 0, lines: ['h-5', 'h-4', 'h-3', 'h-2', 'h-1'], hist: 5));
      await show(t);
      await focusStage(t);
      final p = TestPointer(1, PointerDeviceKind.mouse);
      await t.sendEventToBinding(p.hover(t.getCenter(find.byKey(const Key('term-grid')))));
      await t.sendEventToBinding(p.scroll(Offset(0, -3 * ch)));
      await t.pump();
      expect(model.offset, greaterThan(0));
      await pasteKey(t);
      await t.pump();
      expect(port.calls.where((c) => c.$1 == 'paste').map((c) => c.$2).toList(), [
        {'sid': 1, 'data': 'a\nb\nc', 'enter': false},
      ]);
      expect(session.composer.open, isFalse);
      expect(session.composer.draft, '');
      // Input, as a one-line paste is: back to the latest, and the ellipsis wait (H3, K6).
      expect(model.offset, 0);
      await t.pump(const Duration(milliseconds: 350));
      expect(painter(t).waiting, isTrue);
    }, variant: _macLinux);

    testWidgets('a paste that does not go in shows why on the stage', (t) async {
      clipboard(t, 'x');
      port.pasteReply = pasteTooLong;
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      await pasteKey(t);
      await t.pump();
      expect(find.text(pasteTooLong), findsOneWidget);
      await t.pump(const Duration(seconds: 4));
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('no new screen 0.3 s after a key: an ellipsis after the cursor until one comes (K6)', (t) async {
      model.apply(scr(['\$ ', ''], cx: 2));
      await show(t);
      await focusStage(t);
      expect(painter(t).waiting, isFalse);

      await chord(t, [], LogicalKeyboardKey.keyA);
      await t.pump(const Duration(milliseconds: 250));
      expect(painter(t).waiting, isFalse);
      await t.pump(const Duration(milliseconds: 100));
      expect(painter(t).waiting, isTrue);

      model.apply(scr(['\$ a', ''], rev: 2, cx: 3));
      await t.pump();
      expect(painter(t).waiting, isFalse);

      // A screen within 0.3 s: no ellipsis at all.
      await chord(t, [], LogicalKeyboardKey.enter);
      await t.pump(const Duration(milliseconds: 100));
      model.apply(scr(['\$ a', '\$ '], rev: 3, cx: 2, cy: 1));
      await t.pump(const Duration(milliseconds: 400));
      expect(painter(t).waiting, isFalse);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('keys every 0.2 s with no screen: the ellipsis still shows 0.3 s after the first (K6)', (t) async {
      model.apply(scr(['\$ ', ''], cx: 2));
      await show(t);
      await focusStage(t);
      await chord(t, [], LogicalKeyboardKey.keyA);
      await t.pump(const Duration(milliseconds: 200));
      await chord(t, [], LogicalKeyboardKey.keyB);
      await t.pump(const Duration(milliseconds: 150));
      expect(painter(t).waiting, isTrue);
      await t.pump(const Duration(milliseconds: 50));
      await chord(t, [], LogicalKeyboardKey.keyC);
      expect(painter(t).waiting, isTrue);
      expect(sent(), ['type:a', 'type:b', 'type:c']);
    }, variant: TargetPlatformVariant.only(TargetPlatform.linux));

    testWidgets('the painter draws the ellipsis one cell after the cursor', (t) async {
      model.apply(scr(['\$ ', ''], cx: 2));
      final cache = TermRowCache();
      addTearDown(cache.dispose);
      TermPainter p(bool waiting) => TermPainter(
            model: model,
            metrics: metrics,
            palette: termPaletteFor(RappTheme.matrix, themeDataFor(RappTheme.matrix).extension<RappTokens>()!),
            cache: cache,
            version: waiting ? 1 : 0,
            focused: true,
            waiting: waiting,
          );
      expect(p(true).shouldRepaint(p(false)), isTrue);
      // Paints without throwing, with and without.
      for (final w in [false, true]) {
        final rec = PictureRecorder();
        p(w).paint(Canvas(rec), const Size(400, 100));
        rec.endRecording().dispose();
      }
    });

    // ---- 就地写作条 (inline-ime spec 2026-12-13): where the stage decides the keys itself (Windows, Linux) ----

    final linuxOnly = TargetPlatformVariant.only(TargetPlatform.linux);

    testWidgets('Chinese local input: a printable key opens the bar with it, nothing reaches the terminal', (t) async {
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      state.localAscii = false;
      await chord(t, [], LogicalKeyboardKey.keyX);
      expect(sent(), isEmpty);
      expect(session.composer.barShown, isTrue);
      expect(session.composer.bar!.anchor, isA<BarAtCell>());
      // The bar has the keys now: the next ones are its own (its editor is the dock's, not mounted here).
    }, variant: linuxOnly);

    testWidgets('English local input, an unknown one, or 用远端输入法: the key goes to the terminal as today (G6)',
        (t) async {
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      for (final ascii in [true, null]) {
        state.localAscii = ascii;
        await chord(t, [], LogicalKeyboardKey.keyY);
      }
      state.localAscii = false;
      session.setRemoteIme(true);
      await chord(t, [], LogicalKeyboardKey.keyN);
      expect(sent(), ['type:y', 'type:y', 'type:n']);
      expect(session.composer.open, isFalse);
    }, variant: linuxOnly);

    testWidgets('INLINE-BAR switched off: a Chinese key goes to the terminal as before the bar was merged', (t) async {
      inlineBarOn = false;
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      state.localAscii = false;
      await chord(t, [], LogicalKeyboardKey.keyX);
      expect(sent(), ['type:x']);
      expect(session.composer.open, isFalse);
      expect(state.barAllowed(session), isFalse);
    }, variant: linuxOnly);

    testWidgets('Chinese local input: chords, Alt-letters, control keys and a space stay keys', (t) async {
      model.apply(scr(['\$ ']));
      await show(t);
      await focusStage(t);
      state.localAscii = false;
      await chord(t, [LogicalKeyboardKey.controlLeft], LogicalKeyboardKey.keyR);
      await chord(t, [LogicalKeyboardKey.altLeft], LogicalKeyboardKey.keyB);
      await chord(t, [], LogicalKeyboardKey.enter);
      await chord(t, [], LogicalKeyboardKey.arrowUp);
      await chord(t, [], LogicalKeyboardKey.space);
      expect(sent(), hasLength(5));
      expect(sent().first, ['Ctrl-r']);
      expect(session.composer.open, isFalse);
    }, variant: linuxOnly);

    testWidgets('the bar stands on the cursor cell and runs to the terminal\'s right edge', (t) async {
      model.apply(scr(['\$ ls', '\$ ']));
      await show(t);
      await t.pump();
      final home = session.barAnchor!()! as BarAtCell;
      model.apply(scr(['\$ ls', '\$ '], rev: 2, cx: 2, cy: 1));
      await t.pump();
      final a = session.barAnchor!()! as BarAtCell;
      final grid = t.getRect(find.byKey(const Key('term-grid')));
      // The cells are the stage's own, zoomed to fit (40 columns across 800).
      final cw = a.cell.width, cellH = a.cell.height;
      expect(cw, moreOrLessEquals(grid.width / 40, epsilon: .5));
      expect(home.cell.topLeft, grid.topLeft);
      expect(a.cell.left - home.cell.left, moreOrLessEquals(2 * cw, epsilon: .5));
      expect(a.cell.top - home.cell.top, moreOrLessEquals(cellH, epsilon: .5));
      expect(grid.contains(a.cell.center), isTrue);
      expect(a.right, greaterThan(a.cell.right));
      expect(a.right, lessThanOrEqualTo(grid.right + .5));
    });

    testWidgets('a click back on the terminal folds its bar, the words stay', (t) async {
      model.apply(scr(['\$ ']));
      await show(t);
      session.composer.openBar(const InlineBar());
      session.composer.typeLetters('修');
      await t.pump();
      await t.tap(find.byKey(const Key('term-grid')));
      await t.pump();
      expect(session.composer.open, isFalse);
      expect(session.composer.barShown, isFalse);
    });
  });

  group('the stage in the window', () {
    late FakeTransport tr;
    late HubClient hub;
    late Directory tmp;
    late FakeSessionPort native;
    late FakeTermSessionPort term;
    late MainState s;
    var nextSid = 1;

    Future<void> flush() => Future<void>.delayed(Duration.zero);

    setUp(() async {
      tmp = Directory.systemTemp.createTempSync('term_stage_keys_test');
      tr = FakeTransport();
      hub = HubClient(tr);
      tr.emit({
        'event': 'hosts',
        'hosts': [
          {'id': '111', 'name': 'mini'},
        ],
      });
      await flush();
      nextSid = 1;
      tr.onSend = (m) {
        if (m['cmd'] == 'open') {
          tr.emit({
            'event': 'opened', 'sid': nextSid++, 'id': m['id'], 'app': m['app'], 'path': 'lan',
            'port': 5001, 'token': 'tk', 'req': m['req'],
          });
        }
      };
      native = FakeSessionPort();
      term = FakeTermSessionPort();
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: native, termPort: term);
    });

    tearDown(() {
      s.dispose();
      term.dispose();
      tmp.deleteSync(recursive: true);
    });

    Widget window() => SizedBox(
          width: 1200,
          height: 700,
          child: Column(children: [
            TopBar(state: s, fullscreen: false, onToggleFullscreen: () {}),
            Expanded(child: Stage(state: s)),
          ]),
        );

    Future<void> settle(WidgetTester tester) async {
      await tester.runAsync(() async {
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
      await tester.pump();
    }

    WindowsEvent windowsOf(Object sid, List<TermPane> panes) => WindowsEvent(sid, [
          for (final p in panes) win(p.number),
        ]);

    Future<void> openTerm(WidgetTester tester, List<TermPane> panes) async {
      term.paneLists[1] = panes;
      await tester.runAsync(() async {
        s.openOrSwitch('111', 'term:pty:work', 'work');
        for (var i = 0; i < 4; i++) {
          await flush();
        }
      });
      await tester.pump();
      term.play(const ReadyEvent(1, 'claude'));
      term.play(windowsOf(1, panes));
      term.play(const TrafficEvent(1, 0, 1));
      await settle(tester);
    }

    bool stageFocused(WidgetTester t) => Focus.of(t.element(find.byKey(const Key('term-grid')))).hasFocus;

    testWidgets('an opened terminal takes the keyboard; focusPicture gives it back', (t) async {
      await t.pumpWidget(wrap(window()));
      await openTerm(t, [tp(3, 'claude', active: true)]);
      expect(find.byType(TermStage), findsOneWidget);
      expect(stageFocused(t), isTrue);

      FocusManager.instance.primaryFocus?.unfocus();
      await t.pump();
      expect(stageFocused(t), isFalse);
      final tick = s.termFocusTick;
      s.focusPicture(1);
      expect(s.termFocusTick, tick + 1);
      await t.pump();
      await t.pump();
      expect(stageFocused(t), isTrue);
      // A terminal's keys are not the runner's: the native port is not told.
      expect(native.calls.where((c) => c.$1 == 'picture_focus'), isEmpty);
    });

    testWidgets('macOS: the runner is told which terminal may open its bar, and the key it held opens it',
        (t) async {
      await t.pumpWidget(wrap(window()));
      await openTerm(t, [tp(3, 'claude', active: true)]);
      expect(stageFocused(t), isTrue);
      expect(native.calls.where((c) => c.$1 == 'term_focus').last.$2, {'sid': 1});
      final rs = s.currentRemote!;
      // The runner held a key typed with a Chinese input method on the stage.
      native.emit(const ComposeKeyEvent(1, ime: true));
      await t.pump();
      expect(rs.composer.barShown, isTrue);
      // The replay goes to the runner that held it.
      term.composeReplay(1);
      expect(native.calls.where((c) => c.$1 == 'compose_replay').map((c) => c.$2), [
        {'sid': 1}
      ]);
      // A key typed with 用远端输入法 on goes to the terminal as it is: the runner is told to hold nothing.
      rs.composer.collapse();
      rs.setRemoteIme(true);
      s.focusPicture(1);
      await t.pump();
      await t.pump();
      expect(native.calls.where((c) => c.$1 == 'term_focus').last.$2, {'sid': null});
      await t.pump(const Duration(seconds: 2));
    }, variant: TargetPlatformVariant.only(TargetPlatform.macOS));

    testWidgets('keys typed after the session disconnected are not sent or kept (Review Focus 4)', (t) async {
      await t.pumpWidget(wrap(window()));
      await openTerm(t, [tp(3, 'claude', active: true)]);
      expect(stageFocused(t), isTrue);
      term.play(const DisconnectedEvent(1, 'bad token')); // stays 已断开: 'session ended' takes a terminal off
      await settle(t);
      expect(find.byType(DisconnectedStage), findsOneWidget);
      term.calls.clear();
      await t.sendKeyEvent(LogicalKeyboardKey.keyX);
      await t.sendKeyEvent(LogicalKeyboardKey.arrowUp);
      await t.pump();
      expect(term.calls.where((c) => c.$1 == 'keys' || c.$1 == 'type'), isEmpty);
    });
  });
}
