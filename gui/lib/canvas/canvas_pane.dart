// The canvas page's shell as the Dart side sees it (canvas spec §10, plan C C5): an abstract [CanvasPane] the
// controller talks to, and [ChannelCanvasPane], which speaks to the native web view over the channel `rapp/canvas`.
// On iOS, Android and macOS the web view is a platform view; on Windows and Linux (plan D, DD1) it is a native child
// window over Flutter, which [CanvasHole] keeps a place for and places by `frame`.
import 'dart:async';
import 'dart:convert';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../platform_caps.dart';
import '../ui/tokens.dart';
import '../view/browser.dart' show platformPane;
import '../view/reader.dart' show pageTheme;
import 'canvas_hole.dart';
import 'canvas_link.dart' show CanvasRect;
import 'canvas_look.dart';

export 'canvas_look.dart';

/// The options of a whole `set` (plan B 「页面和外壳之间的约定」): always all three, since a `set` with only some of
/// them turns the missing `drag` and `touch` off.
class CanvasOpts {
  const CanvasOpts({required this.theme, required this.drag, required this.touch});

  /// [canvasTheme].
  final Map<String, String> theme;

  /// Containers can be dragged and resized (computers and tablets, D17).
  final bool drag;

  /// A touch screen: the page shows a line on how to move about until the first gesture.
  final bool touch;

  Map<String, Object?> toJson() => {'theme': theme, 'drag': drag, 'touch': touch};
}

/// What the native shell tells Dart about one pane.
sealed class CanvasEvent {
  const CanvasEvent();
}

/// The page has loaded (the first time, or again after its process died): it needs a whole `set`.
final class CanvasReady extends CanvasEvent {
  const CanvasReady();
}

/// The person tapped or dragged and the page asked for an action ([CanvasDo.parse] reads [url]).
final class CanvasDoUrl extends CanvasEvent {
  const CanvasDoUrl(this.url);
  final String url;

  @override
  bool operator ==(Object other) => other is CanvasDoUrl && other.url == url;

  @override
  int get hashCode => url.hashCode;

  @override
  String toString() => 'CanvasDoUrl($url)';
}

/// The page could not load or its process died and could not come back; [why] `runtime`: the system has no web view
/// to show it with (WebView2 on Windows, WebKitGTK on Linux).
final class CanvasFailed extends CanvasEvent {
  const CanvasFailed({this.why});
  final String? why;
}

/// The web view moved into a window of its own ([detached]) or back into the main window.
final class CanvasDetached extends CanvasEvent {
  const CanvasDetached(this.detached);
  final bool detached;

  @override
  bool operator ==(Object other) => other is CanvasDetached && other.detached == detached;

  @override
  int get hashCode => detached.hashCode;

  @override
  String toString() => 'CanvasDetached($detached)';
}

/// A press that the page reported as a hold ([CanvasDoHold]) ended (round-table spec §5.6, §13): where it was let go,
/// in logical pixels from the web view's top left ([x], [y], null when the shell cannot tell), or the system took the
/// touch away ([cancelled]). Only the shell says this, never the page, and only for a press it took a hold from.
final class CanvasHoldEnded extends CanvasEvent {
  const CanvasHoldEnded({this.x, this.y, this.cancelled = false});
  final double? x, y;
  final bool cancelled;

  @override
  bool operator ==(Object other) =>
      other is CanvasHoldEnded && other.x == x && other.y == y && other.cancelled == cancelled;

  @override
  int get hashCode => Object.hash(x, y, cancelled);

  @override
  String toString() => 'CanvasHoldEnded($x, $y${cancelled ? ', cancelled' : ''})';
}

/// The person closed the canvas's own window: the canvas is closed.
final class CanvasWindowClosed extends CanvasEvent {
  const CanvasWindowClosed();
}

/// The native web view that shows one canvas page.
abstract class CanvasPane {
  /// The web view, for the place the canvas takes.
  Widget view();

  /// What the shell says about this pane, from the time it is made until [close].
  Stream<CanvasEvent> get events;

