// The reader on a computer (SF-261228-01): the same page as on a phone or tablet (gui/assets/pages/reader), in macOS's
// WKWebView (an AppKitView of type `rapp/reader`) or in Windows' WebView2 (a native child window over Flutter, which
// [CanvasHole] keeps a place for and places by `readerFrame`, as the canvas's is). The channel `rapp/reader` carries what
// a phone's reader calls carry over `rapp/ios` (readerBeside, readerUpdate, …) and what the page tells (readerOpen, pageUrl,
// readerPicked, readerFailed); on Windows also readerAvailable, readerCreate, readerFrame, readerFocus and readerClose, and
// the keyboard's way in and out of the page (readerFocused, readerFocusOut): a click in the page gives it the keyboard, Tab
// from Flutter goes into it and Tab past its end comes back. Linux has no reader: the Flutter viewer shows Markdown there.
import 'dart:async';
import 'dart:ui' show ViewFocusEvent, ViewFocusState;

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../canvas/canvas_hole.dart';
import '../ios_channel.dart';
import '../mobile_channel.dart';

/// The channel of the reader on a computer.
const deskReaderMethods = MethodChannel('rapp/reader');

/// What a reader on a computer is told by, and tells: the calls of a phone's reader over [deskReaderMethods].
final MobileChannel deskReaderChannel = IosChannel(deskReaderMethods);

/// How the reader's web view is on this computer: in Flutter's view tree (macOS), a child window over it (Windows), or
/// there is none (Linux, and a Windows without WebView2).
enum DeskReaderHost { embedded, child, none }

/// Where the system has the reader's web view. [windows]: whether Windows says WebView2 is there.
DeskReaderHost deskReaderHost(TargetPlatform platform, {bool windows = false}) => switch (platform) {
      TargetPlatform.macOS => DeskReaderHost.embedded,
      TargetPlatform.windows => windows ? DeskReaderHost.child : DeskReaderHost.none,
      _ => DeskReaderHost.none,
    };

/// Asks Windows whether WebView2 is there; false when it cannot say.
Future<bool> webView2There({MethodChannel channel = deskReaderMethods}) async {
  try {
    return await channel.invokeMethod<bool>('readerAvailable') ?? false;
  } on MissingPluginException {
    return false;
  } on PlatformException {
    return false;
  }
}

/// The reader's web view on a computer, made with the [params] a phone's platform view takes (`id`, `path`, `doc` or
/// `compare`, `theme`); [created] once the native side has it. Gone with this widget: `readerClose`.
class DeskReaderView extends StatefulWidget {
  const DeskReaderView(
      {super.key, required this.params, required this.created, required this.host, this.channel = deskReaderMethods, this.events});
  final Map<String, Object?> params;
  final VoidCallback created;
  final DeskReaderHost host;
  final MethodChannel channel;

  /// What the pages tell; [deskReaderChannel]'s when null.
  final Stream<PageEvent>? events;

  @override
  State<DeskReaderView> createState() => _DeskReaderViewState();
}

class _DeskReaderViewState extends State<DeskReaderView> with WidgetsBindingObserver {
  String get _id => widget.params['id']! as String;

  /// The reader's place in Flutter's focus order, on Windows: the web view is no widget, so Tab is told to it.
  final _node = FocusNode(debugLabel: 'reader');

  StreamSubscription<PageEvent>? _events;

  /// The page has the keyboard (readerFocused), till Tab leaves it (readerFocusOut).
  bool _pageHasKeys = false;

  @override
  void initState() {
    super.initState();
    if (widget.host == DeskReaderHost.child) {
      WidgetsBinding.instance.addObserver(this);
      _events = (widget.events ?? deskReaderChannel.pageEvents).where((e) => e.id == _id).listen(_on);
      unawaited(_create());
    }
  }

  void _on(PageEvent e) {
    if (!mounted) return;
    switch (e) {
      case ReaderFocused():
        // Only known: the page has the keyboard. No requestFocus here: Flutter's view has lost the keyboard to the page
        // and parked its focus, and a focus in it would make Flutter take the keyboard back (as the canvas does not).
        _pageHasKeys = true;
      case ReaderFocusOut(:final forward):
        // The native side gave Flutter's view the keyboard again: on from the reader, wherever Flutter's focus was.
        _pageHasKeys = false;
        _node.requestFocus();
        forward ? _node.nextFocus() : _node.previousFocus();
      case _:
        break;
    }
  }

  /// Flutter's focus came to the reader. By Tab (or Shift+Tab) the page is given the keyboard, at its first link (or
  /// its last). Any other way (the page itself had it, a menu closed, the app came back) it is not told: that would take
  /// it to its first link, and the top of the document. The native side gives the page the keyboard back after Alt+Tab.
  void _focused(bool has) {
    final keys = HardwareKeyboard.instance;
    if (!has || _pageHasKeys || !keys.isLogicalKeyPressed(LogicalKeyboardKey.tab)) return;
    unawaited(_call('readerFocus', {'id': _id, 'back': keys.isShiftPressed}));
  }

  Future<void> _create() async {
    if (await _call('readerCreate', widget.params) && mounted) widget.created();
  }

  /// False when the native side has no such method.
  Future<bool> _call(String method, Map<String, Object?> args) async {
    try {
      await widget.channel.invokeMethod<void>(method, args);
      return true;
    } on MissingPluginException {
      return false;
    } on PlatformException {
      return false;
    }
  }

  /// Flutter's view has the keyboard again (a click in Flutter, Alt+Tab): the page has not.
  @override
  void didChangeViewFocus(ViewFocusEvent event) {
    if (event.state == ViewFocusState.focused) _pageHasKeys = false;
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    unawaited(_events?.cancel());
    _node.dispose();
    unawaited(_call('readerClose', {'id': _id}));
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => switch (widget.host) {
        DeskReaderHost.child => Focus(
            focusNode: _node,
            onFocusChange: _focused,
            child: CanvasHole(onFrame: (f) => unawaited(_call('readerFrame', {'id': _id, ...f.toJson()}))),
          ),
        DeskReaderHost.embedded => AppKitView(
            viewType: 'rapp/reader',
            creationParams: widget.params,
            creationParamsCodec: const StandardMessageCodec(),
            onPlatformViewCreated: (_) => widget.created(),
          ),
        DeskReaderHost.none => const SizedBox.expand(),
      };
}
