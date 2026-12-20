import '../hub_client.dart';
import '../l10n/ui_m/ui_m_words.dart';
import 'lamp.dart';

/// The status line of a terminal row: the program's own status when it reports one, else the quiet-time rules.
/// Whether a finished program was looked at shows in the lamp ([termLamp]), not here.
String termStatus(TermRow r, int nowSecs) {
  final w = uiMNow;
  if (r.dead) return w.termStatusExited;
  final ps = r.ps;
  if (ps != null) return programWord(ps);
  if (r.unread) return w.termStatusUnread;
  final idle = nowSecs - r.activity;
  if (idle < 10) return w.termStatusJustNow;
  if (idle < 60) return w.termStatusQuietUnderMinute;
  if (idle < 3600) return w.termStatusQuietMinutes(idle ~/ 60);
  return w.termStatusQuietHours(idle ~/ 3600);
}

Lamp termLamp(TermRow r, int nowSecs) {
  if (r.dead) return Lamp.disconnected;
  switch (r.ps?.state) {
    case 'blocked':
      return Lamp.waiting;
    case 'working':
      return Lamp.active;
    case 'error':
    case 'done':
    case 'idle':
      return r.unread ? Lamp.waiting : Lamp.idle;
  }
  if (r.unread) return Lamp.waiting;
  if (nowSecs - r.activity < 10) return Lamp.active;
  return Lamp.idle;
}

/// What a program says it is doing, in words: every one of the five states (overview, rows, the status queue).
String programWord(TermPs ps) {
  final w = uiMNow;
  return switch (ps.state) {
    'blocked' => termAskWord(ps),
    'working' => ps.progress != null ? w.termStatusWorkingProgress(ps.progress!) : w.termStatusWorking,
    'error' => _msg(ps) == null ? w.termStatusError : w.termStatusErrorMsg(ps.msg!),
    'done' => _msg(ps) == null ? w.termStatusDone : w.termStatusDoneMsg(ps.msg!),
    'idle' => w.termStatusIdle,
    _ => w.termStatusWorking,
  };
}

/// The lamp of a program's state in the status queue: working is active, an ask waits, an error is a fault.
Lamp programLamp(TermPs ps) => switch (ps.state) {
      'working' => Lamp.active,
      'blocked' => Lamp.waiting,
      'error' => Lamp.disconnected,
      _ => Lamp.idle,
    };

/// What a blocked program waits for, when [termAskWord] has a word of its own for it: `permission`, `question` or
/// `auth`; else null (it says 在等你). For judging without reading the words back (i18n spec §1.4 D1).
String? askKindOf(TermPs ps) => switch (ps.kind) { 'permission' || 'question' || 'auth' => ps.kind, _ => null };

/// The line of a blocked program: what it waits for, then its message (plain text).
String termAskWord(TermPs ps, {String? msg}) {
  final w = uiMNow;
  final word = switch (ps.kind) {
    'permission' => w.termStatusAskPermission,
    'question' => w.termStatusAskQuestion,
    'auth' => w.termStatusAskAuth,
    _ => w.termStatusAskWaiting,
  };
  return _msg(ps) == null ? word : '$word · ${msg ?? ps.msg}';
}

String? _msg(TermPs ps) => ps.msg != null && ps.msg!.isNotEmpty ? ps.msg : null;
