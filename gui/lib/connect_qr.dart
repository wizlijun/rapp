// 扫码加设备 (SF-261213-18): the connect string as a QR code, drawn here in memory only, and read back from a camera
// frame. The code is the connect string itself, not a link: a system camera that reads it has nowhere to send it.
import 'dart:async';
import 'dart:typed_data';

import 'package:flutter/material.dart';
import 'package:qr/qr.dart';
import 'package:window_manager/window_manager.dart';
import 'package:zxing2/qrcode.dart';

import 'l10n/root/root_now.dart';
import 'l10n/words.dart';
import 'platform_caps.dart';
import 'ui/controls.dart';
import 'ui/popup_motion.dart';
import 'ui/tokens.dart';

/// Under the code, word for word from the request.
String get qrHint => rootNow.connectQrHint;

/// A code that holds no connect string.
String get notRappCode => rootNow.connectQrNotRapp;

/// How long the code stays up; to see it again, press again.
const qrShownFor = Duration(seconds: 60);

/// [text] as a QR code, dark on white with its quiet zone, whatever the theme: scanners need the contrast.
class ConnectQr extends StatelessWidget {
  const ConnectQr(this.text, {super.key, this.size = 240});
  final String text;
  final double size;

  @override
  Widget build(BuildContext context) => RepaintBoundary(
        key: const Key('connect-qr-image'),
        child: CustomPaint(size: Size.square(size), painter: _QrPainter(QrImage(QrCode(payload: QrPayload.fromString(text))))),
      );
}

class _QrPainter extends CustomPainter {
  _QrPainter(this.image);
  final QrImage image;

  /// The blank border the standard asks for, in modules.
  static const quiet = 4;

  @override
  void paint(Canvas canvas, Size size) {
    final n = image.moduleCount;
    final cell = size.shortestSide / (n + 2 * quiet);
    canvas.drawRect(Offset.zero & size, Paint()..color = const Color(0xFFFFFFFF));
    final dark = Path();
    for (var r = 0; r < n; r++) {
      var c = 0;
      while (c < n) {
        if (!image.isDark(r, c)) {
          c++;
          continue;
        }
        final start = c;
        while (c < n && image.isDark(r, c)) {
          c++;
        }
        // One rect per dark run, a hair taller so rows meet without seams.
        dark.addRect(Rect.fromLTWH((quiet + start) * cell, (quiet + r) * cell, (c - start) * cell, cell + 0.5));
      }
    }
    canvas.drawPath(dark, Paint()..color = const Color(0xFF000000));
  }

  @override
  bool shouldRepaint(_QrPainter old) => !identical(old.image, image);
}

/// What a QR code in a grey picture says; null when there is none to read. [luma] holds one byte per pixel, rows
/// [stride] apart (a camera's Y plane); only the [width] x [height] part at [left], [top] is searched.
String? readQr(Uint8List luma, {required int stride, required int rows, int left = 0, int top = 0, int? width, int? height}) {
  try {
    final source = _Luma(luma, stride, left, top, width ?? stride - left, height ?? rows - top);
    if (left < 0 || top < 0 || source.width <= 0 || source.height <= 0) return null;
    if (top + source.height > rows || (top + source.height - 1) * stride + left + source.width > luma.length) return null;
    return QRCodeReader().decode(BinaryBitmap(HybridBinarizer(source))).text;
  } catch (_) {
    // Nothing readable in this frame (or a frame that does not add up): try the next one. Never logged.
    return null;
  }
}

/// A grey picture with a row stride, cut to a rectangle: a camera's Y plane as it comes, without a copy.
class _Luma extends LuminanceSource {
  _Luma(Uint8List bytes, this._stride, this._left, this._top, int width, int height)
      : _data = Int8List.view(bytes.buffer, bytes.offsetInBytes, bytes.length),
        super(width, height);
  final Int8List _data;
  final int _stride, _left, _top;

  @override
  Int8List getRow(int y, Int8List? row) {
    final start = (_top + y) * _stride + _left;
    final out = row != null && row.length >= width ? row : Int8List(width);
    out.setRange(0, width, _data, start);
    return out;
  }

  @override
  Int8List getMatrix() {
    final out = Int8List(width * height);
    for (var y = 0; y < height; y++) {
      out.setRange(y * width, (y + 1) * width, _data, (_top + y) * _stride + _left);
    }
    return out;
  }
}

/// Shows [text] as a code over the page until 收起, [qrShownFor], or this app leaving the front (another window, the
/// lock screen, the background), whichever comes first.
Future<void> showConnectQr(BuildContext context, String text) => showDialog<void>(
      context: context,
      animationStyle: popupMotion(context),
      builder: (_) => ConnectQrDialog(text: text),
    );

/// [text] as a code that folds itself away: [onHide] is called, once, after [qrShownFor], or as soon as this app leaves
/// the front (another window, the lock screen, the background), its window loses focus, or it is minimized. Drawn in
/// memory only. Used by the dialog and by the first-run card.
class QrShown extends StatefulWidget {
  const QrShown({super.key, required this.text, required this.onHide, this.size = 240});
  final String text;
  final VoidCallback onHide;
  final double size;

  @override
  State<QrShown> createState() => _QrShownState();
}

class _QrShownState extends State<QrShown> with WidgetsBindingObserver, WindowListener {
  Timer? _timer;
  bool _hidden = false;
  late final bool _window = caps.hasWindowManager;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    if (_window) windowManager.addListener(this);
    _timer = Timer(qrShownFor, _hide);
    // Drawn after the app left the front (the code was on its way meanwhile): folded at once, nothing else would.
    final now = WidgetsBinding.instance.lifecycleState;
    if (now != null && now != AppLifecycleState.resumed) WidgetsBinding.instance.addPostFrameCallback((_) => _hide());
  }

  @override
  void dispose() {
    _timer?.cancel();
    WidgetsBinding.instance.removeObserver(this);
    if (_window) windowManager.removeListener(this);
    super.dispose();
  }

  void _hide() {
    if (_hidden || !mounted) return;
    _hidden = true;
    _timer?.cancel();
    widget.onHide();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state != AppLifecycleState.resumed) _hide();
  }

  /// The window lost focus without the app going inactive (another of this app's own windows does not count).
  @override
  void onWindowBlur() => _hide();

  @override
  void onWindowMinimize() => _hide();

  @override
  Widget build(BuildContext context) => ConnectQr(widget.text, size: widget.size);
}

class ConnectQrDialog extends StatefulWidget {
  const ConnectQrDialog({super.key, required this.text});
  final String text;

  @override
  State<ConnectQrDialog> createState() => _ConnectQrDialogState();
}

class _ConnectQrDialogState extends State<ConnectQrDialog> {
  bool _closed = false;

  void _close() {
    if (_closed || !mounted) return;
    _closed = true;
    Navigator.of(context).pop();
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return AlertDialog(
      key: const Key('connect-qr'),
      title: Text(context.rootWords.connectQrTitle),
      content: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 280),
        child: Column(mainAxisSize: MainAxisSize.min, children: [
          QrShown(text: widget.text, onHide: _close),
          const SizedBox(height: 12),
          Text(context.rootWords.connectQrHint, key: const Key('connect-qr-hint'), style: TextStyle(color: t.muted)),
        ]),
      ),
      actions: [RappButton.primary(key: const Key('connect-qr-close'), label: context.commonWords.hide, onPressed: _close)],
    );
  }
}
