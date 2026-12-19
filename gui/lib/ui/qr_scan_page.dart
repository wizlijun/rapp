// 扫码 on 添加设备 (SF-261213-18): the back camera until a QR code reads, then straight back with what it says. Phones
// and tablets only; computers paste the connect string instead. Frames stay in memory and are read on this device.
import 'dart:async';
import 'dart:isolate';

import 'package:camera/camera.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';

import '../connect_qr.dart' show readQr;
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import 'controls.dart';

/// How a scan ended.
sealed class ScanResult {
  const ScanResult();
}

/// A code was read; [text] is all it says, rApp's or not.
final class ScanRead extends ScanResult {
  const ScanRead(this.text);
  final String text;
}

/// Closed without a code: 取消, or the app left the front.
final class ScanCancelled extends ScanResult {
  const ScanCancelled();
}

/// The camera is not open to rApp (refused now or before, or restricted).
final class ScanDenied extends ScanResult {
  const ScanDenied();
}

/// No camera, or one that would not start.
final class ScanNoCamera extends ScanResult {
  const ScanNoCamera();
}

/// Opens the scanner and says how it ended.
typedef QrScanner = Future<ScanResult> Function(BuildContext context);

/// The line under the camera on the scan page.
String get scanHint => uiMNow.qrScanHint;

String get cameraDeniedText => uiMNow.qrScanCameraDenied;
String get noCameraText => uiMNow.qrScanNoCamera;

/// Phones and tablets scan; macOS, Windows and Linux have no 扫码.
bool scanSupported(TargetPlatform p) => p == TargetPlatform.iOS || p == TargetPlatform.android;

/// What a camera error means here: the permission codes of camera_avfoundation and camera_android_camerax, or else no
/// usable camera.
ScanResult scanResultFor(CameraException e) =>
    e.code.startsWith('CameraAccess') ? const ScanDenied() : const ScanNoCamera();

/// The scanner as a full-screen page.
Future<ScanResult> scanConnectQr(BuildContext context) async =>
    await Navigator.of(context).push<ScanResult>(
        MaterialPageRoute(fullscreenDialog: true, builder: (_) => const QrScanPage())) ??
    const ScanCancelled();

/// [_readFrame] on another isolate; top level, so the closure carries the frame and nothing else.
Future<String?> _readOff((Uint8List, int, int, int) frame) => Isolate.run(() => _readFrame(frame));

/// Reads the centre square of a Y plane; run off the UI isolate.
String? _readFrame((Uint8List, int, int, int) f) {
  final (bytes, stride, width, height) = f;
  final side = width < height ? width : height;
  return readQr(bytes, stride: stride, rows: height, left: (width - side) ~/ 2, top: (height - side) ~/ 2,
      width: side, height: side);
}

class QrScanPage extends StatefulWidget {
  const QrScanPage({super.key});

  @override
  State<QrScanPage> createState() => _QrScanPageState();
}

class _QrScanPageState extends State<QrScanPage> with WidgetsBindingObserver {
  CameraController? _camera;
  bool _reading = false;
  bool _done = false;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(_start());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    final c = _camera;
    _camera = null;
    if (c != null) unawaited(_stop(c));
    super.dispose();
  }

  static Future<void> _stop(CameraController c) async {
    try {
      if (c.value.isStreamingImages) await c.stopImageStream();
    } catch (_) {}
    await c.dispose();
  }

  /// Gone to the background or behind the lock screen: the camera is let go and the scan ends. Not on inactive: the
  /// permission prompt makes the app inactive while it asks.
  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    if (state == AppLifecycleState.paused || state == AppLifecycleState.hidden) _finish(const ScanCancelled());
  }

  void _finish(ScanResult r) {
    if (_done || !mounted) return;
    _done = true;
    Navigator.of(context).pop(r);
  }

  Future<void> _start() async {
    try {
      final cameras = await availableCameras();
      if (cameras.isEmpty) return _finish(const ScanNoCamera());
      final back = cameras.firstWhere((c) => c.lensDirection == CameraLensDirection.back, orElse: () => cameras.first);
      final c = CameraController(back, ResolutionPreset.high,
          enableAudio: false, imageFormatGroup: ImageFormatGroup.yuv420);
      await c.initialize();
      if (!mounted || _done) return unawaited(c.dispose());
      setState(() => _camera = c);
      await c.startImageStream(_frame);
    } on CameraException catch (e) {
      _finish(scanResultFor(e));
    } catch (_) {
      _finish(const ScanNoCamera());
    }
  }

  /// One frame at a time; frames that come while one is being read are dropped.
  void _frame(CameraImage image) {
    if (_reading || _done || image.planes.isEmpty) return;
    _reading = true;
    final y = image.planes.first;
    final frame = (Uint8List.fromList(y.bytes), y.bytesPerRow, image.width, image.height);
    _readOff(frame).then((text) {
      _reading = false;
      if (text != null) _finish(ScanRead(text));
    }, onError: (_) {
      _reading = false;
    });
  }

  @override
  Widget build(BuildContext context) {
    final c = _camera;
    return Scaffold(
      backgroundColor: Colors.black,
      body: SafeArea(
        child: Column(children: [
          Expanded(
            child: Stack(alignment: Alignment.center, children: [
              if (c != null && c.value.isInitialized) Center(child: CameraPreview(c)),
              IgnorePointer(
                child: FractionallySizedBox(
                  widthFactor: 0.7,
                  child: AspectRatio(
                    aspectRatio: 1,
                    child: DecoratedBox(
                      decoration: BoxDecoration(border: Border.all(color: Colors.white, width: 2)),
                    ),
                  ),
                ),
              ),
            ]),
          ),
          Padding(
            padding: const EdgeInsets.all(16),
            child: Text(context.uiMWords.qrScanHint,
                style: const TextStyle(color: Colors.white), textAlign: TextAlign.center),
          ),
          Padding(
            padding: const EdgeInsets.only(bottom: 16),
            child: RappButton.secondary(
                key: const Key('scan-cancel'), label: context.commonWords.cancel, onPressed: () => _finish(const ScanCancelled())),
          ),
        ]),
      ),
    );
  }
}
