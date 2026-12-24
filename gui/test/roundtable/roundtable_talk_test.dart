import 'dart:ui';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_link.dart' show CanvasRect;
import 'package:rapp/canvas/canvas_pane.dart' show CanvasHoldEnded;
import 'package:rapp/chat/chat_model.dart';
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/roundtable/roundtable_overlay.dart';

import 'fake_rt.dart';

final w = lookupChatL10n(const Locale('zh'));
const at = CanvasRect(100, 100, 220, 216);

class Rig {
  Rig({List<Map<String, Object?>>? hosts}) : chat = FakeChat(hosts ?? [hostJson('m0', 0, name: '森·太一')]) {
    talk = RtTalk(
      voice: () => voice,
      say: (d, t, {required everyone}) {
        everyones.add(everyone);
        return chat.say(d, t);
      },
      answer: (h, ask, t) async {
        answered.add((h.device, ask.seq, t));
        return answers;
      },
      openChat: (d, draft, why) => opened.add((d, draft, why)),
      tell: told.add,
      hostOf: (d) => ChatBoard.fromJson({'hosts': chat.hosts}).hosts.where((h) => h.device == d).firstOrNull,
      words: () => w,
    );
  }
  final FakeChat chat;
  FakeVoice? voice = FakeVoice();
  late final RtTalk talk;
  bool answers = false;
  final answered = <(String, int?, String)>[];
  final opened = <(String, String, String)>[];
  final told = <String>[];
  final everyones = <bool>[];
}

void main() {
  test('let go away from the avatar cancels', () async {
    final r = Rig();
    await r.talk.begin('m0', at);
    expect(r.talk.device, 'm0');
    r.voice!.heard = '别发出去';
    // 24 more than the avatar still counts as on it; past that it does not.
    await r.talk.end(const CanvasHoldEnded(x: 100 + 220 + 25, y: 150));
    expect(r.voice!.cancels, 1);
    expect(r.voice!.stops, 0);
    expect(r.chat.said, isEmpty);
    expect(r.talk.device, isNull);
  });

  test('a hold on the owner seat is marked everyone (大群 only says); one on an avatar is not', () async {
    final r = Rig();
    await r.talk.begin('m0', at, everyone: true);
    r.voice!.heard = '大家看一下';
    await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
    await r.talk.begin('m0', at);
    r.voice!.heard = '你看一下';
    await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
    expect(r.everyones, [true, false]);
  });

  test('let go near the avatar sends', () async {
    final r = Rig();
    await r.talk.begin('m0', at);
    r.voice!.heard = ' 看一下日志 ';
    await r.talk.end(const CanvasHoldEnded(x: 100 + 220 + 20, y: 90));
    expect(r.chat.said, [('m0', '看一下日志')]);
    expect(r.told, [w.chatSentNow]);
    expect(r.opened, isEmpty);
  });

  test('cancelled cancels', () async {
    final r = Rig();
    await r.talk.begin('m0', at);
    r.voice!.heard = '一半';
    await r.talk.end(const CanvasHoldEnded(cancelled: true));
    expect(r.voice!.cancels, 1);
    expect(r.chat.said, isEmpty);
  });

  test('not sent opens its chat with the words and why', () async {
    final r = Rig();
    r.chat.answer = (_, _) => {'ok': false, 'error': 'typed'};
    await r.talk.begin('m0', at);
    r.voice!.heard = '改成周五';
    await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
    expect(r.opened, [('m0', '改成周五', w.chatNotSent(w.chatWhyTyped))]);
  });

  test('while it waits the words go as the answer, or into its chat', () async {
    final r = Rig(hosts: [hostJson('m0', 0, status: 'needs_you', ask: {'msg': '发版？', 'seq': 7})]);
    r.chat.answer = (_, _) => {'ok': false, 'error': 'blocked', 'ask': {'msg': '发版？', 'kind': 'permission', 'seq': 8}};
    r.answers = true;
    await r.talk.begin('m0', at);
    r.voice!.heard = '先别发';
    await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
    expect(r.answered, [('m0', 8, '先别发')], reason: "the refusal's ask is the newest");
    expect(r.opened, isEmpty);
    // A question the words cannot answer (yes or no only): never as 好, the words wait in its chat.
    r.answers = false;
    await r.talk.begin('m0', at);
    await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
    expect(r.opened, [('m0', '先别发', w.rtAnswerFirst)]);
  });

  test('no recogniser: says so, nothing held', () async {
    final r = Rig()..voice = null;
    await r.talk.begin('m0', at);
    expect(r.talk.device, isNull);
    expect(r.told, [w.rtNoVoice]);
  });

  test('a shell that cannot say where it was let go sends', () {
    expect(rtLetGoInside(const CanvasHoldEnded(), at), isTrue);
    expect(rtLetGoInside(const CanvasHoldEnded(x: 76, y: 76), at), isTrue);
    expect(rtLetGoInside(const CanvasHoldEnded(x: 75, y: 200), at), isFalse);
  });
}
