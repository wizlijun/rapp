// What this platform has: a service process, a tray, window management, detachable windows, online updates, the
// port panel, and how folders and links open. The call sites that differ on iOS ask here, not `Platform.isXxx`.
import 'dart:io';

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import 'l10n/root/root_now.dart';
import 'ui/tokens.dart' show touchPlatform;

enum UnlockBackend { none, system, memory }

/// Where the unlock password lives: nowhere, this run's memory, the system Keychain, the Android Keystore,
/// or Windows Credential Manager.
enum SecretStore { none, memory, keychain, keystore, credential }

/// Where a project's canvas is shown: nowhere yet, in the main window's main area (it can leave it for a window of
/// its own), or as a page of the built-in browser stack.
enum CanvasHost { none, embedded, browser }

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
    this.secretStore = SecretStore.none,
    this.speechWorker = false,
    this.speechReady = false,
    this.relocateData = false,
    this.ctrlIsAppModifier = false,
    this.desktopChannel,
    this.trayIcon = 'assets/tray_icon.png',
    this.systemLinks = false,
    this.opensFolders = true,
    this.fileActions = false,
    this.sharesDataRoot = true,
    this.canvas = CanvasHost.none,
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

  /// Remote sessions decode in a headless `rapp-session` worker and paint in Dart.
  final bool workerSessions;

  /// Where the 解锁口令 is kept.
  final SecretStore secretStore;

  /// Where remembered unlock credentials are kept.
  UnlockBackend get unlockStore => switch (secretStore) {
        SecretStore.none => UnlockBackend.none,
        SecretStore.memory => UnlockBackend.memory,
        SecretStore.keychain || SecretStore.keystore || SecretStore.credential => UnlockBackend.system,
      };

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

  /// Links open through the system API ([mobileChannel]), not a child process.
  final bool systemLinks;

  /// There is somewhere to open a folder (a file manager, or the share sheet); false hides those buttons.
  final bool opensFolders;

  /// A received file's row has 打开 and 分享.
  final bool fileActions;

  /// 打开数据目录 is offered. Android shares folders but not the data root (the identity key is in it).
  final bool sharesDataRoot;

  /// Where the project canvas is shown; [CanvasHost.none]: no way in (Windows and Linux until they have a pane).
  final CanvasHost canvas;

  static PlatformCaps forOs(String os) => switch (os) {
        'ios' => const PlatformCaps(
            hubInProcess: true,
            systemOpen: true,
            secretStore: SecretStore.keychain,
            speechReady: true,
            systemLinks: true,
            canvas: CanvasHost.browser,
          ),
        'android' => const PlatformCaps(
            hubInProcess: true,
            systemOpen: true,
            secretStore: SecretStore.keystore,
            speechReady: true,
            ctrlIsAppModifier: true,
            systemLinks: true,
            fileActions: true,
            sharesDataRoot: false,
            canvas: CanvasHost.browser,
          ),
        'macos' => const PlatformCaps(
            hasService: true,
            hasTray: true,
            hasWindowManager: true,
            canDetach: true,
            onlineUpdate: true,
            showsPorts: true,
            secretStore: SecretStore.keychain,
            speechReady: true,
            relocateData: true,
            canvas: CanvasHost.embedded,
          ),
        'windows' => const PlatformCaps(
            hasService: true,
            hasTray: true,
            hasWindowManager: true,
            onlineUpdate: true,
            showsPorts: true,
            workerSessions: true,
            secretStore: SecretStore.credential,
            speechWorker: true,
            speechReady: true,
            relocateData: true,
            ctrlIsAppModifier: true,
            desktopChannel: 'rapp/windows',
            trayIcon: 'assets/tray_icon.ico',
            canvas: CanvasHost.embedded,
          ),
        'linux' => const PlatformCaps(
            hasService: true,
            hasTray: true,
            hasWindowManager: true,
            canDetach: true,
            onlineUpdate: true,
            showsPorts: true,
            workerSessions: true,
            secretStore: SecretStore.memory,
            speechWorker: true,
            speechReady: true,
            relocateData: true,
            ctrlIsAppModifier: true,
            desktopChannel: 'rapp/linux',
            // The app's own colours, as on Windows: Linux trays draw a picture as it is, and the Mac's black
            // template picture all but vanishes on a dark bar (Omarchy's waybar).
            trayIcon: 'assets/tray_icon_linux.png',
            canvas: CanvasHost.embedded,
          ),
        // Other desktop OSes: macOS-like desktop defaults.
        _ => const PlatformCaps(
            hasService: true,
            hasTray: true,
            hasWindowManager: true,
            canDetach: true,
            onlineUpdate: true,
            showsPorts: true,
            secretStore: SecretStore.keychain,
            speechReady: true,
            relocateData: true,
          ),
      };
}

PlatformCaps? _capsOverride;

String get _effectiveOs => switch (debugDefaultTargetPlatformOverride) {
      TargetPlatform.iOS => 'ios',
      TargetPlatform.android => 'android',
      TargetPlatform.macOS => 'macos',
      TargetPlatform.linux => 'linux',
      TargetPlatform.windows => 'windows',
      _ => Platform.operatingSystem,
    };

/// This platform's capabilities; tests may replace it (or override [debugDefaultTargetPlatformOverride]).
PlatformCaps get caps => _capsOverride ?? PlatformCaps.forOs(_effectiveOs);
set caps(PlatformCaps value) =>
    _capsOverride = identical(value, PlatformCaps.forOs(_effectiveOs)) ? null : value;

/// What the UI calls the secret store: 系统密钥库 on Android, 凭据管理器 on Windows, 钥匙串 elsewhere.
String get secretStoreName => switch (caps.secretStore) {
      SecretStore.keystore => rootNow.platformCapsKeystore,
      SecretStore.credential => rootNow.platformCapsCredentialManager,
      _ => rootNow.platformCapsKeychain,
    };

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
