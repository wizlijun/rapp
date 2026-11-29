import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/key_bar.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/unlock.dart';

void main() {
  test('iOS runs the hub in process and has no service, tray, window manager or detach', () {
    final c = PlatformCaps.forOs('ios');
    expect(c.hubInProcess, isTrue);
    expect(c.systemOpen, isTrue);
    expect(c.hasService, isFalse);
    expect(c.hasTray, isFalse);
    expect(c.hasWindowManager, isFalse);
    expect(c.canDetach, isFalse);
    expect(c.onlineUpdate, isFalse);
    expect(c.showsPorts, isFalse);
  });

  test('macOS keeps the desktop set', () {
    final c = PlatformCaps.forOs('macos');
    expect(c.canDetach, isTrue);
    expect(c.showsPorts, isTrue);
    expect([c.hasService, c.hasTray, c.hasWindowManager, c.onlineUpdate], everyElement(isTrue));
    expect([c.hubInProcess, c.systemOpen], everyElement(isFalse));
  });

  test('Linux and Windows stay as they are', () {
    for (final os in ['linux', 'windows']) {
      final c = PlatformCaps.forOs(os);
      expect(
        [c.hasService, c.hasTray, c.hasWindowManager, c.showsPorts, c.onlineUpdate],
        everyElement(isTrue),
        reason: os,
      );
      expect([c.hubInProcess, c.systemOpen], everyElement(isFalse), reason: os);
    }
    expect(PlatformCaps.forOs('linux').canDetach, isTrue);
    expect(PlatformCaps.forOs('windows').canDetach, isFalse);
  });

  test('caps_table', () {
    final mac = PlatformCaps.forOs('macos');
    expect(mac.workerSessions, isFalse);
    expect(mac.unlockStore, UnlockBackend.system);
    expect(mac.speechWorker, isFalse);
    expect(mac.speechReady, isTrue);
    expect(mac.relocateData, isTrue);
    expect(mac.ctrlIsAppModifier, isFalse);
    expect(mac.desktopChannel, isNull);
    expect(mac.trayIcon, 'assets/tray_icon.png');

    final linux = PlatformCaps.forOs('linux');
    expect(linux.workerSessions, isTrue);
    expect(linux.unlockStore, UnlockBackend.memory);
    expect(linux.speechWorker, isTrue);
    expect(linux.speechReady, isTrue);
    expect(linux.relocateData, isTrue);
    expect(linux.ctrlIsAppModifier, isTrue);
    expect(linux.desktopChannel, 'rapp/linux');
    expect(linux.trayIcon, 'assets/tray_icon.png');

    final win = PlatformCaps.forOs('windows');
    expect(win.workerSessions, isTrue);
    expect(win.unlockStore, UnlockBackend.system);
    expect(win.speechWorker, isTrue);
    expect(win.speechReady, isFalse);
    expect(win.relocateData, isTrue);
    expect(win.ctrlIsAppModifier, isTrue);
    expect(win.desktopChannel, 'rapp/windows');
    expect(win.trayIcon, 'assets/tray_icon.ico');

    final ios = PlatformCaps.forOs('ios');
    expect(ios.workerSessions, isFalse);
    expect(ios.unlockStore, UnlockBackend.system);
    expect(ios.speechWorker, isFalse);
    expect(ios.speechReady, isTrue);
    expect(ios.relocateData, isFalse);
    expect(ios.ctrlIsAppModifier, isFalse);
    expect(ios.desktopChannel, isNull);
    expect(ios.trayIcon, 'assets/tray_icon.png');
  });

  test('unlock_store_follows_caps', () {
    final prev = caps;
    addTearDown(() => caps = prev);

    caps = PlatformCaps.forOs('macos');
    var s = UnlockStore();
    expect(s.supported, isTrue);
    expect(s.memory, isFalse);

    caps = PlatformCaps.forOs('windows');
    s = UnlockStore();
    expect(s.supported, isTrue);
    expect(s.memory, isFalse);

    caps = PlatformCaps.forOs('linux');
    s = UnlockStore();
    expect(s.supported, isTrue);
    expect(s.memory, isTrue);

    caps = PlatformCaps.forOs('ios');
    s = UnlockStore();
    expect(s.supported, isTrue);
    expect(s.memory, isFalse);

    caps = const PlatformCaps();
    s = UnlockStore();
    expect(s.supported, isFalse);
    expect(s.memory, isFalse);
  });

  testWidgets('ctrl_does_not_collapse_key_bar_on_windows', (tester) async {
    final prev = caps;
    addTearDown(() => caps = prev);

    caps = PlatformCaps.forOs('windows');
    await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
    try {
      const aDown = KeyDownEvent(
        physicalKey: PhysicalKeyboardKey.keyA,
        logicalKey: LogicalKeyboardKey.keyA,
        timeStamp: Duration.zero,
      );
      expect(collapsesKeyBar(aDown), isFalse);

      caps = PlatformCaps.forOs('macos');
      expect(collapsesKeyBar(aDown), isTrue);
    } finally {
      await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
    }
  });
}
