// The reader on a computer (SF-261228-01): the same page as on a phone or tablet (gui/assets/pages/reader), in macOS's
// WKWebView (an AppKitView of type `rapp/reader`) or in Windows' WebView2 (a native child window over Flutter, which
// [CanvasHole] keeps a place for and places by `readerFrame`, as the canvas's is). The channel `rapp/reader` carries what
// a phone's reader calls carry over `rapp/ios` (readerBeside, readerUpdate, …) and what the page tells (readerOpen, pageUrl,
// readerPicked, readerFailed); on Windows also readerAvailable, readerCreate, readerFrame and readerClose. Linux has no
// reader: the Flutter viewer shows Markdown there.
import 'dart:async';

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
  const DeskReaderView({super.key, required this.params, required this.created, required this.host, this.channel = deskReaderMethods});
  final Map<String, Object?> params;
  final VoidCallback created;
  final DeskReaderHost host;
  final MethodChannel channel;

  @override
  State<DeskReaderView> createState() => _DeskReaderViewState();
}

class _DeskReaderViewState extends State<DeskReaderView> {
  String get _id => widget.params['id']! as String;

  @override
  void initState() {
    super.initState();
    if (widget.host == DeskReaderHost.child) unawaited(_create());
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

  @override
  void dispose() {
    unawaited(_call('readerClose', {'id': _id}));
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => switch (widget.host) {
        DeskReaderHost.child => CanvasHole(onFrame: (f) => unawaited(_call('readerFrame', {'id': _id, ...f.toJson()}))),
        DeskReaderHost.embedded => AppKitView(
            viewType: 'rapp/reader',
            creationParams: widget.params,
            creationParamsCodec: const StandardMessageCodec(),
            onPlatformViewCreated: (_) => widget.created(),
          ),
        DeskReaderHost.none => const SizedBox.expand(),
      };
}
