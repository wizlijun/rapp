// The canvas's pane on the Dart side (canvas plan C, Task 6): the rapp-do: actions it understands, the theme it sends,
// and the one channel all panes share.
import 'dart:convert';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_hole.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/ui/tokens.dart';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  const channel = MethodChannel('rapp/canvas');
  final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;

  /// What the native side would send: an `event` on the channel.
  Future<void> fromNative(Map<String, Object?> args) => messenger.handlePlatformMessage(
      channel.name, const StandardMethodCodec().encodeMethodCall(MethodCall('event', args)), (_) {});

  late List<MethodCall> sent;
  setUp(() {
    sent = [];
    messenger.setMockMethodCallHandler(channel, (c) async {
      sent.add(c);
      return null;
    });
  });
  tearDown(() => messenger.setMockMethodCallHandler(channel, null));

  group('CanvasDo.parse', () {
    test('parse survives every reserved character', () {
      const node = 'c2/k/item:a b&c#d+e%f?中';
      final open = CanvasDo.parse('rapp-do:open?node=${Uri.encodeComponent(node)}');
      expect(open, isA<CanvasDoOpen>().having((d) => d.node, 'node', node));

      final place = CanvasDo.parse('rapp-do:place?node=c1&x=-40&y=0&width=960&height=320');
      expect(place, isA<CanvasDoPlace>());
      place as CanvasDoPlace;
      expect(place.node, 'c1');
      expect([place.r.x, place.r.y, place.r.width, place.r.height], [-40, 0, 960, 320]);
      expect(place.r, isA<CanvasRect>());
    });

    test('an open may say where it was tapped (rt-line)', () {
      final at = CanvasDo.parse('rapp-do:open?node=${Uri.encodeComponent('rt/l/line:a:b')}&x=412&y=-3&width=0&height=0') as CanvasDoOpen;
      expect(at.node, 'rt/l/line:a:b');
      expect([at.at!.x, at.at!.y, at.at!.width, at.at!.height], [412, -3, 0, 0]);
      expect((CanvasDo.parse('rapp-do:open?node=a') as CanvasDoOpen).at, isNull);
      expect((CanvasDo.parse('rapp-do:open?node=a&x=1&y=2') as CanvasDoOpen).at, isNull, reason: 'not all four: an open all the same');
    });

    test('hold_parses_with_node', () {
      final hold = CanvasDo.parse('rapp-do:hold?node=${Uri.encodeComponent('rt/k/seat:250068177')}&x=10&y=-4&width=180&height=150');
      expect(hold, isA<CanvasDoHold>());
      hold as CanvasDoHold;
      expect(hold.node, 'rt/k/seat:250068177');
      expect([hold.r.x, hold.r.y, hold.r.width, hold.r.height], [10, -4, 180, 150]);
      expect(hold.menu, isFalse);
      // Held off the avatar: for the seat's menu (rt-desk); only menu=1 says so.
      final menu = CanvasDo.parse('rapp-do:hold?node=a&x=1&y=2&width=3&height=4&menu=1') as CanvasDoHold;
      expect((menu.node, menu.menu), ('a', true));
      expect((CanvasDo.parse('rapp-do:hold?node=a&x=1&y=2&width=3&height=4&menu=yes') as CanvasDoHold).menu, isFalse);
      for (final url in [
        'rapp-do:hold?node=a',
        'rapp-do:hold?node=&x=1&y=2&width=3&height=4',
        'rapp-do:hold?node=a&x=1.5&y=2&width=3&height=4',
        'rapp-do:holdx?node=a&x=1&y=2&width=3&height=4',
        'RAPP-DO:hold?node=a&x=1&y=2&width=3&height=4',
      ]) {
        expect(CanvasDo.parse(url), isNull, reason: url);
      }
    });

    test('bad urls are nothing', () {
      for (final url in [
        'rapp-do:run?node=a',
        'rapp-do:open',
        'rapp-do:open?node=',
        'rapp-do:place?node=c1&x=1&y=2&width=3.5&height=4',
        'rapp-do:place?node=c1&x=1&y=2&width=3',
        'rapp-do:place?node=c1&x=1&y=2&width=0x10&height=4',
        'rapp-do:place?node=c1&x=+1&y=2&width=3&height=4',
        'rapp-do:place?node=c1&x=&y=2&width=3&height=4',
        'https://x/open?node=a',
        // Look-alikes (plan D's stricter rules): upper case, a fragment, a backslash, an escape or a dot or an
        // empty segment in the action.
        'RAPP-DO:open?node=a',
        'Rapp-Do:open?node=a',
        'rapp-do:open?node=a#b',
        'rapp-do:open#x',
        r'rapp-do:open?node=a\b',
        'rapp-do:op%65n?node=a',
        'rapp-do:x/../open?node=a',
        'rapp-do:open/../x?node=a',
        'rapp-do://open?node=a',
        'rapp-do:/open?node=a',
        'rapp-do:open/?node=a',
        'rapp-do:openx?node=a',
        'rapp-do:open?node=%zz',
        'rapp-do:',
        '',
      ]) {
        expect(CanvasDo.parse(url), isNull, reason: url);
      }
    });
  });

  const colourKeys = {
    'bg', 'text', 'muted', 'line', 'raise', 'link', 'warn', 'on', 'panel', 'ok', 'attention', 'danger', 'tint', //
    'info', 'fault', 'select', 'attentionInk', 'heading', 'attentionText', 'warnText',
  };
  const lookKeys = {
    'boxes', 'scheme', 'font', 'mono', 'radius', 'stroke', 'flat', 'glow', 'textGlow', 'shadow', 'panelFill', 'raiseFill',
  };
  final rgba = RegExp(r'^rgba\(\d+,\d+,\d+,(0|1|0\.\d{1,2})\)$');
  final hex = RegExp(r'^#[0-9a-f]{6}$');

  test('theme has the 13 colours and the look, in every theme and every look', () {
    for (final theme in RappTheme.values) {
      for (final look in CanvasLook.values) {
        final t = canvasTheme(tokensFor(theme), look);
        final why = '${theme.name} ${look.name}';
        expect(t.keys.toSet(), {...colourKeys, ...lookKeys}, reason: why);
        for (final k in colourKeys) {
          final v = t[k]!;
          // The tint always with its alpha; the others solid as #rrggbb, or with their alpha when see-through.
          expect(k == 'tint' ? rgba.hasMatch(v) : hex.hasMatch(v) || rgba.hasMatch(v), isTrue, reason: '$why $k $v');
        }
        expect(t['scheme'], anyOf('light', 'dark'), reason: why);
        // rApp: the see-through boxes of the canvas (canvas_glass_test.dart); 浅色 and 深色: filled ones.
        expect(t['boxes'], look == CanvasLook.rapp ? 'glass' : 'solid', reason: why);
        expect(t['flat'], anyOf('true', 'false'), reason: why);
        expect(double.tryParse(t['radius']!), isNotNull, reason: why);
        expect(double.tryParse(t['stroke']!), greaterThan(0), reason: why);
      }
    }
  });

  test('浅色 and 深色 are the same whatever the app theme', () {
    for (final theme in RappTheme.values) {
      expect(canvasTheme(tokensFor(theme), CanvasLook.light), systemLightLook);
      expect(canvasTheme(tokensFor(theme), CanvasLook.dark), systemDarkLook);
    }
    expect(systemLightLook['scheme'], 'light');
    expect(systemLightLook['bg'], '#f5f5f7');
    expect(systemLightLook['panel'], '#ffffff');
    expect(systemLightLook['link'], '#007aff');
    expect(systemLightLook['flat'], 'false');
    expect(systemLightLook['shadow'], isNot('none'));
    expect(systemDarkLook['scheme'], 'dark');
    expect(systemDarkLook['link'], '#0a84ff');
    expect(systemDarkLook['ok'], '#30d158');
    expect(systemDarkLook['danger'], '#ff453a');
    // System orange stays for lamps and fills; as words on white a deeper orange (at least 4.5:1).
    expect(systemLightLook['attention'], '#ff9500');
    expect(systemLightLook['attentionText'], '#c93400');
    expect(systemLightLook['warnText'], '#c93400');
    double contrast(String a, String b) {
      double lum(String h) => Color(int.parse('ff${h.substring(1)}', radix: 16)).computeLuminance();
      final x = lum(a), y = lum(b);
      return (math.max(x, y) + 0.05) / (math.min(x, y) + 0.05);
    }
    for (final ground in [systemLightLook['bg']!, systemLightLook['panel']!]) {
      expect(contrast(systemLightLook['attentionText']!, ground), greaterThanOrEqualTo(4.5));
      expect(contrast(systemLightLook['warnText']!, ground), greaterThanOrEqualTo(4.5));
    }
    // Headings are the label colour, not the green of a working lamp.
    expect(systemLightLook['heading'], systemLightLook['text']);
    expect(systemDarkLook['heading'], systemDarkLook['text']);
  });

  test('rApp: Paper is light, flat, 2 px, no glow and no shadow', () {
    final t = canvasTheme(tokensFor(RappTheme.paper));
    expect(t['scheme'], 'light');
    expect(t['flat'], 'true');
    expect(t['stroke'], '2');
    expect(t['radius'], '2');
    expect(t['glow'], 'none');
    expect(t['textGlow'], 'none');
    expect(t['shadow'], 'none');
    expect(t['panelFill'], '#ffffff');
    expect(t['info'], '#0039b3');
    expect(t['ok'], '#006b1a');
  });

  test('rApp: Hologram keeps its see-through panel and line', () {
    final t = canvasTheme(tokensFor(RappTheme.avatar));
    expect(t['scheme'], 'dark');
    // The panel as it looks on the page (it is under the zoom bar): its little white over the background, not a white block.
    expect(t['panel'], '#151c20');
    expect(t['line'], 'rgba(150,225,255,0.45)');
    expect(t['panelFill'], 'linear-gradient(rgba(255,255,255,0.04), rgba(255,255,255,0.01))');
    expect(t['raiseFill'], 'linear-gradient(rgba(150,225,255,0.14), rgba(150,225,255,0.07))');
    expect(t['raise'], '#13222a');
    expect(t['radius'], '4');
    expect(t['glow'], 'rgba(111,227,255,0.6)');
  });

  test('rApp: Terminal writes in its monospace font and glows', () {
    final t = canvasTheme(tokensFor(RappTheme.matrix));
    // The web view cannot load the app's own fonts: system ones first, so what is written is what is shown.
    expect(t['font'], startsWith('ui-monospace, "SF Mono", Menlo'));
    expect(t['font'], t['mono']);
    expect(t['font'], isNot(contains('JetBrains')));
    expect(t['textGlow'], '0 0 6px rgba(125,255,158,0.55)');
    expect(t['radius'], '0');
    final carbon = canvasTheme(tokensFor(RappTheme.westworld));
    expect(carbon['font'], startsWith('-apple-system, BlinkMacSystemFont, system-ui'));
    expect(carbon['font'], isNot(contains('Inter')));
    expect(carbon['font'], systemLightLook['font']);
  });

  test('rApp: Bull picks in red and says an error in white', () {
    final t = canvasTheme(tokensFor(RappTheme.bull));
    expect(t['select'], '#ff5a4e');
    expect(t['fault'], '#ffffff');
    expect(t['attention'], '#ffd54a');
    expect(t['attentionInk'], '#000000');
  });

  test('tint keeps its colour and two places of its alpha', () {
    final t = tokensFor(RappTheme.avatar);
    final argb = t.tint.toARGB32();
    final a = ((argb >> 24) & 0xff) / 255;
    final m = RegExp(r'^rgba\((\d+),(\d+),(\d+),([\d.]+)\)$').firstMatch(canvasTheme(t)['tint']!)!;
    expect([int.parse(m[1]!), int.parse(m[2]!), int.parse(m[3]!)], [(argb >> 16) & 0xff, (argb >> 8) & 0xff, argb & 0xff]);
    expect(double.parse(m[4]!), closeTo(a, 0.005));
  });

  test('the channel pane sends json strings and hears its own events', () async {
    final a = ChannelCanvasPane();
    final b = ChannelCanvasPane();
    expect(a.id, isNot(b.id));
    expect(a.id, startsWith('canvas-'));
    final heardA = <CanvasEvent>[], heardB = <CanvasEvent>[];
    a.events.listen(heardA.add);
    b.events.listen(heardB.add);

    const scene = {
      'nodes': [
        {'id': 'c1', 'type': 'group', 'label': '"引号" \\ 和\n换行'}
      ],
      'rapp': {'from': 'x'}
    };
    final opts = CanvasOpts(theme: const {'bg': '#000000'}, drag: true, touch: false);
    await a.set(scene, opts);
    expect(sent.single.method, 'set');
    final args = (sent.single.arguments as Map).cast<String, Object?>();
    expect(args['id'], a.id);
    expect(args['scene'], isA<String>());
    expect(jsonDecode(args['scene']! as String), scene);
    expect(args['opts'], isA<String>());
    expect(jsonDecode(args['opts']! as String), {
      'theme': {'bg': '#000000'},
      'drag': true,
      'touch': false,
    });

    await fromNative({'id': a.id, 'what': 'ready'});
    await fromNative({'id': b.id, 'what': 'do', 'url': 'rapp-do:open?node=a'});
    await fromNative({'id': a.id, 'what': 'up', 'x': 12, 'y': 30.5});
    await fromNative({'id': a.id, 'what': 'up', 'cancel': true});
    await fromNative({'id': a.id, 'what': 'failed'});
    await fromNative({'id': b.id, 'what': 'detached'});
    await fromNative({'id': b.id, 'what': 'attached'});
    await fromNative({'id': a.id, 'what': 'closed'});
    await fromNative({'id': 'canvas-nobody', 'what': 'ready'});
    await fromNative({'id': a.id, 'what': 'something new'});
    await pumpEventQueue();

    expect(heardA, [
      isA<CanvasReady>(),
      const CanvasHoldEnded(x: 12, y: 30.5),
      const CanvasHoldEnded(cancelled: true),
      isA<CanvasFailed>(),
      isA<CanvasWindowClosed>(),
    ]);
    expect(heardB, [const CanvasDoUrl('rapp-do:open?node=a'), const CanvasDetached(true), const CanvasDetached(false)]);
    await a.close();
    await b.close();
  });

  test('the channel pane knows whether its web view is in a window of its own', () async {
    final a = ChannelCanvasPane();
    expect(a.detached, isFalse);
    await fromNative({'id': a.id, 'what': 'detached'});
    expect(a.detached, isTrue);
    await fromNative({'id': a.id, 'what': 'attached'});
    expect(a.detached, isFalse);
    await fromNative({'id': a.id, 'what': 'detached'});
    await fromNative({'id': a.id, 'what': 'closed'});
    expect(a.detached, isFalse);
    await a.close();
  });

  test('every call names its pane and carries json strings', () async {
    final p = ChannelCanvasPane();
    await p.patch({
      'remove': ['a'],
      'upsert': <Object?>[]
    });
    await p.theme({'bg': '#111111'});
    await p.fit();
    await p.select('c1/k');
    await p.select(null);
    await p.detach('画布 · 项目');
    await p.attach();
    await p.raise();
    await p.showMain();
    await p.close();
    expect(sent.map((c) => c.method),
        ['patch', 'theme', 'fit', 'select', 'select', 'detach', 'attach', 'raise', 'showMain', 'close']);
    for (final c in sent) {
      expect((c.arguments as Map)['id'], p.id, reason: c.method);
    }
    Map<String, Object?> argsOf(int i) => (sent[i].arguments as Map).cast<String, Object?>();
    expect(jsonDecode(argsOf(0)['patch']! as String), {
      'remove': ['a'],
      'upsert': <Object?>[]
    });
    expect(jsonDecode(argsOf(1)['theme']! as String), {'bg': '#111111'});
    expect(argsOf(3)['node'], 'c1/k');
    expect(argsOf(4).containsKey('node'), isFalse);
    expect(argsOf(5)['title'], '画布 · 项目');
  });

  test('a closed pane hears nothing more', () async {
    final p = ChannelCanvasPane();
    final heard = <CanvasEvent>[];
    var done = false;
    p.events.listen(heard.add, onDone: () => done = true);
    await p.close();
    await fromNative({'id': p.id, 'what': 'ready'});
    await pumpEventQueue();
    expect(heard, isEmpty);
    expect(done, isTrue);
  });

  test('canDetach on the three computers only', () {
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    for (final p in TargetPlatform.values) {
      debugDefaultTargetPlatformOverride = p;
      final pane = ChannelCanvasPane();
      expect(pane.canDetach, {TargetPlatform.macOS, TargetPlatform.windows, TargetPlatform.linux}.contains(p),
          reason: p.name);
    }
  });

  testWidgets('a desktop pane creates its view and sends frames', (t) async {
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    debugDefaultTargetPlatformOverride = TargetPlatform.macOS;
    ChannelCanvasPane();
    expect(sent.where((c) => c.method == 'create'), isEmpty, reason: 'macOS makes its view through AppKitView');

    debugDefaultTargetPlatformOverride = TargetPlatform.linux;
    final p = ChannelCanvasPane();
    expect(sent.last.method, 'create');
    expect(sent.last.arguments, {'id': p.id});
    final view = p.view();
    expect(view, isA<CanvasHole>());
    await t.pumpWidget(MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Scaffold(body: view)));
    await t.pump();
    final frame = sent.lastWhere((c) => c.method == 'frame');
    expect((frame.arguments as Map).keys.toSet(), {'id', 'x', 'y', 'width', 'height', 'shown', 'bg'});
    expect((frame.arguments as Map)['id'], p.id);
    expect((frame.arguments as Map)['shown'], isTrue);
    debugDefaultTargetPlatformOverride = null;
  });

  test('failed carries why', () async {
    final p = ChannelCanvasPane();
    final heard = <CanvasEvent>[];
    p.events.listen(heard.add);
    await fromNative({'id': p.id, 'what': 'failed', 'why': 'runtime'});
    await fromNative({'id': p.id, 'what': 'failed'});
    await pumpEventQueue();
    expect(heard.map((e) => (e as CanvasFailed).why), ['runtime', null]);
  });

  test('a failure is kept for a page made later, until the page loads again', () async {
    final p = ChannelCanvasPane();
    expect(p.failed, isNull);
    await fromNative({'id': p.id, 'what': 'failed', 'why': 'runtime'});
    expect(p.failed?.why, 'runtime', reason: 'nobody listened, it is still known');
    await fromNative({'id': p.id, 'what': 'ready'});
    expect(p.failed, isNull);
  });

  test('newCanvasPane makes channel panes until replaced', () {
    expect(newCanvasPane(), isA<ChannelCanvasPane>());
  });
}
