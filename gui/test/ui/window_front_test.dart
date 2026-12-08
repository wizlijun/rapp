import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/ui/window_front.dart';

void main() {
  late WindowFront front;

  /// As the window_manager plugin tells it.
  Future<void> window(WidgetTester t, String event) => t.binding.defaultBinaryMessenger.handlePlatformMessage(
      'window_manager', const StandardMethodCodec().encodeMethodCall(MethodCall('onEvent', {'eventName': event})), (_) {});

  void app(WidgetTester t, AppLifecycleState s) => t.binding.handleAppLifecycleStateChanged(s);

  testWidgets('a press brings the window to the front while it has no focus, and right after it got it', (t) async {
    front = WindowFront();
    expect(front.pressBrings, isFalse);
    await window(t, 'blur');
    expect(front.pressBrings, isTrue);
    await t.pump(const Duration(minutes: 1));
    expect(front.pressBrings, isTrue);
    await window(t, 'focus');
    expect(front.pressBrings, isTrue);
    await t.pump(const Duration(milliseconds: 290));
    expect(front.pressBrings, isTrue);
    await t.pump(const Duration(milliseconds: 20));
    expect(front.pressBrings, isFalse);
    // Told again, it was in front all the time.
    await window(t, 'focus');
    expect(front.pressBrings, isFalse);
    front.dispose();
  });

  testWidgets('on macOS the app has to be active too; elsewhere the window alone says it', (t) async {
    final mac = defaultTargetPlatform == TargetPlatform.macOS;
    front = WindowFront();
    app(t, AppLifecycleState.inactive);
    expect(front.pressBrings, mac);
    app(t, AppLifecycleState.resumed);
    expect(front.pressBrings, mac);
    await t.pump(const Duration(milliseconds: 310));
    expect(front.pressBrings, isFalse);
    front.dispose();
  }, variant: TargetPlatformVariant.desktop());
}
