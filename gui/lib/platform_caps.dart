// What this platform has: a service process, a tray, window management, detachable windows, online updates, the
// port panel, and how folders and links open. The call sites that differ on iOS ask here, not `Platform.isXxx`.
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'ui/tokens.dart' show touchPlatform;

/// Where the unlock password lives: nowhere, this run's memory, the system Keychain, or the Android Keystore.
enum SecretStore { none, memory, keychain, keystore }

class PlatformCaps {
  const PlatformCaps({
    this.hubInProcess = false,
    this.hasService = false,
    this.hasTray = false,
    this.hasWindowManager = false,
    this.canDetach = false,
    this.onlineUpdate = false,
    this.showsPorts = false,
    this.systemOpen = false,
    this.secretStore = SecretStore.none,
    this.systemLinks = false,
    this.opensFolders = true,
    this.fileActions = false,
    this.sharesDataRoot = true,
  });

  /// The hub runs inside the app over dart:ffi (iOS), not as the `rapp-hub` child process.
  final bool hubInProcess;

  /// A `rapp-service` runs beside the GUI (its status, password, relay and key live there).
  final bool hasService;
  final bool hasTray;
  final bool hasWindowManager;

  /// A session's window can leave the main window.
  final bool canDetach;

  /// The service's 版本与升级 (UpdateSection).
  final bool onlineUpdate;

  /// The port-sharing panels.
  final bool showsPorts;

  /// Folder opens hand off to the system through [mobileChannel] (iOS share sheet / Android share), not a child process.
  final bool systemOpen;

  /// Where the 解锁口令 is kept.
  final SecretStore secretStore;

  /// Links open through the system API ([mobileChannel]), not a child process.
  final bool systemLinks;

  /// There is somewhere to open a folder (a file manager, or the share sheet); false hides those buttons.
  final bool opensFolders;

  /// A received file's row has 打开 and 分享.
  final bool fileActions;

  /// 打开数据目录 is offered. Android shares folders but not the data root (the identity key is in it).
  final bool sharesDataRoot;

  static PlatformCaps forOs(String os) => switch (os) {
        'ios' => const PlatformCaps(
            hubInProcess: true, systemOpen: true, secretStore: SecretStore.keychain, systemLinks: true),
        'android' => const PlatformCaps(
            hubInProcess: true,
            systemOpen: true,
            secretStore: SecretStore.keystore,
            systemLinks: true,
            fileActions: true,
            sharesDataRoot: false),
        'windows' => const PlatformCaps(
            hasService: true, hasTray: true, hasWindowManager: true, onlineUpdate: true, showsPorts: true),
        'linux' => const PlatformCaps(
            hasService: true,
            hasTray: true,
            hasWindowManager: true,
            canDetach: true,
            onlineUpdate: true,
            showsPorts: true,
            secretStore: SecretStore.memory),
        // macOS (and anything else desktop): everything the desktop has.
        _ => const PlatformCaps(
            hasService: true,
            hasTray: true,
            hasWindowManager: true,
            canDetach: true,
            onlineUpdate: true,
            showsPorts: true,
            secretStore: SecretStore.keychain),
      };
}

/// This platform's capabilities; tests may replace it.
PlatformCaps caps = PlatformCaps.forOs(Platform.operatingSystem);

/// What the UI calls the secret store: 系统密钥库 on Android, 钥匙串 elsewhere.
String get secretStoreName => caps.secretStore == SecretStore.keystore ? '系统密钥库' : '钥匙串';

/// Fingers and a trackpad's pinch zoom the picture and the terminal (pinch-zoom spec §6.2): iOS only, so macOS and
/// Linux never zoom.
bool get pinchZoom => touchPlatform(defaultTargetPlatform);

/// When the last hardware key event arrived (iOS: a keyboard is attached); null for never.
DateTime? lastHardwareKey;

/// A key event this long ago still means a hardware keyboard is there.
const hardwareKeyFresh = Duration(seconds: 10);

bool _onHardwareKey(KeyEvent _) {
  lastHardwareKey = DateTime.now();
  return false; // only watching: the event goes on
}

/// Keeps [lastHardwareKey] current; once is enough, again is harmless.
void watchHardwareKeys() {
  HardwareKeyboard.instance
    ..removeHandler(_onHardwareKey)
    ..addHandler(_onHardwareKey);
}

/// A hardware keyboard is there: always on macOS, Linux and Windows; on iOS a key is down now or a key event came in
/// the last [hardwareKeyFresh] ([lastHardwareKey]). Without one the writing panel's Return is a newline (spec §8.4).
bool hardwareKeyboard({DateTime? now}) {
  if (!touchPlatform(defaultTargetPlatform)) return true;
  watchHardwareKeys();
  if (HardwareKeyboard.instance.physicalKeysPressed.isNotEmpty) return true;
  final last = lastHardwareKey;
  return last != null && (now ?? DateTime.now()).difference(last) < hardwareKeyFresh;
}
