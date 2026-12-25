// The chat's words for what the model holds: a state, who said a line, what came of a line (round-table spec §2, §6, §9).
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

/// A Host's roles for the top bar: 「rapp 的项目经理 · 畅想家」.
String chatRolesWord(ChatL10n w, List<ChatRole> roles) => [
      for (final r in roles)
        if (r.role == 'pm' && r.project != null) w.chatRolePm(r.project!) else if (r.role == 'gardener') w.chatRoleGardener,
    ].join(' · ');
