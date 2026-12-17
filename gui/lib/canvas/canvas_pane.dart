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

  /// `rapp-do:open?node=…` or `rapp-do:place?node=…&x=…&y=…&width=…&height=…`; anything else, or anything like it
  /// (another case, a fragment, a backslash, a broken escape, a path that only comes out as `open` once read), is
  /// null.
  static CanvasDo? parse(String url) {
    const scheme = 'rapp-do:';
    if (!url.startsWith(scheme) || url.contains('#') || url.contains(r'\') || _badEscape.hasMatch(url)) return null;
    final q = url.indexOf('?');
    final action = url.substring(scheme.length, q < 0 ? url.length : q);
    if (action != 'open' && action != 'place') return null;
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
    if (action == 'open') return CanvasDoOpen(node);
    int? number(String key) {
      final s = query[key];
      return s != null && _int.hasMatch(s) ? int.tryParse(s) : null;
    }

    final x = number('x'), y = number('y'), width = number('width'), height = number('height');
    if (x == null || y == null || width == null || height == null) return null;
    return CanvasDoPlace(node, CanvasRect(x, y, width, height));
  }
}

/// The person tapped card or node [node].
final class CanvasDoOpen extends CanvasDo {
  const CanvasDoOpen(this.node);
  final String node;
}

/// The person dragged or resized container [node] to [r].
final class CanvasDoPlace extends CanvasDo {
  const CanvasDoPlace(this.node, this.r);
  final String node;
  final CanvasRect r;
}

/// The app's colours for the canvas page (`CanvasTheme`): the reader page's seven ([pageTheme]) and six more. The panel
/// goes as it looks on the page: Hologram's is white with a little alpha, which without it is a white block.
Map<String, String> canvasTheme(RappTokens t) {
  String hex(Color c) => '#${(c.toARGB32() & 0xFFFFFF).toRadixString(16).padLeft(6, '0')}';
  String rgba(Color c) {
    final v = c.toARGB32();
    final a = ((v >> 24) & 0xff) / 255;
    var alpha = a.toStringAsFixed(2);
    if (alpha.contains('.')) alpha = alpha.replaceFirst(RegExp(r'\.?0+$'), '');
    return 'rgba(${(v >> 16) & 0xff},${(v >> 8) & 0xff},${v & 0xff},$alpha)';
  }

  return {
    ...pageTheme(t),
    'on': hex(t.on), 'panel': hex(Color.alphaBlend(t.panel.first, t.bg)), 'ok': hex(t.ok), 'attention': hex(t.attention),
    'danger': hex(t.danger), 'tint': rgba(t.tint),
  };
}
