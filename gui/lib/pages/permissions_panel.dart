// 本机 › 权限: one row per macOS permission with its purpose, ✓ or 「打开系统设置」.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../permissions.dart';
import '../ui/controls.dart';
import '../ui/tokens.dart';

class PermissionsPanel extends StatelessWidget {
  const PermissionsPanel({
    super.key,
    required this.permissions,
    required this.onOpenSettings,
    this.restartLabel,
    this.onReset,
    this.accessibilityResetFailed = false,
  });

  /// The service's `{"screen_recording","accessibility"}`.
  final Map<String, dynamic> permissions;
  final Future<void> Function(Permission) onOpenSettings;

  /// The nearby button that restarts rapp-service, named in the footnote; null names it 重启 (`permRestart`).
  final String? restartLabel;

  /// Clears rApp's own records (K29); null hides the button.
  final Future<void> Function()? onReset;

  /// The last reset could not clear accessibility: say how to do it by hand.
  final bool accessibilityResetFailed;

  @override
  Widget build(BuildContext context) {
    final missing = missingPermissions(permissions);
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    final grey = TextStyle(color: t.eink ? t.muted : Theme.of(context).hintColor);
    return Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
      for (final p in Permission.values) ...[
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Row(children: [
            Expanded(
              child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                Text(p.label),
                Text(p.purpose, style: grey),
              ]),
            ),
            const SizedBox(width: 8),
            missing.contains(p)
                ? RappButton.secondary(label: w.permOpenSettings, onPressed: () => onOpenSettings(p))
                : Icon(Icons.check_circle, color: t.eink ? t.ok : Colors.green),
          ]),
        ),
        // Both records go at once, so it takes two taps (spec §3.2).
        if (onReset != null && missing.contains(p))
          ConfirmButton(
            key: ValueKey('reset:${p.name}'),
            label: w.permResetRecords,
            onConfirmed: () => onReset!(),
          ),
      ],
      if (accessibilityResetFailed)
        Padding(
          padding: const EdgeInsets.symmetric(vertical: 4),
          child: Row(children: [
            Expanded(child: Text(w.permAccessibilityManual)),
            const SizedBox(width: 8),
            RappButton.secondary(
              key: const Key('reset-open-accessibility'),
              label: w.permOpenSettings,
              onPressed: () => onOpenSettings(Permission.accessibility),
            ),
          ]),
        ),
      if (missing.isNotEmpty) Text(w.permAutoCheck(restartLabel ?? w.permRestart), style: grey),
    ]);
  }
}

/// First-run guide on A: the panel, plus 稍后 / 重启服务 / 完成 (完成 only once nothing is missing).
class PermissionGuideDialog extends StatelessWidget {
  const PermissionGuideDialog({
    super.key,
    required this.permissions,
    required this.onOpenSettings,
    this.onRestart,
    this.onReset,
    this.accessibilityResetFailed = false,
  });

  /// Null while the service is not running.
  final Map<String, dynamic>? permissions;
  final Future<void> Function(Permission) onOpenSettings;
  final Future<void> Function()? onRestart;

  /// Passed to the panel (spec §3.3: after an update the guide offers the reset).
  final Future<void> Function()? onReset;
  final bool accessibilityResetFailed;

  @override
  Widget build(BuildContext context) {
    final perms = permissions;
    final missing = perms == null || missingPermissions(perms).isNotEmpty;
    final w = context.pagesWords;
    return AlertDialog(
      title: Text(w.permGuideTitle),
      content: SizedBox(
        width: 420,
        child: perms == null
            ? Text(w.permServiceNotRunning)
            : PermissionsPanel(
                permissions: perms,
                onOpenSettings: onOpenSettings,
                restartLabel: w.permRestartService,
                onReset: onReset,
                accessibilityResetFailed: accessibilityResetFailed,
              ),
      ),
      actions: [
        RappButton.quiet(label: w.permLater, onPressed: () => Navigator.pop(context)),
        if (missing && onRestart != null) RappButton.quiet(label: w.permRestartService, onPressed: onRestart),
        RappButton.primary(label: w.permDone, onPressed: missing ? null : () => Navigator.pop(context)),
      ],
    );
  }
}

/// Asks macOS (through the service) first so rApp is already listed, but never holds the pane up
/// for more than [wait]: a slow or failed prompt still opens System Settings.
Future<void> promptThenOpen(Future<void> Function() prompt, Future<void> Function() open,
    {Duration wait = const Duration(seconds: 2)}) async {
  try {
    await prompt().timeout(wait);
  } catch (_) {
    // The pane still lets the user add rApp by hand.
  }
  await open();
}

/// True the first time it is called for [localDir] (it leaves a marker file), false after.
bool claimPermissionGuide(String localDir) {
  final f = File('$localDir${Platform.pathSeparator}permission-guide-shown');
  if (f.existsSync()) return false;
  try {
    f.createSync(recursive: true);
  } catch (_) {
    // Unwritable config dir: still show the guide this once.
  }
  return true;
}

/// Opens System Settings at [p]'s privacy pane.
Future<void> openSettingsPane(Permission p) async {
  await Process.run('open', [p.settingsUrl]);
}
