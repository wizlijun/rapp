import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/frame_sink.dart';
import 'package:rapp/ui/debug_panel.dart';

class _Inner implements FrameSink {
  final decoded = <(int, int)>[];
  final retired = <ui.Image?>[];
  @override
  Future<ui.Image> decode(Uint8List bgra, int width, int height) {
    decoded.add((width, height));
    return Completer<ui.Image>().future; // never needed here
  }

  @override
  void retire(ui.Image? image) => retired.add(image);
}

void main() {
  testWidgets('the key log shows Ctrl held with C', (t) async {
    final log = KeyLog()..install();
    addTearDown(log.uninstall);
    await t.pumpWidget(MaterialApp(home: Scaffold(body: DebugPanel(keys: log, frames: () => 0))));
    await simulateKeyDownEvent(LogicalKeyboardKey.controlLeft);
    await simulateKeyDownEvent(LogicalKeyboardKey.keyC);
    await t.pump();
    expect(find.text('down C ctrl=1 meta=0 alt=0 shift=0'), findsOneWidget);
    // Let go, so no key stays pressed for the next test.
    await simulateKeyUpEvent(LogicalKeyboardKey.keyC);
    await simulateKeyUpEvent(LogicalKeyboardKey.controlLeft);
    await t.pump();
  });

  testWidgets('frames per second comes from the counter', (t) async {
    var n = 0;
    await t.pumpWidget(MaterialApp(home: Scaffold(body: DebugPanel(keys: KeyLog(), frames: () => n))));
    expect(find.text('画面 0 帧/秒'), findsOneWidget);
    n += 24;
    await t.pump(const Duration(seconds: 1));
    expect(find.text('画面 24 帧/秒'), findsOneWidget);
    n += 10;
    await t.pump(const Duration(seconds: 1));
    expect(find.text('画面 10 帧/秒'), findsOneWidget, reason: 'the difference, not the total');
  });

  test('CountingFrameSink counts each decode and hands it on', () {
    final inner = _Inner();
    final s = CountingFrameSink(inner);
    expect(s.count, 0);
    unawaited(s.decode(Uint8List(4), 1, 1));
    unawaited(s.decode(Uint8List(8), 2, 1));
    s.retire(null);
    expect(s.count, 2);
    expect(inner.decoded, [(1, 1), (2, 1)]);
    expect(inner.retired, [null]);
  });
}
