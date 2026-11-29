// What this platform has: a service process, a tray, window management, detachable windows, online updates, the
// port panel, and how folders and links open. The call sites that differ on iOS ask here, not `Platform.isXxx`.
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

enum UnlockBackend { none, system, memory }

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
    this.workerSessions = false,
    this.unlockStore = UnlockBackend.none,
    this.speechWorker = false,
    this.speechReady = false,
    this.relocateData = false,
    this.ctrlIsAppModifier = false,
    this.desktopChannel,
    this.trayIcon = 'assets/tray_icon.png',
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

  /// Folders and links open through the system API (`rapp/ios`), not a child process.
  final bool systemOpen;

  /// Remote sessions decode in a headless `rapp-session` worker and paint in Dart.
  final bool workerSessions;

  /// Where remembered unlock credentials are kept.
  final UnlockBackend unlockStore;

  /// Voice recognition runs in a `rapp-speech` worker process rather than a native channel.
  final bool speechWorker;

  /// Voice input is available on this platform.
  final bool speechReady;

  /// The user can move the data directory from settings.
  final bool relocateData;

  /// Ctrl is the app shortcut modifier (Linux/Windows); macOS/iOS use ⌘.
  final bool ctrlIsAppModifier;

  /// Native desktop shell channel (`rapp/linux`, `rapp/windows`), or null when none.
  final String? desktopChannel;

  /// Tray icon asset path (`.ico` on Windows, `.png` elsewhere).
  final String trayIcon;

  static PlatformCaps forOs(String os) => switch (os) {
        'ios' => const PlatformCaps(
            hubInProcess: true,
            systemOpen: true,
            unlockStore: UnlockBackend.system,
            speechReady: true,
          ),
        'macos' => const PlatformCaps(
            hasService: true,
            hasTray: true,
            hasWindowManager: true,
            canDetach: true,
            onlineUpdate: true,
            showsPorts: true,
            unlockStore: UnlockBackend.system,
            speechReady: true,
            relocateData: true,
          ),
        'windows' => const PlatformCaps(
            hasService: true,
            hasTray: true,
            hasWindowManager: true,
            onlineUpdate: true,
            showsPorts: true,
            workerSessions: true,
            unlockStore: UnlockBackend.system,
            speechWorker: true,
            speechReady: false,
            relocateData: true,
            ctrlIsAppModifier: true,
            desktopChannel: 'rapp/windows',
            trayIcon: 'assets/tray_icon.ico',
          ),
        // Linux (and other desktop Unix): worker sessions and memory unlock store.
        _ => const PlatformCaps(
            hasService: true,
            hasTray: true,
            hasWindowManager: true,
            canDetach: true,
            onlineUpdate: true,
            showsPorts: true,
            workerSessions: true,
            unlockStore: UnlockBackend.memory,
            speechWorker: true,
            speechReady: true,
            relocateData: true,
            ctrlIsAppModifier: true,
            desktopChannel: 'rapp/linux',
          ),
      };
}

PlatformCaps? _capsOverride;

String get _effectiveOs => switch (debugDefaultTargetPlatformOverride) {
      TargetPlatform.iOS => 'ios',
      TargetPlatform.macOS => 'macos',
      TargetPlatform.linux => 'linux',
      TargetPlatform.windows => 'windows',
      _ => Platform.operatingSystem,
    };

/// This platform's capabilities; tests may replace it (or override [debugDefaultTargetPlatformOverride]).
PlatformCaps get caps => _capsOverride ?? PlatformCaps.forOs(_effectiveOs);
set caps(PlatformCaps value) =>
    _capsOverride = identical(value, PlatformCaps.forOs(_effectiveOs)) ? null : value;

/// Fingers and a trackpad's pinch zoom the picture and the terminal (pinch-zoom spec §6.2): iOS only, so macOS and
/// Linux never zoom.
bool get pinchZoom => defaultTargetPlatform == TargetPlatform.iOS;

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
  if (defaultTargetPlatform != TargetPlatform.iOS) return true;
  watchHardwareKeys();
  if (HardwareKeyboard.instance.physicalKeysPressed.isNotEmpty) return true;
  final last = lastHardwareKey;
  return last != null && (now ?? DateTime.now()).difference(last) < hardwareKeyFresh;
}
