// Direct typing's send side: a stroke from the soft keyboard goes out as a hardware key would. An app gets macOS key
// codes (with the sticky modifiers); a text terminal's stage takes it through its own input path.
import '../ui/main_state.dart';
import 'direct_input.dart';
import 'key_bar.dart' show keyLatchOf;
import 'key_bar_keys.dart';
import 'modifier_latch.dart';
import 'remote_session.dart';
import 'session_port.dart';

void sendDirect(MainState state, RemoteSession session, SessionPort port, DirectStroke stroke) {
  if (state.termPort?.owns(session.sid) == true) {
    session.termDirect?.call(stroke);
    return;
  }
  final sid = session.sid;
  if (state.sendBlocked(sid)) return;
  final latch = keyLatchOf(state, session);
  final on = latch.flags;
  void key(int code, int flags) {
    port.key(sid, code, flags);
    if (on != 0) latch.used();
  }

  switch (stroke) {
    case DirectChar(:final ch):
      // Only one key's worth: usKeyOf does not guard an empty or longer string.
      final k = ch.length == 1 ? usKeyOf(ch) : null;
      if (k == null) {
        port.composerSend(sid, [
          {'text': ch},
        ]);
      } else {
        key(k.code, on | (k.shift ? latchShift : 0));
      }
    case DirectBack():
      key(51, on);
    case DirectEnter():
      key(36, on);
    case DirectText(:final text):
      port.composerSend(sid, [
        {'text': text},
      ]);
  }
}