  /// Draws [scene] anew (`rapp.set`).
  Future<void> set(Map<String, Object?> scene, CanvasOpts opts);

  /// Applies a change package (`rapp.patch`).
  Future<void> patch(Map<String, Object?> p);

  /// New colours ([canvasTheme]).
  Future<void> theme(Map<String, String> t);

  /// The whole canvas into the window.
  Future<void> fit();

  /// Frames card [node] (its report is open); null frames none.
  Future<void> select(String? node);

  /// The web view can leave the main window for one of its own.
  bool get canDetach;

  /// The web view is in a window of its own now (the last [CanvasDetached] said so, and no [CanvasWindowClosed] since).
  /// A page made again reads it instead of placing a second view.
  bool get detached;

  /// The last [CanvasFailed], until the page loads again ([CanvasReady]). A page made after it reads it: the shell may
  /// say it before anyone listens (Windows and Linux say a missing web view right after `create`).
  CanvasFailed? get failed;

  /// Moves the web view into a window of its own titled [title]; the page is not loaded again.
  Future<void> detach(String title);

  /// Moves it back into the main window.
  Future<void> attach();

  /// Brings the canvas's own window to the front.
  Future<void> raise();

  /// Brings the main window to the front (a report from the canvas's own window shows there, C2).
  Future<void> showMain();

  /// Drops the web view (and its window); [events] ends.
  Future<void> close();
}

/// The web view is a native child window over Flutter that the pane makes itself (`create`) and places (`frame`):
/// Windows and Linux.
bool get canvasNativeChild =>
    defaultTargetPlatform == TargetPlatform.windows || defaultTargetPlatform == TargetPlatform.linux;

/// Makes the pane for a canvas that opens. Tests and plan D put their own in.
CanvasPane Function() newCanvasPane = ChannelCanvasPane.new;

/// The channel every [ChannelCanvasPane] talks over; the native side answers with `event`.
const canvasChannel = MethodChannel('rapp/canvas');

/// A native web view that knows it by [id]: on iOS, Android and macOS a platform view (`UiKitView`, `AndroidView`,
/// `AppKitView` of type `rapp/canvas`); on Windows and Linux ([canvasNativeChild]) one the pane asks for with `create`
/// and places with `frame` (plan D). Scenes, packages and themes go as JSON strings.
class ChannelCanvasPane implements CanvasPane {
  ChannelCanvasPane() : id = 'canvas-${++_made}' {
    _open[id] = this;
    canvasChannel.setMethodCallHandler(_heard);
    if (canvasNativeChild) unawaited(_call('create'));
  }

  final String id;
  final _events = StreamController<CanvasEvent>.broadcast();

  static int _made = 0;
  static final _open = <String, ChannelCanvasPane>{};

  @override
  bool detached = false;

  @override
  CanvasFailed? failed;

  /// One `event {id, what, url?}` from the native side, for the pane with that id.
  static Future<Object?> _heard(MethodCall call) async {
    if (call.method != 'event') return null;
    final args = call.arguments;
    if (args is! Map) return null;
    final pane = _open[args['id']];
    final url = args['url'];
    final event = switch (args['what']) {
      'ready' => const CanvasReady(),
      'do' when url is String => CanvasDoUrl(url),
      'failed' => CanvasFailed(why: args['why'] is String ? args['why'] as String : null),
      'detached' => const CanvasDetached(true),
      'attached' => const CanvasDetached(false),
      'closed' => const CanvasWindowClosed(),
      'up' => CanvasHoldEnded(
          x: args['x'] is num ? (args['x'] as num).toDouble() : null,
          y: args['y'] is num ? (args['y'] as num).toDouble() : null,
          cancelled: args['cancel'] == true,
        ),
      _ => null,
    };
    if (pane == null || event == null) return null;
    switch (event) {
      case CanvasDetached(:final detached):
        pane.detached = detached;
      case CanvasWindowClosed():
        pane.detached = false;
      case CanvasFailed():
        pane.failed = event;
      case CanvasReady():
        pane.failed = null;
      default:
        break;
    }
    pane._events.add(event);
    return null;
  }

