// The chat's words for what the model holds: a state, who said a line, what came of a line (round-table spec §2, §6, §9).
import 'package:clock/clock.dart';

import '../l10n/chat/chat_l10n.dart';
import 'chat_model.dart';

String chatStatusWord(ChatL10n w, ChatStatus s) => switch (s) {
      ChatStatus.needsYou => w.chatStatusNeedsYou,
      ChatStatus.news => w.chatStatusNews,
      ChatStatus.working => w.chatStatusWorking,
      ChatStatus.idle => w.chatStatusIdle,
      ChatStatus.offline => w.chatStatusOffline,
    };

/// Why a line did not go, or a chat could not be had, from its code (`rapp host send`'s, the hub's); [device]: the device's
/// name, for a link that failed.
String chatWhyWord(ChatL10n w, String code, {required String device}) => switch (code) {
      'working' => w.chatWhyWorking,
      'blocked' => w.chatWhyBlocked,
      'typed' => w.chatWhyTyped,
      'busy' || 'changed' || 'lost' => w.chatWhyBusy,
      'no host' || 'no lead' => w.chatWhyNoHost,
      'starting' => w.chatWhyStarting,
      'down' => w.chatWhyDown,
      'too long' => w.chatWhyTooLong,
      'empty' => w.chatWhyEmpty,
      'queue full' || 'expired' => w.chatWhyQueueFull,
      'old version' || 'unknown op' || 'unknown cmd' => w.chatWhyOld,
      'not working' => w.chatWhyNotWorking,
      'unknown device' => w.chatWhyNotLinked(device),
      'not reached' => w.chatNotReachedHere,
      'no stop' => w.chatWhyNoStop,
      'offline' || 'no reply' || 'no link' || 'unreachable' || 'not connected' => w.chatWhyOffline(device),
      _ when code.contains('连不上') || code.contains('offline') => w.chatWhyOffline(device),
      _ => w.chatWhyOther(code),
    };

/// The line under a line said: 「送进去了 · …」「它读到了」「没送到 · …」「不确定 · …」.
String chatSendWord(ChatL10n w, ChatSend s, {required String device}) => switch (s.result) {
      ChatResult.read => w.chatRead,
      ChatResult.unsure => w.chatUnsure,
      ChatResult.held => w.chatHeld,
      ChatResult.failed => w.chatNotSent(chatWhyWord(w, s.reason ?? '', device: device)),
      ChatResult.sent => switch (s.when) {
          ChatWhen.step => w.chatSentStep,
          ChatWhen.round => w.chatSentRound,
          ChatWhen.typing => w.chatSentTyping,
          ChatWhen.now || null => w.chatSentNow,
        },
    };

/// The line under a line held for the end of the turn: 「排着，这一轮完了送」 while it waits, else why it went nowhere; null
/// once it went in (its turn shows).
String? chatHeldWord(ChatL10n w, ChatHeld h) => switch (h.state) {
      ChatHeldState.waiting => w.chatHeld,
      ChatHeldState.sent => null,
      ChatHeldState.gone => switch (h.why) {
          'restarted' => w.chatHeldRestarted,
          'host changed' => w.chatHeldMoved,
          'expired' => w.chatHeldExpired,
          'cancelled' => w.chatHeldCancelled,
          _ => w.chatUnsure,
        },
    };

/// The mark beside a line that is not the owner's: 「（来自 小布 #3）」「（巡检）」「（它自己）」; null for the owner's.
String? chatWhoWord(ChatL10n w, ChatWho who) => switch (who.kind) {
      ChatWhoKind.me || ChatWhoKind.keys => null,
      ChatWhoKind.auto => w.chatFromAuto,
      ChatWhoKind.own => w.chatFromOwn,
      ChatWhoKind.term => w.chatFrom([?who.device, who.label ?? '#${who.num ?? ''}'].join(' ')),
    };

/// Whom the latest line of [h] came from, for its row (sketch 09: 「来自 小布 …」): another terminal sent it and nothing
/// came after it (not the Host's answer, not the owner's line). Its Host's name by [nameOf], else what the line says the
/// terminal is called. Null: the line is the owner's or the Host's own.
String? chatListFrom(ChatHost h, {String? Function(String device)? nameOf}) {
  final f = h.fromHost, last = h.last;
  if (f == null || last == null || last.fromHost) return null;
  final at = f['at'];
  // Within a few seconds of the latest line: the two clocks need not agree.
  if (at is! num || at.toInt() < last.at - 5) return null;
  final dev = f['device'], label = f['label'], no = f['num'];
  final name = (dev is String && dev.isNotEmpty ? nameOf?.call(dev) : null) ??
      (label is String && label.isNotEmpty ? label : (no != null ? '#$no' : null));
  return name;
}

/// A Host's roles as tags (round table seats, the chat page's top bar, the lists; 东家 12-25): one 「PM · rApp · wiz」 for
/// the projects it manages, by their names ([projectName]: a project's id, a uuid, to the name the app shows it by; one
/// it cannot name is left out, never shown as its id, and with none named the tag is 「PM」), then 畅想家.
List<String> chatRoleWords(ChatL10n w, List<ChatRole> roles, {String? Function(String project)? projectName}) {
  final pm = roles.any((r) => r.role == 'pm');
  final names = <String>[];
  for (final r in roles) {
    final id = r.project;
    if (r.role != 'pm' || id == null) continue;
    final n = projectName?.call(id)?.trim();
    if (n != null && n.isNotEmpty && !names.contains(n)) names.add(n);
  }
  return [
    if (pm) [w.chatRolePmShort, ...names].join(' · '),
    if (roles.any((r) => r.role == 'gardener')) w.chatRoleGardener,
  ];
}

/// A Host's roles on one line: 「PM · rApp · 畅想家」.
String chatRolesWord(ChatL10n w, List<ChatRole> roles, {String? Function(String project)? projectName}) =>
    chatRoleWords(w, roles, projectName: projectName).join(' · ');

/// When a line was said, [at] Unix seconds: 「10:12」 today, 「12-24 10:12」 another day (local time).
String chatClock(int at, {DateTime? now}) {
  final d = DateTime.fromMillisecondsSinceEpoch(at * 1000);
  final n = now ?? clock.now();
  String two(int v) => v.toString().padLeft(2, '0');
  final hm = '${two(d.hour)}:${two(d.minute)}';
  return d.year == n.year && d.month == n.month && d.day == n.day ? hm : '${two(d.month)}-${two(d.day)} $hm';
}
