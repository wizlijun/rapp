// Wiping this device from the app (app-lock spec §7): 忘了密码, 清除并退出, a public computer's window closed, a public
// phone or tablet away too long, the last wrong password on a public computer. The wiping itself is Rust's: a computer
// hands over to `rapp wipe --yes`, a phone's in-app hub does it. Here: what the system keeps, the order, the way out.
import 'dart:async';
import 'dart:io';

import 'package:flutter/material.dart';

import '../paths.dart';
import '../ui/tokens.dart';
import '../ui/unlock.dart';
import 'lock_keypad.dart';

/// What 忘了密码 says before it wipes.
const forgotWipeText = '会删掉这台设备上的 rApp 数据：已加的设备、接入 key、记住的密码、收发的文件。你自己的其它文件不动。'
    '删不掉已经被拷走的东西，怀疑泄露就去改被控端密码。';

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

typedef StartDetached = Future<void> Function(String exe, List<String> args);

Future<void> _startDetached(String exe, List<String> args) => Process.start(exe, args, mode: ProcessStartMode.detached);

/// A computer's [startWipe] step: [stop] ends this app's hub and sessions first (nothing of the app writes after the
/// wipe), then `rapp wipe --yes` runs on its own and outlives the app: it has the service stop and wipe, then forgets
/// the system's passwords. [cli] null (no command found): throws before anything stops.
Future<void> Function() handOverWipe({
  required String? cli,
  required Future<void> Function() stop,
  StartDetached start = _startDetached,
}) =>
    () async {
      if (cli == null) throw StateError('找不到 rapp 命令，没法清除');
      await stop();
      await start(cli, const ['wipe', '--yes']);
    };

/// The command a computer wipes with: `rapp-cli` beside the app, else a `rapp` there that is not the app itself
/// ([self]: on macOS the app's own executable is called rapp).
String? findWipeCli(String bin, String os, {String? self, bool Function(String)? exists}) {
  final cli = findBinary('rapp-cli', bin, os, exists: exists);
  if (cli != null) return cli;
  final rapp = findBinary('rapp', bin, os, exists: exists);
  return rapp == null || rapp == self ? null : rapp;
}

/// A computer's window closed: a public one quits and wipes, otherwise it only hides (the tray keeps the app).
void closeWindow({required bool public, required VoidCallback hide, required Future<void> Function() wipe}) {
  if (public) {
    unawaited(wipe());
  } else {
    hide();
  }
}

/// [run] once at a time: a call while one is out does nothing. A failure is logged, and a later call may try again.
Future<void> Function() oneWipe(Future<void> Function() run, void Function(String) log) {
  var busy = false;
  return () async {
    if (busy) return;
    busy = true;
    try {
      await run();
    } catch (e) {
      log('清除: $e');
    } finally {
      busy = false;
    }
  };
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
                Text(forgotWipeText, style: t.monoOf(TextStyle(fontSize: 18, height: 1.6, color: t.text, shadows: t.textGlow))),
                const SizedBox(height: 20),
                Wrap(alignment: WrapAlignment.center, children: [LockLink('取消', onTap: onNo), LockLink('清除', onTap: onYes)]),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