  Future<void> _call(String method, [Map<String, Object?> more = const {}]) async {
    try {
      await canvasChannel.invokeMethod<void>(method, {'id': id, ...more});
    } on MissingPluginException {
      // No native side for this (a platform without the method): nothing to do.
    }
  }

  @override
  Widget view() {
    // Keyed by pane: a page that switches canvases makes a new hole, which reports its place to the new pane.
    if (canvasNativeChild) return CanvasHole(key: ValueKey(id), onFrame: (f) => unawaited(_call('frame', f.toJson())));
    final params = <String, Object?>{'id': id};
    if (caps.canvas == CanvasHost.embedded) {
      return AppKitView(
        viewType: 'rapp/canvas',
        creationParams: params,
        creationParamsCodec: const StandardMessageCodec(),
      );
    }
    return platformPane('rapp/canvas', params);
  }

  @override
  Stream<CanvasEvent> get events => _events.stream;

  @override
  Future<void> set(Map<String, Object?> scene, CanvasOpts opts) =>
      _call('set', {'scene': jsonEncode(scene), 'opts': jsonEncode(opts.toJson())});

  @override
  Future<void> patch(Map<String, Object?> p) => _call('patch', {'patch': jsonEncode(p)});

  @override
  Future<void> theme(Map<String, String> t) => _call('theme', {'theme': jsonEncode(t)});

  @override
  Future<void> fit() => _call('fit');

  @override
  Future<void> select(String? node) => _call('select', {'node': ?node});

  @override
  bool get canDetach => switch (defaultTargetPlatform) {
        TargetPlatform.macOS || TargetPlatform.windows || TargetPlatform.linux => true,
        _ => false,
      };

  @override
  Future<void> detach(String title) => _call('detach', {'title': title});

  @override
  Future<void> attach() => _call('attach');

  @override
  Future<void> raise() => _call('raise');

  @override
  Future<void> showMain() => _call('showMain');

  @override
  Future<void> close() async {
    _open.remove(id);
    await _events.close();
    await _call('close');
  }
}

/// An action the page asked for (`rapp-do:`), read from the url of a [CanvasDoUrl].
sealed class CanvasDo {
  const CanvasDo();

  static final _int = RegExp(r'^-?\d+$');

  /// A `%` that does not start an escape (Dart would keep it as it is).
  static final _badEscape = RegExp(r'%(?![0-9A-Fa-f]{2})');

