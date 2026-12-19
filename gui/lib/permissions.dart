// macOS permissions A needs to share an app: names, purposes, settings links, and hints;
// plus Windows host display/session unavailability reasons (spec §6.1, §10.6).
import 'l10n/root/root_now.dart';

enum Permission {
  screenRecording('screen_recording', 'Screen Recording',
      'x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture'),
  accessibility('accessibility', 'Accessibility',
      'x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility');

  const Permission(this.key, this.hostName, this.settingsUrl);

  /// Key in the service's `permissions` map.
  final String key;

  /// Name in rapp-host's `missing permission: …` line.
  final String hostName;

  /// The name the UI shows, in the language shown now.
  String get label => switch (this) {
        Permission.screenRecording => rootNow.permissionsScreenRecording,
        Permission.accessibility => rootNow.permissionsAccessibility,
      };

  String get purpose => switch (this) {
        Permission.screenRecording => rootNow.permissionsScreenRecordingPurpose,
        Permission.accessibility => rootNow.permissionsAccessibilityPurpose,
      };
  final String settingsUrl;
}

/// What a `{"screen_recording":…,"accessibility":…}` map lacks; nothing when there is no map
/// or when the host is Linux/Windows (which have no macOS privacy toggles).
List<Permission> missingPermissions(Object? perms) =>
    perms is Map && perms['platform'] != 'linux' && perms['platform'] != 'windows'
        ? [for (final p in Permission.values) if (perms[p.key] != true) p]
        : const [];

/// Translates the four fixed Windows host unavailability reasons (spec §6.1, §10.6).
/// Unknown reasons are returned verbatim.
String windowsReasonText(String reason) => switch (reason) {
      'no display' => rootNow.permissionsNoDisplay,
      'session disconnected' => rootNow.permissionsSessionDisconnected,
      'not interactive' => rootNow.permissionsNotInteractive,
      'other user' => rootNow.permissionsOtherUser,
      _ => reason,
    };

/// User-facing error text from a non-macOS host's `permissions` map, or null when none.
String? hostPermissionError(Object? perms) {
  if (perms is! Map) return null;
  final err = perms['error'];
  if (err is! String || err.isEmpty) return null;
  if (perms['platform'] == 'windows') return windowsReasonText(err);
  if (perms['platform'] == 'linux') return err;
  return null;
}

/// What rapp-host's `missing permission: Screen Recording, Accessibility` names; null for other errors.
List<Permission>? missingFromError(String error) {
  const marker = 'missing permission: ';
  final at = error.indexOf(marker);
  if (at < 0) return null;
  final names = error.substring(at + marker.length).split('\n').first.split(',').map((n) => n.trim());
  final missing = [for (final p in Permission.values) if (names.contains(p.hostName)) p];
  return missing.isEmpty ? null : missing;
}

/// For B: what A lacks and where to fix it (only someone at A can).
String remoteHint(String host, List<Permission> missing) =>
    rootNow.permissionsRemoteHint(host, missing.map((p) => p.label).join(rootNow.permissionsListSeparator));
