import 'dart:async';
import 'dart:convert';
import 'dart:io';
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
  Rig({List<Map<String, Object?>>? hosts, this.group = true, this.sayWait = const Duration(seconds: 5)})
      : chat = FakeChat(hosts ?? [hostJson('m0', 0, name: '森·太一')]) {
    log.onNote = notes.add;
    talk = RtTalk(
      voice: () => voice,
      say: (d, t, {required everyone, trace}) {
        everyones.add(everyone);
        traces.add(trace);
        return sayWith?.call(d, t) ?? chat.say(d, t, trace: trace);
      },
      openGroup: group ? (draft, why) => grouped.add((draft, why)) : null,
      log: log,
      sayWait: sayWait,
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
  final traces = <String?>[];
  final bool group;
  final Duration sayWait;
  final grouped = <(String, String)>[];
  final log = RtSayLog(dir: () => null);
  final notes = <Map<String, Object?>>[];

  /// In place of the chat's say (a link that throws or never answers).
  Future<ChatSend> Function(String device, String text)? sayWith;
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

  test('cancelled by the system: not said, the words wait in its chat with why (rt-voice-lost)', () async {
    final r = Rig();
    await r.talk.begin('m0', at);
    r.voice!.show('一半');
    await r.talk.end(const CanvasHoldEnded(cancelled: true));
    expect(r.voice!.cancels, 1);
    expect(r.chat.said, isEmpty);
    expect(r.opened, [('m0', '一半', w.rtTalkInterrupted)]);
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

  // rt-voice-lost 12-27: 东家 held their own seat on Windows, saw the words, and the line never reached the group.
  group('nothing heard is lost without a word', () {
    test('words shown, the recogniser interrupted mid-hold (stop ends with none): what was shown is said', () async {
      final r = Rig();
      await r.talk.begin('m0', at, everyone: true);
      r.voice!.show('大家注意一下');
      // Windows: the worker's 'interrupted' error idles VoiceInput with the words still shown; stop() then gives ''.
      r.voice!.stopsWith = '';
      await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
      expect(r.chat.said, [('m0', '大家注意一下')]);
      expect(r.told, [w.chatSentNow]);
    });

    test('an empty final after words were shown: the words shown are said', () async {
      final r = Rig();
      await r.talk.begin('m0', at);
      r.voice!.show('改成周五');
      r.voice!
        ..stopsWith = ''
        ..clearOnStop = true;
      await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
      expect(r.chat.said, [('m0', '改成周五')]);
    });

    test('nothing heard at all: says so', () async {
      final r = Rig();
      await r.talk.begin('m0', at);
      await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
      expect(r.chat.said, isEmpty);
      expect(r.told, [w.rtHeardNothing]);
    });

    test('let go off the avatar: not said, and told so', () async {
      final r = Rig();
      await r.talk.begin('m0', at);
      r.voice!.show('算了');
      await r.talk.end(const CanvasHoldEnded(x: 600, y: 600));
      expect(r.chat.said, isEmpty);
      expect(r.told, [w.rtTalkSlidOff]);
      expect(r.opened, isEmpty);
    });

    test("on the owner's seat, what did not go waits in the group chat's input", () async {
      final r = Rig();
      r.chat.answer = (_, _) => {'ok': false, 'error': 'offline'};
      await r.talk.begin('m0', at, everyone: true);
      r.voice!.show('我说话你们听得见吗');
      await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
      expect(r.grouped.single.$1, '我说话你们听得见吗');
      expect(r.grouped.single.$2, startsWith(w.chatNotSent('').split('·').first.trim()));
      expect(r.opened, isEmpty);
    });

    test('unsure: the words wait in the input to be said again', () async {
      final r = Rig(group: false);
      r.chat.answer = (_, _) => {'ok': false, 'error': 'unsure', 'result': 'unsure'};
      await r.talk.begin('m0', at);
      r.voice!.show('看一下日志');
      await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
      expect(r.opened, [('m0', '看一下日志', w.rtTalkUnsure)]);
    });

    test('a link that throws: not said, the words wait with why', () async {
      final r = Rig(group: false);
      r.sayWith = (_, _) => Future.error(StateError('socket gone'));
      await r.talk.begin('m0', at);
      r.voice!.show('重启一下');
      await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
      expect(r.opened.single.$2, '重启一下');
      expect(r.opened.single.$3, isNotEmpty);
    });

    test('a link that never answers: unsure after the wait, the words kept', () async {
      final r = Rig(group: false, sayWait: const Duration(milliseconds: 20));
      r.sayWith = (_, _) => Completer<ChatSend>().future;
      await r.talk.begin('m0', at);
      r.voice!.show('在吗');
      await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
      expect(r.opened, [('m0', '在吗', w.rtTalkUnsure)]);
    });

    test("a new hold while the last line is still being said does not change where that line's words go", () async {
      final r = Rig();
      final slow = Completer<ChatSend>();
      r.sayWith = (_, t) => slow.future;
      await r.talk.begin('m0', at, everyone: true);
      r.voice!.show('大群里的话');
      final ending = r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
      await Future<void>.delayed(Duration.zero);
      await r.talk.begin('m0', at);
      slow.complete(ChatSend.notSent('大群里的话', 'offline'));
      await ending;
      expect(r.grouped.single.$1, '大群里的话');
      expect(r.opened, isEmpty);
    });

    test('the page closing mid-hold with words heard: told they did not go', () async {
      final r = Rig();
      await r.talk.begin('m0', at);
      r.voice!.show('说到一半');
      await r.talk.drop();
      expect(r.told, [w.rtTalkDropped]);
    });
  });

  test('each hold has one number, noted at each step with the length and never the words, and handed to the say', () async {
    final r = Rig();
    await r.talk.begin('m0', at, everyone: true);
    r.voice!.show('看一下日志');
    await r.talk.end(const CanvasHoldEnded(x: 150, y: 150));
    final trace = r.talk.trace;
    expect(trace, matches(RegExp(r'^v[0-9a-f]{8}$')));
    expect(r.traces, [trace]);
    expect([for (final n in r.notes) n['step']], ['hold', 'heard', 'said']);
    expect(r.notes.every((n) => n['trace'] == trace), isTrue);
    expect(r.notes[0]['everyone'], true);
    expect(r.notes[1]['len'], 5);
    expect(r.notes[2]['result'], 'sent');
    expect(r.notes.toString().contains('日志'), isFalse, reason: 'no words in the log');
    await r.talk.begin('m0', at);
    expect(r.talk.trace, isNot(trace));
  });

  test('the log file: one JSON line per step, beside the others, never the words', () async {
    final dir = Directory.systemTemp.createTempSync('rt-say');
    addTearDown(() => dir.deleteSync(recursive: true));
    final log = RtSayLog(dir: () => dir.path);
    log.note('v0011aabb', 'said', len: 5, result: 'failed:offline');
    final lines = File('${dir.path}/rt-say.log').readAsLinesSync();
    expect(lines, hasLength(1));
    final m = jsonDecode(lines.single) as Map;
    expect([m['trace'], m['step'], m['len'], m['result'], m['ev']], ['v0011aabb', 'said', 5, 'failed:offline', 'rt_say']);
  });

  test('a shell that cannot say where it was let go sends', () {
    expect(rtLetGoInside(const CanvasHoldEnded(), at), isTrue);
    expect(rtLetGoInside(const CanvasHoldEnded(x: 76, y: 76), at), isTrue);
    expect(rtLetGoInside(const CanvasHoldEnded(x: 75, y: 200), at), isFalse);
  });
}