  /// `rapp-do:open?node=…`, `rapp-do:place?node=…&x=…&y=…&width=…&height=…` or `rapp-do:hold?node=…` with the same four
  /// numbers (round-table spec §13: where the held node is in the page's view); anything else, or anything like it
  /// (another case, a fragment, a backslash, a broken escape, a path that only comes out as `open` once read), is
  /// null.
  static CanvasDo? parse(String url) {
    const scheme = 'rapp-do:';
    if (!url.startsWith(scheme) || url.contains('#') || url.contains(r'\') || _badEscape.hasMatch(url)) return null;
    final q = url.indexOf('?');
    final action = url.substring(scheme.length, q < 0 ? url.length : q);
    if (action != 'open' && action != 'place' && action != 'hold') return null;
    final Map<String, String> query;
    try {
      query = Uri.parse(url).queryParameters;
    } on FormatException {
      return null;
    } on ArgumentError {
      return null;
    }
    final node = query['node'];
    if (node == null || node.isEmpty) return null;
    int? number(String key) {
      final s = query[key];
      return s != null && _int.hasMatch(s) ? int.tryParse(s) : null;
    }

    final x = number('x'), y = number('y'), width = number('width'), height = number('height');
    final whole = x != null && y != null && width != null && height != null;
    // An open may say where it was tapped (a line of the round table, rt-line); without the four numbers it is an open all
    // the same.
    if (action == 'open') return CanvasDoOpen(node, at: whole ? CanvasRect(x, y, width, height) : null);
    if (!whole) return null;
    final r = CanvasRect(x, y, width, height);
    return action == 'hold' ? CanvasDoHold(node, r, menu: query['menu'] == '1') : CanvasDoPlace(node, r);
  }
}

/// The person tapped card or node [node]; [at]: where, in the page's view (CSS pixels), when the page says so (a line
/// of the round table: `&x=&y=&width=0&height=0`).
final class CanvasDoOpen extends CanvasDo {
  const CanvasDoOpen(this.node, {this.at});
  final String node;
  final CanvasRect? at;
}

/// The person pressed and held node [node] (round-table spec §5.6); [r] is where the page says it is in its view, in
/// CSS pixels. What happens next is the app's: the shell tells when the press ends ([CanvasHoldEnded]).
final class CanvasDoHold extends CanvasDo {
  const CanvasDoHold(this.node, this.r, {this.menu = false});
  final String node;
  final CanvasRect r;

  /// Held off the seat's avatar (`&menu=1`): for what can be done with the seat (设为上位), not to talk.
  final bool menu;
}

/// The person dragged or resized container [node] to [r].
final class CanvasDoPlace extends CanvasDo {
  const CanvasDoPlace(this.node, this.r);
  final String node;
  final CanvasRect r;
}

/// The canvas page's colours and look (`CanvasTheme`, plan B 「页面和外壳之间的约定」) in [look]: [CanvasLook.rapp] takes them
/// from [t], the app's theme (the reader page's seven, six more, and the look: light or dark, fonts, corners, line width,
/// glow, flat for e-ink); [CanvasLook.light] and [CanvasLook.dark] are the system's standard looks, whatever [t] is.
Map<String, String> canvasTheme(RappTokens t, [CanvasLook look = CanvasLook.rapp]) => switch (look) {
      CanvasLook.rapp => _rappLook(t),
      CanvasLook.light => systemLightLook,
      CanvasLook.dark => systemDarkLook,
    };

/// A colour for CSS: `#rrggbb` when it is opaque, `rgba(r,g,b,a)` (two places of alpha) when it is not.
String cssColour(Color c, {bool alpha = false}) {
  final v = c.toARGB32();
  final a = (v >> 24) & 0xff;
  if (a == 0xff && !alpha) return '#${(v & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';
  var s = (a / 255).toStringAsFixed(2);
  if (s.contains('.')) s = s.replaceFirst(RegExp(r'\.?0+$'), '');
  return 'rgba(${(v >> 16) & 0xff},${(v >> 8) & 0xff},${v & 0xff},$s)';
}

/// A fill for CSS: one colour, or a gradient from top to bottom ([RappTokens.panel]'s two).
String _fill(List<Color> f) =>
    f.length < 2 ? cssColour(f.first) : 'linear-gradient(${f.map(cssColour).join(', ')})';

/// A number of px for CSS: no `.0`.
String _px(double v) => v == v.roundToDouble() ? '${v.round()}' : '$v';

Map<String, String> _rappLook(RappTokens t) {
  return {
    ...pageTheme(t),
    // The panel goes as it looks on the page (it is under what floats over the canvas, the zoom bar): Hologram's is white
    // with a little alpha, which without the page under it is a white block. The cards' own fill keeps the alpha (panelFill).
    // The line keeps its alpha (Hologram's is see-through); pageTheme's hex would make it solid.
    'line': cssColour(t.line),
    'on': cssColour(t.on), 'panel': cssColour(Color.alphaBlend(t.panel.first, t.bg)), 'ok': cssColour(t.ok),
    'attention': cssColour(t.attention), 'danger': cssColour(t.danger), 'tint': cssColour(t.tint, alpha: true),
    // The boxes are a thin see-through wash of the theme's colour (canvas.css, canvas_glass_test.dart).
    'boxes': 'glass',
    'scheme': t.bg.computeLuminance() > 0.5 ? 'light' : 'dark',
    // The page's web view cannot load the fonts the app ships (its CSP has no font-src), so it writes in the system's:
    // the app's Inter and JetBrains Mono would only show where someone installed them.
    'font': t.monoBody ? _systemMono : _systemFont,
    'mono': _systemMono,
    'radius': _px(t.r),
    'stroke': _px(t.stroke),
    'flat': '${t.eink}',
    'glow': t.glow.isEmpty ? 'none' : cssColour(t.glow.first.color),
    'textGlow': t.textGlow.isEmpty
        ? 'none'
        : t.textGlow.map((s) => '0 0 ${_px(s.blurRadius)}px ${cssColour(s.color)}').join(', '),
    // The overview's cards have no shadow in any theme.
    'shadow': 'none',
    'panelFill': _fill(t.panel),
    'raiseFill': _fill(t.raise),
    'info': cssColour(t.info),
    'fault': cssColour(t.fault),
    'select': cssColour(t.select),
    'attentionInk': cssColour(t.attentionInk),
    'attentionText': cssColour(t.attention),
    'warnText': cssColour(t.warn),
    'heading': cssColour(t.on),
  };
}

const _systemFont =
    '-apple-system, BlinkMacSystemFont, system-ui, "PingFang SC", "Hiragino Sans GB", "Noto Sans CJK SC", "Microsoft YaHei", "Segoe UI", sans-serif';
const _systemMono =
    'ui-monospace, "SF Mono", Menlo, Consolas, "Cascadia Mono", "Noto Sans Mono", "PingFang SC", "Noto Sans CJK SC", "Microsoft YaHei", monospace';

/// 浅色: the system's light look (macOS and iOS system colours: white cards on the window grey, label and secondary
/// label greys, the separator, system blue, green, orange and red), its font, small corners, a soft shadow.
const systemLightLook = {
  'bg': '#f5f5f7', 'text': '#1d1d1f', 'muted': '#6e6e73', 'line': '#d2d2d7', 'raise': '#ffffff',
  'link': '#007aff', 'warn': '#ff9500',
  'on': '#34c759', 'panel': '#ffffff', 'ok': '#34c759', 'attention': '#ff9500', 'danger': '#ff3b30',
  'tint': 'rgba(0,122,255,0.08)',
  'boxes': 'solid', 'scheme': 'light', 'font': _systemFont, 'mono': _systemMono, 'radius': '8', 'stroke': '1', 'flat': 'false',
  'glow': 'none', 'textGlow': 'none', 'shadow': '0 1px 2px rgba(0,0,0,0.06), 0 1px 3px rgba(0,0,0,0.08)',
  'panelFill': '#ffffff', 'raiseFill': '#ffffff',
  'info': '#007aff', 'fault': '#ff3b30', 'select': '#007aff', 'attentionInk': '#1d1d1f', 'heading': '#1d1d1f',
  // System orange is for lamps and fills: as words on white it is about 2:1. Words in a deeper orange (about 5:1).
  'attentionText': '#c93400', 'warnText': '#c93400',
};

/// 深色: the system's dark look (the dark counterparts of [systemLightLook]).
const systemDarkLook = {
  'bg': '#1e1e1e', 'text': '#f5f5f7', 'muted': '#98989d', 'line': '#3d3d41', 'raise': '#2c2c2e',
  'link': '#0a84ff', 'warn': '#ff9f0a',
  'on': '#30d158', 'panel': '#2c2c2e', 'ok': '#30d158', 'attention': '#ff9f0a', 'danger': '#ff453a',
  'tint': 'rgba(10,132,255,0.16)',
  'boxes': 'solid', 'scheme': 'dark', 'font': _systemFont, 'mono': _systemMono, 'radius': '8', 'stroke': '1', 'flat': 'false',
  'glow': 'none', 'textGlow': 'none', 'shadow': '0 1px 3px rgba(0,0,0,0.45)',
  'panelFill': '#2c2c2e', 'raiseFill': '#3a3a3c',
  'info': '#0a84ff', 'fault': '#ff453a', 'select': '#0a84ff', 'attentionInk': '#000000', 'heading': '#f5f5f7',
  'attentionText': '#ff9f0a', 'warnText': '#ff9f0a',
};
