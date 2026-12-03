/// 「⋯」 in the phone's session (phone fit-and-voice 8b, 2026-12-04): Esc and ⌃C, then the commands of 「命令▾」. The
/// phone shows no 快捷区, so what the key bar and the strip's 命令 menu did lives here. One sheet: the strip's own
/// ([showStripMenu]), with the two keys above it.
library;

import 'dart:async';

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../embed/key_bar.dart' show sendBarKey;
import '../embed/key_bar_keys.dart' show barKeys;
import '../embed/phrase_strip.dart' show showStripMenu;
import '../embed/remote_session.dart';
import '../embed/session_port.dart';
import '../ui/main_state.dart';
import 'widgets.dart';

/// The keys 「⋯」 sends, by key-bar id.
const sessionMoreKeys = ['esc', 'cc'];

Future<void> showSessionMore(BuildContext context,
    {required MainState state, required RemoteSession session, required SessionPort port}) {
  return showStripMenu(
    context,
    state: state,
    session: session,
    port: port,
    cmds: true,
    top: (sheet) {
      // Offline or frozen, the keys grey out and send nothing, as on the key bar.
      final blocked = state.sendBlocked(session.sid);
      return Padding(
        padding: const EdgeInsets.fromLTRB(16, 16, 16, 0),
        child: Row(children: [
          for (final (i, id) in sessionMoreKeys.indexed) ...[
            if (i > 0) const SizedBox(width: 12),
            Expanded(
              child: PhoneButton(
                key: Key('more-$id'),
                label: barKeys[id]!.label,
                onPressed: blocked
                    ? null
                    : () {
                        sendBarKey(state, session, port, barKeys[id]!);
                        unawaited(HapticFeedback.selectionClick());
                        Navigator.of(sheet).pop();
                      },
              ),
            ),
          ],
        ]),
      );
    },
  );
}
