// 本机 › 版本与升级: the service's `update` object and what the GUI says about it (K26, K27).

import 'hub_client.dart';
import 'l10n/root/root_now.dart';
import 'l10n/service/service_words.dart';
import 'term/term_id.dart';

/// The remote windows that keep the auto-update out (cli-update §5.1): text-terminal tabs come
/// back after the restart, the rest do not.
int remoteWindows(Iterable<HubSession> s) => s.where((x) => !isTermApp(x.app)).length;

class UpdateInfo {
  const UpdateInfo({
    required this.current,
    required this.state,
    this.latest,
    this.error,
    this.errorCodes,
    this.notes,
    this.page,
    this.progress,
    this.autoUpdate = true,
    this.checkUpdates = false,
    this.needsConfirm = false,
    this.needsAdmin = false,
    this.dismissed = false,
    this.canRollback = false,
    this.needsReinstall = false,
    this.reinstallPage,
    this.quitGui = false,
    this.byInstaller = false,
  });

  /// The running bundle version ('' when the service could not read it).
  final String current;

  /// off | idle | checking | downloading | ready | installing | failed | up_to_date
  final String state;
  final String? latest, error, notes, page;

  /// [error]'s `error_codes` (`[{code, args}]`, i18n spec §2.3), said in the app's language; null from an older service.
  final Object? errorCodes;

  /// Download progress in percent.
  final int? progress;
  final bool autoUpdate, checkUpdates, needsConfirm, needsAdmin, dismissed, canRollback;

  /// The pkg that ran here is older than this build: run it again (install-level spec).
  final bool needsReinstall;

  /// Where to get that pkg.
  final String? reinstallPage;

  /// The service is about to install or roll back and asks every GUI to quit, without asking.
  final bool quitGui;

  /// macOS: the app belongs to the account that installed it, which upgrades it; this one never
  /// does (multi-account §6.2). Only a macOS service sends it.
  final bool byInstaller;

  /// Null unless [j] is a map (an older service sends no `update`).
  static UpdateInfo? fromJson(Object? j) {
    if (j is! Map) return null;
    String? s(String k) => j[k]?.toString();
    final p = j['progress'];
    return UpdateInfo(
      current: s('current') ?? '',
      state: s('state') ?? 'off',
      latest: s('latest'),
      error: s('error'),
      errorCodes: j['error_codes'],
      notes: s('notes'),
      page: s('page'),
      progress: p is num ? p.round() : null,
      autoUpdate: j['auto_update'] != false,
      checkUpdates: j['check_updates'] == true,
      needsConfirm: j['needs_confirm'] == true,
      needsAdmin: j['needs_admin'] == true,
      dismissed: j['dismissed'] == true,
      canRollback: j['can_rollback'] == true,
      needsReinstall: j['needs_reinstall'] == true,
      reinstallPage: s('reinstall_page'),
      quitGui: j['quit_gui'] == true,
      byInstaller: j['by_installer'] == true,
    );
  }
}

enum UpdateAction { check, apply, applyAnyway, dismiss, openPage, reinstall }

/// The one line under 版本与升级 and the buttons beside it (K26).
({String line, List<UpdateAction> actions}) updateView(UpdateInfo u) {
  final v = u.latest ?? '';
  final w = rootNow;
  final cur = w.updateCurrent(u.current);
  const check = [UpdateAction.check];
  switch (u.state) {
    case 'off':
      return (line: w.updateDevBuild, actions: const []);
    case 'checking':
      return (line: '$cur · ${w.updateChecking}', actions: const []);
    case 'downloading':
      return (line: w.updateDownloading(v, u.progress ?? 0), actions: const []);
    case 'installing':
      return (line: w.updateInstalling(v), actions: const []);
  }
  if (u.byInstaller) return (line: '$cur · ${w.updateByInstaller}', actions: const []);
  // Running the pkg again also brings whatever is waiting or failed, so it is said before them.
  if (u.needsReinstall) {
    return (line: w.updateNeedsReinstall, actions: const [UpdateAction.reinstall]);
  }
  if (u.state == 'failed') return (line: w.updateFailed(serviceWordsNow(u.errorCodes) ?? u.error ?? ''), actions: check);
  if (u.dismissed && u.latest != null) return (line: '$cur · ${w.updateSkipped(v)}', actions: check);
  if (u.state == 'ready') {
    // An admin password blocks the install whatever is confirmed, so it is said first.
    if (u.needsAdmin) return (line: w.updateNeedsAdmin, actions: const [UpdateAction.openPage, UpdateAction.dismiss]);
    if (u.needsConfirm) {
      return (
        line: w.updateNewSignature,
        actions: const [UpdateAction.applyAnyway, UpdateAction.dismiss],
      );
    }
    return (
      line: u.autoUpdate ? w.updateReadyAuto(v) : w.updateReady(v),
      actions: const [UpdateAction.apply, UpdateAction.dismiss],
    );
  }
  if (u.state == 'idle' && u.latest == null) return (line: cur, actions: check);
  if (u.state == 'idle' && isNewerVersion(u.latest, u.current)) return (line: '$cur · ${w.updateNewVersion(v)}', actions: check);
  return (line: '$cur · ${w.updateUpToDate}', actions: check);
}

/// True when dotted version [a] is above [b]; an unreadable part counts as 0.
bool isNewerVersion(String? a, String b) {
  if (a == null) return false;
  List<int> p(String s) => [for (final x in s.split('.')) int.tryParse(x) ?? 0];
  final x = p(a), y = p(b);
  for (var i = 0; i < x.length || i < y.length; i++) {
    final d = (i < x.length ? x[i] : 0) - (i < y.length ? y[i] : 0);
    if (d != 0) return d > 0;
  }
  return false;
}

/// The quiet dot on the 本机 chip: a version is on its way in and was not dismissed (K27).
bool updateBadge(UpdateInfo? u) =>
    u != null &&
    u.state != 'off' &&
    !u.byInstaller &&
    (u.needsReinstall || !u.dismissed && const {'downloading', 'ready', 'installing'}.contains(u.state));
