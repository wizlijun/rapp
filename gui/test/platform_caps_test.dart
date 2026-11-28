import 'package:flutter/foundation.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/platform_caps.dart';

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
      expect([c.hasService, c.hasTray, c.hasWindowManager, c.showsPorts, c.onlineUpdate], everyElement(isTrue), reason: os);
      expect([c.hubInProcess, c.systemOpen], everyElement(isFalse), reason: os);
    }
    expect(PlatformCaps.forOs('linux').canDetach, isTrue);
    expect(PlatformCaps.forOs('windows').canDetach, isFalse);
  });

  test('android caps', () {
    final c = PlatformCaps.forOs('android');
    expect([c.hubInProcess, c.hasService, c.canDetach, c.systemOpen, c.systemLinks, c.opensFolders, c.onlineUpdate],
        [true, false, false, true, true, true, false]);
    expect([c.fileActions, c.sharesDataRoot], [true, false]);
    expect(c.secretStore, SecretStore.keystore);
    expect(PlatformCaps.forOs('linux').secretStore, SecretStore.memory);
    expect(PlatformCaps.forOs('macos').secretStore, SecretStore.keychain);
    expect(PlatformCaps.forOs('ios').secretStore, SecretStore.keychain);
    expect(PlatformCaps.forOs('windows').secretStore, SecretStore.none);
  });

  test('the secret store is called 系统密钥库 on android, 钥匙串 elsewhere', () {
    final saved = caps;
    addTearDown(() => caps = saved);
    for (final (os, name) in [('android', '系统密钥库'), ('ios', '钥匙串'), ('macos', '钥匙串'), ('linux', '钥匙串')]) {
      caps = PlatformCaps.forOs(os);
      expect(secretStoreName, name, reason: os);
    }
  });

  test('links open through the system on iOS and Android only; folders open everywhere; only android hides the data root and has file actions', () {
    for (final os in ['ios', 'android']) {
      expect(PlatformCaps.forOs(os).systemLinks, isTrue, reason: os);
    }
    for (final os in ['macos', 'linux', 'windows']) {
      expect(PlatformCaps.forOs(os).systemLinks, isFalse, reason: os);
    }
    for (final os in ['ios', 'android', 'macos', 'linux', 'windows']) {
      final c = PlatformCaps.forOs(os);
      expect(c.opensFolders, isTrue, reason: os);
      expect([c.fileActions, c.sharesDataRoot], os == 'android' ? [true, false] : [false, true], reason: os);
    }
  });

  // lastHardwareKey is global: clear it first, then compare with "now", so keys seen by earlier tests do not matter.
  // The variant sets and restores the target platform, so a failing expect cannot leak into later tests.
  testWidgets('android counts as touch for pinch and the hardware keyboard', (t) async {
    lastHardwareKey = null;
    expect(pinchZoom, isTrue);
    expect(hardwareKeyboard(now: DateTime.now()), isFalse, reason: 'no key seen');
  }, variant: TargetPlatformVariant.only(TargetPlatform.android));

  testWidgets('desktop targets never pinch and always have a hardware keyboard', (t) async {
    expect(pinchZoom, isFalse);
    expect(hardwareKeyboard(), isTrue);
  }, variant: TargetPlatformVariant({TargetPlatform.macOS, TargetPlatform.linux, TargetPlatform.windows}));
}
