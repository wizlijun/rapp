// Wiping this device from the app (app-lock spec §7): 忘了密码, 清除并退出, a public computer's window closed, a public
// phone or tablet away too long, the last wrong password on a public computer. The wiping itself is Rust's: a computer
// hands over to `rapp wipe --yes`, a phone's in-app hub does it. Here: what the system keeps, the order, the way out.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';

import '../hub_client.dart';
import '../l10n/language.dart';
import '../l10n/pages/pages_now.dart';
import '../l10n/pages/pages_l10n.dart';
import '../l10n/words.dart';
import '../paths.dart';
import '../ui/tokens.dart';
import '../ui/unlock.dart';
import 'app_lock.dart';
import 'lock_keypad.dart';

/// What 忘了密码 says before it wipes, in the app's language now; the screen reads wipeForgotBody from the context.
String get forgotWipeText => pagesNow.wipeForgotBody;

/// A wipe that could not start; [message] is for the screen.
class WipeError implements Exception {
  const WipeError(this.message);
  final String message;

  @override
  String toString() => message;
}

/// [e] in words for the screen: 「没清掉：…」 follows it.
String wipeWhy(Object e) => switch (e) {
  WipeError(:final message) || HubException(:final message) => message,
  _ => '$e',
};

/// Forgets the remote passwords the system keeps ([UnlockStore.forgetAll]) and, on a phone, the web pages' data, then
/// [wipe], then [exit]. A forget that fails does not stop the wipe (on a computer `rapp wipe` forgets them too); a
/// [wipe] that throws leaves the app running, and the error goes to the caller.
Future<void> startWipe({
  required UnlockStore unlock,
  Future<void> Function()? clearWebData,
  required Future<void> Function() wipe,
  required void Function() exit,
  void Function(String)? log,
}) async {
  final steps = <(String, Future<void> Function())>[
    ('记住的密码', unlock.forgetAll),
    if (clearWebData != null) ('网页数据', clearWebData),
  ];
  for (final (what, step) in steps) {
    try {
      await step();
    } catch (e) {
      log?.call('清除$what: $e');
    }
  }
  await wipe();
  exit();
}

/// How the last `rapp wipe` ended: the command runs on after the app quit and writes `wipe-result.json` into
/// [markerDir]. What it could not do, or null when it finished or there is nothing (an unreadable one too). The file
/// goes once read, so it is said once. [words]: for the one line of its own (no reason written down); the app's language now if none.
List<String>? takeWipeResult(String markerDir, [PagesL10n? words]) {
  final f = File('$markerDir${Platform.pathSeparator}wipe-result.json');
  if (!f.existsSync()) return null;
  Object? v;
  try {
    v = jsonDecode(f.readAsStringSync());
  } catch (_) {
    v = null;
  }
  try {
    f.deleteSync();
  } catch (_) {}
  if (v is! Map || v['ok'] != false) return null;
  final failures = v['failures'];
  final left = failures is List ? [for (final x in failures) '$x'] : <String>[];
  return left.isEmpty ? [(words ?? pagesNow).wipeNoReason] : left;
}

/// What the app says at its start when the last wipe did not finish; in [words], the app's language now if none.
String lastWipeText(List<String> left, [PagesL10n? words]) {
  final w = words ?? pagesNow;
  return w.wipeLastLeft(left.join(w.wipeJoin));
}

typedef StartDetached = Future<void> Function(String exe, List<String> args);

Future<void> _startDetached(String exe, List<String> args) =>
    Process.start(exe, args, mode: ProcessStartMode.detached);

/// A computer's [startWipe] step: [stop] ends this app's hub and sessions first (nothing of the app writes after the
/// wipe), then `rapp wipe --yes` runs on its own and outlives the app: it has the service stop and wipe, then forgets
/// the system's passwords. [cli] null (no command found): throws a [WipeError] before anything stops. Once stopped
/// there is no app left to go back to: a command that does not start is only [log]ged, and the app still ends.
Future<void> Function() handOverWipe({
  required String? cli,
  required Future<void> Function() stop,
  required void Function(String) log,
  StartDetached start = _startDetached,
}) => () async {
  // Shown on the lock screen and in 设置 (「没清掉：…」); made outside a widget, so in the app's last language.
  if (cli == null) throw WipeError(lookupPagesL10n(currentLanguage.locale).wipeNoCli);
  await stop();
  try {
    await start(cli, const ['wipe', '--yes']);
  } catch (e) {
    log('清除没能开始，本机数据还在（$cli wipe --yes）：$e');
  }
};

/// The command a computer wipes with: `rapp-cli` beside the app, else a `rapp` there that is not the app itself
/// ([self]: on macOS the app's own executable is called rapp).
String? findWipeCli(
  String bin,
  String os, {
  String? self,
  bool Function(String)? exists,
}) {
  final cli = findBinary('rapp-cli', bin, os, exists: exists);
  if (cli != null) return cli;
  final rapp = findBinary('rapp', bin, os, exists: exists);
  return rapp == null || rapp == self ? null : rapp;
}

/// A computer's window closed: a public one quits and wipes, otherwise it only hides (the tray keeps the app). With
/// [quit] given (no tray and no Dock came up, as on a Linux bar without a tray) it quits instead: a hidden window would
/// leave no way to quit.
void closeWindow({
  required bool public,
  required VoidCallback hide,
  required Future<void> Function() wipe,
  Future<void> Function()? quit,
}) {
  if (public) {
    unawaited(wipe());
  } else if (quit != null) {
    unawaited(quit());
  } else {
    hide();
  }
}

/// Runs [wipe] as [lock]'s wipe falls due ([AppLock.wipe] turns non-null), once per time it does, and at once if it
/// already is. A failed one is not run again by itself: the lock screen offers 清除本机数据.
void wipeWhenDue(AppLock lock, Future<void> Function() wipe) {
  var due = false;
  void look() {
    final now = lock.wipe != null;
    if (now && !due) unawaited(wipe());
    due = now;
  }

  lock.addListener(look);
  look();
}

/// [run] once at a time: a call while one is out gets that same one. A wipe that works ends the app, so a returned
/// call is one that failed: [failed] has why, and a later call may try again.
Future<void> Function() oneWipe(
  Future<void> Function() run, {
  required void Function(Object e) failed,
}) {
  Future<void>? out;
  return () => out ??= run().catchError(failed).whenComplete(() => out = null);
}

/// 忘了密码's question on the lock screen: [forgotWipeText], then 取消 or 清除. Holds the keyboard, so nothing typed
/// while it is up lands anywhere.
class WipeConfirm extends StatelessWidget {
  const WipeConfirm({super.key, required this.onYes, required this.onNo});

  final VoidCallback? onYes;
  final VoidCallback onNo;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.pagesWords;
    return Focus(
      autofocus: true,
      onKeyEvent: (_, _) => KeyEventResult.handled,
      child: Center(
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 560),
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 24),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                Text(
                  w.wipeForgotBody,
                  style: t.monoOf(
                    TextStyle(
                      fontSize: 18,
                      height: 1.6,
                      color: t.text,
                      shadows: t.textGlow,
                    ),
                  ),
                ),
                const SizedBox(height: 20),
                Wrap(
                  alignment: WrapAlignment.center,
                  children: [
                    LockLink(context.commonWords.cancel, onTap: onNo),
                    LockLink(w.wipeYes, onTap: onYes),
                  ],
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
