/// What a phone card needs to reply, shared by the home page's focus card and the card pinned inside a session
/// (V1c Task 14): one implementation, two places.
library;

import 'dart:async';

import 'package:flutter/material.dart';

import '../ui/main_state.dart';
import 'home_model.dart';
import 'phone_nav.dart';
import 'phone_voice.dart';
import 'reply_model.dart';
import '../l10n/phone/phone_now.dart';

class PhoneCardKit {
  PhoneCardKit(this.state, this.nav);
  final MainState state;
  final PhoneNav nav;

  CardReply cardReply(HomeItem card) {
    final p = card.id.split('\n');
    final row = p.length == 3 && p[0] == 'term'
        ? state.hub?.termLists[p[1]]?.terms.where((r) => r.id == p[2]).firstOrNull
        : null;
    return replyOf(card, row: row, deviceReply: p.length == 3 && deviceCanReply(state.probes, p[1]));
  }

  /// A done terminal of a device this machine has no terminal list for: only the service can clear it.
  bool viaService(HomeItem i) {
    final p = i.id.split('\n');
    return p.length == 3 &&
        p[0] == 'term' &&
        state.stateSync != null &&
        !(state.hub?.termLists.containsKey(p[1]) ?? false);
  }

  /// 「知道了」: the card goes, and the service hears of it. A device, load or quota card is 忽略 (needs-ignore spec §4):
  /// kept, and on every device, until something new happens to it (a load card: until 恢复, §12).
  void gotIt(HomeItem item) {
    final sync = state.stateSync;
    nav.gotIt.add(item.gotItKey);
    final need = item.need;
    if (need != null && (item.kind == HomeKind.resource || item.kind == HomeKind.device)) {
      state.ignoreNeed(need, via: 'gotit');
    } else if (need != null) {
      state.logNeedAct(need, 'gotit');
    }
    final eid = item.eid;
    if (eid != null) sync?.markHandled(eid);
    if (item.kind == HomeKind.done && viaService(item)) {
      final p = item.id.split('\n');
      sync?.markSeen(p[1], p[2]);
    }
  }

  /// Hold to talk needs a recogniser, a target, the session to go into, and for 「要改」 the seq and its keys:
  /// without any of them the words would have nowhere to go.
  bool canVoice(HomeItem item, CardReply reply) {
    if (state.voice == null || reply.target == null || item.sessionKey == null) return false;
    if (reply.kind == ReplyKind.review) return reply.seq != null && reply.planRevise != null;
    return true;
  }

  /// 「说一句」 / 「要改」: hold to talk; the words go through the reply path, no view (V4). 「编辑」 goes through
  /// [editIn]. [buttonKey] and [around] go to [phoneVoiceButton] (the home page's bottom row).
  Widget voiceFor(
    HomeItem item,
    CardReply reply,
    String label,
    ReplyVoiceUse use, {
    required void Function(HomeItem item, String text) editIn,
    required bool Function() mounted,
    Key? buttonKey,
    BuildContext? around,
  }) {
    final t = reply.target!;
    final seq = reply.seq;
    final keys = reply.planRevise;
    final revise = use == ReplyVoiceUse.revise && seq != null && keys != null;
    final replies = nav.replies;
    // A done card's words are for the snapshot it shows: the holder refuses them once it moved.
    final saySeq = reply.kind == ReplyKind.done ? seq : null;
    final key2 = '${item.gotItKey}\n${use.name}';
    // Words that did not go wait in the terminal's own writing panel (voice-keep).
    final session = '${t.device}/${t.term}';
    void kept(bool ok, String text) {
      if (!ok) state.keepSaid(session, text);
    }

    return PhoneVoice(
      // A new question (a new seq in gotItKey) is a new hold: one in progress is never sent (C6); what was said is kept.
      key: ValueKey(key2),
      state: state,
      key2: key2,
      keeper: () => (text) => state.keepSaid(session, text),
      send: (text, voice) {
        if (revise) {
          unawaited(_revised(item, replies.revise(item.id, t, seq, keys, text).then((ok) {
            kept(ok, text);
            return ok;
          })));
        } else {
          unawaited(replies.say(item.id, t, text, seq: saySeq).then((ok) => kept(ok, text)));
        }
        return null;
      },
      edit: (text) {
        if (revise) {
          unawaited(_reviseEdit(item, t, seq, keys, text, editIn, mounted));
        } else {
          editIn(item, text);
        }
      },
      builder: (context, hold) => phoneVoiceButton(hold, label, key: buttonKey, around: around),
    );
  }

  Future<void> _revised(HomeItem item, Future<bool> sent) async {
    final ok = await sent;
    final eid = item.pointsEid;
    if (ok && eid != null) nav.replies.markEid(eid);
  }

  /// 要改 → 编辑: the edit key goes first; only if it went does the session open with the words in its draft.
  Future<void> _reviseEdit(
    HomeItem item,
    ReplyTarget t,
    int seq,
    List<String> keys,
    String text,
    void Function(HomeItem, String) editIn,
    bool Function() mounted,
  ) async {
    final ok = await nav.replies.keys(item.id, t, seq, keys, doneWord: phoneWordsNow.cardKitSent);
    if (!ok) return state.keepSaid('${t.device}/${t.term}', text); // the words are not lost with the key (voice-keep)
    final eid = item.pointsEid;
    if (eid != null) nav.replies.markEid(eid);
    if (mounted()) editIn(item, text);
  }
}
