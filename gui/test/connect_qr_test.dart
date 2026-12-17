// 扫码加设备 (SF-261213-18): the code drawn on 本机 reads back as the connect string it was drawn from, and the reader
// the scanner uses finds it in a camera-like grey frame.
import 'dart:math';
import 'dart:typed_data';
import 'dart:ui' as ui;

import 'package:camera/camera.dart' show CameraException;
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:qr/qr.dart';
import 'package:rapp/connect_qr.dart';
import 'package:rapp/ui/add_device_form.dart' show scanWords;
import 'package:rapp/ui/qr_scan_page.dart';

import 'ui/helpers.dart';

/// A made-up connect string as long as a real one with a few addresses: never a real device's.
String fakeConnect([int seed = 7]) {
  const abc = 'abcdefghijklmnopqrstuvwxyz234567';
  final r = Random(seed);
  return 'rapp-connect:${List.generate(260, (_) => abc[r.nextInt(abc.length)]).join()}';
}

/// What the QR code on screen says, read from its pixels the way the scanner reads a frame.
Future<String?> readShownQr(WidgetTester tester) async {
  final boundary = tester.renderObject<RenderRepaintBoundary>(find.byKey(const Key('connect-qr-image')));
  return (await tester.runAsync<String?>(() async {
    final image = await boundary.toImage(pixelRatio: 2);
    final rgba = (await image.toByteData(format: ui.ImageByteFormat.rawRgba))!.buffer.asUint8List();
    final luma = Uint8List(image.width * image.height);
    for (var i = 0; i < luma.length; i++) {
      luma[i] = (rgba[i * 4] * 299 + rgba[i * 4 + 1] * 587 + rgba[i * 4 + 2] * 114) ~/ 1000;
    }
    return readQr(luma, stride: image.width, rows: image.height);
  }));
}

/// [text] as a grey frame: [scale] pixels a module, a white margin, rows padded to [stride] like a camera's Y plane.
(Uint8List, int, int) frameOf(String text, {int scale = 4, int margin = 40, int pad = 16}) {
  final qr = QrImage(QrCode(payload: QrPayload.fromString(text)));
  final side = qr.moduleCount * scale + 2 * margin;
  final stride = side + pad;
  final luma = Uint8List(stride * side)..fillRange(0, stride * side, 255);
  for (var y = 0; y < side; y++) {
    for (var x = 0; x < side; x++) {
      final r = (y - margin) ~/ scale, c = (x - margin) ~/ scale;
      if (y >= margin && x >= margin && r < qr.moduleCount && c < qr.moduleCount && qr.isDark(r, c)) {
        luma[y * stride + x] = 20;
      }
    }
  }
  return (luma, stride, side);
}

void main() {
  test('the reader finds the connect string in a padded grey frame, whole or cut to its centre', () {
    final text = fakeConnect();
    final (luma, stride, side) = frameOf(text);
    expect(readQr(luma, stride: stride, rows: side, width: side), text);
    expect(readQr(luma, stride: stride, rows: side, left: 10, top: 10, width: side - 20, height: side - 20), text);
  });

  test('a frame with no code, or a rectangle that does not fit, reads as nothing', () {
    final r = Random(1);
    final noise = Uint8List.fromList(List.generate(320 * 240, (_) => r.nextInt(256)));
    expect(readQr(noise, stride: 320, rows: 240), isNull);
    expect(readQr(Uint8List(320 * 240), stride: 320, rows: 240), isNull);
    expect(readQr(noise, stride: 320, rows: 240, left: 200, width: 200), isNull);
    expect(readQr(noise, stride: 320, rows: 240, top: 100, height: 200), isNull);
  });

  testWidgets('the drawn code reads back as the very string it was drawn from', (tester) async {
    final text = fakeConnect(3);
    await tester.pumpWidget(wrap(ConnectQr(text)));
    expect(await readShownQr(tester), text);
  });

  test('camera refusals are 去设置; any other camera error is no camera', () {
    for (final code in ['CameraAccessDenied', 'CameraAccessDeniedWithoutPrompt', 'CameraAccessRestricted']) {
      expect(scanResultFor(CameraException(code, null)), isA<ScanDenied>(), reason: code);
    }
    expect(scanResultFor(CameraException('cameraNotFound', null)), isA<ScanNoCamera>());
    expect(scanResultFor(CameraException('CameraPermissionsRequestOngoing', null)), isA<ScanNoCamera>());
  });

  test('phones and tablets scan; computers do not', () {
    for (final p in TargetPlatform.values) {
      expect(scanSupported(p), p == TargetPlatform.iOS || p == TargetPlatform.android, reason: '$p');
    }
  });

  test('the scan page asks for the code on the computer\'s rApp', () {
    expect(scanHint, '对准电脑上 rApp 的二维码');
  });

  testWidgets('the scan page shows that line under the camera', (tester) async {
    await tester.pumpWidget(wrap(Builder(builder: (c) => TextButton(
        onPressed: () => scanConnectQr(c), child: const Text('go')))));
    await tester.tap(find.text('go'));
    await tester.pump(); // one frame only: without a camera plugin the page closes itself later
    await tester.pump();
    expect(find.text('对准电脑上 rApp 的二维码'), findsOneWidget);
    expect(find.textContaining('「本机」页'), findsNothing);
  });

  test('scan outcomes in words: refused and no camera say so, the rest say nothing', () {
    expect(scanWords(const ScanDenied()), cameraDeniedText);
    expect(scanWords(const ScanNoCamera()), noCameraText);
    expect(scanWords(const ScanCancelled()), isNull);
    expect(scanWords(const ScanRead('x')), isNull);
  });
}
