// 长语音先让 AI 整理 wired into MainState (plan 2026-11-20-rapp-voice-ai-tidy Task 4).
import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:ui' show Rect;

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/embed/tidy_diff.dart';
import 'package:rapp/embed/voice_fix.dart';
import 'package:rapp/embed/voice_input.dart';
import 'package:rapp/embed/voice_ring.dart' show VoicePick;
import 'package:rapp/embed/voice_tidy.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/llm_api.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

class _FakeApi extends LlmApi {
  final calls = <LlmCall>[];
  final thinks = <bool>[];
  final hotwordAsks = <LlmEndpoint>[];
  List<String> words = const ['Dify', 'Lovable'];
  final learns = <LearnItem>[];
  bool learnOk = true;
  List<FixRule>? rulesGiven; // null: the rules ask fails

  @override
  Future<RulesReply?> rules(LlmEndpoint e, {String? etag}) async {
    final r = rulesGiven;
    return r == null ? null : RulesReply(unchanged: false, etag: 'e1', rules: r);
  }

  @override
  Future<bool> learn(LlmEndpoint e, LearnItem item) async {
    learns.add(item);
    return learnOk;
  }

  @override
  Future<List<String>> hotwords(LlmEndpoint e) async {
    hotwordAsks.add(e);
    return words;
  }

  @override
  LlmCall run(LlmEndpoint e, String app, String input,
      {Map<String, String>? vars, void Function(String text)? onText, Duration firstByte = const Duration(seconds: 10), bool think = false}) {
    final c = LlmCall.manual();
    calls.add(c);
    thinks.add(think);
    return c;
  }
}

const long = '嗯那个我门明天下午三点开会';
const tidied = '我们明天下午三点开会。';

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late Directory tmp;
  late DataDir d;
  late _FakeApi api;
  const key = '111/com.a';
  final sid = 'com.a'.length;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('voice_tidy_wiring');
    d = DataDir(tmp.path);
    Directory(d.localDir).createSync(recursive: true);
    File('${d.localDir}/service.json').writeAsStringSync('{"id":"dev1"}');
    Directory(d.deviceDir('dev1')).createSync(recursive: true);
    File('${d.deviceDir('dev1')}/device.json').writeAsStringSync('{"name":"bruce-tablet"}');
    api = _FakeApi();
  });
  tearDown(() async {
    for (var i = 0; i < 10; i++) {
      try {
        tmp.deleteSync(recursive: true);
        return;
      } on PathAccessException {
        if (i == 9) rethrow;
        await Future<void>.delayed(const Duration(milliseconds: 20));
      }
    }
  });

  // Twice: a done send's wait (tidySettle zero here) is a timer of its own. The words come out at once
  // (tidyRevealMax zero).
  Future<void> pump() async {
    await Future<void>.delayed(Duration.zero);
    await Future<void>.delayed(Duration.zero);
  }
  Future<void> settle() => Future<void>.delayed(const Duration(milliseconds: 100));
  Future<void> until(bool Function() ok) async {
    for (var i = 0; i < 200 && !ok(); i++) {
      await Future<void>.delayed(const Duration(milliseconds: 10));
    }
  }

  List<Map<String, Object?>> lines() {
    final dir = Directory(d.inputsDir('dev1'));
    if (!dir.existsSync()) return [];
    return [
      for (final f in dir.listSync().whereType<File>())
        for (final l in f.readAsLinesSync())
          if (l.isNotEmpty) (jsonDecode(l) as Map).cast<String, Object?>(),
    ];
  }

  RemoteWindow win(int id) => RemoteWindow(
        id: id,
        parent: 0,
        kind: WindowKind.normal,
        title: 'w$id',
        rect: const Rect.fromLTWH(0, 0, 400, 328),
        titleBar: 28,
        resizable: true,
        focused: false,
        texture: id,
        visible: const Rect.fromLTWH(0, 0, 1, 1),
      );

  // com.a open on 111 with a picture; a reconnect's open answers sid + 10. [endpoint]: the LLM 接入点 is set.
  // [held]: a reconnect's open is not answered but kept here, for the test to answer.
  Future<(MainState, FakeSessionPort)> start(
      {bool endpoint = true,
      List<void Function()>? held,
      void Function(String)? log,
      DateTime Function()? clock,
      VoiceInput? voice}) async {
    final t = FakeTransport();
    final port = FakeSessionPort();
    final h = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await pump();
    final st = MainState(hub: h, data: d, prefs: UiPrefs(), port: port, llmApi: api, log: log, clock: clock, voice: voice)
      ..tidySettle = Duration.zero
      ..tidyRevealMax = Duration.zero;
    if (endpoint) st.setLlm(const LlmEndpoint(url: 'localhost:28001', key: 'k'));
    var reconnects = 0;
    t.onSend = (m) {
      if (m['cmd'] != 'open') return;
      final n = (m['app'] as String).length + (m['reconnect'] == true ? 10 * ++reconnects : 0);
      void answer() => t.emit({
            'event': 'opened', 'sid': n, 'id': '111', 'app': m['app'], 'path': 'lan',
            'port': 5000 + n, 'token': 'tk', 'req': m['req'],
          });
      if (held != null && m['reconnect'] == true) {
        held.add(answer);
      } else {
        answer();
      }
    };
    // The records still being written go before tearDown deletes the folder under them.
    addTearDown(st.recorder.idle);
    await st.openOrSwitch('111', 'com.a', 'A');
    await until(() => st.currentRemote != null);
    port.emit(WindowsEvent(sid, [win(3)]));
    return (st, port);
  }

  List<Object?> sends(FakeSessionPort port, Object s) =>
      [for (final c in port.calls) if (c.$1 == 'composer_send' && c.$2['sid'] == s) c.$2['pieces']];

  test('a long voice text goes to the tidy, a short one is sent', () async {
    final (st, _) = await start();
    expect(st.tidyOf(sid).begin('你好', VoicePick.send), isFalse);
    expect(st.tidyOf(sid).begin(long, VoicePick.send), isTrue);
    expect(st.tidyOf(sid).phase, TidyPhase.tidying);
    st.dispose();
  });

  test('done sends to the port with an AI record', () async {
    final (st, port) = await start();
    st.tidyOf(sid).begin(long, VoicePick.send);
    api.calls.single.complete(const LlmDone(tidied));
    await pump();
    expect(sends(port, sid), [
      [
        {'text': tidied}
      ]
    ]);
    st.currentRemote!.composer.done(1, null);
    await until(() => lines().length == 1);
    final r = lines().single;
    expect(r['text'], tidied);
    expect(r['source'], 'voice');
    expect(r['ai'], {'app': 'dictation', 'original': long, 'result': tidied});
    st.dispose();
  });

  test('switching the mode notifies listeners at once', () async {
    final (st, _) = await start();
    st.tidyOf(sid).begin(long, VoicePick.send);
    var n = 0;
    st.addListener(() => n++);
    expect(st.tidyOf(sid).canSwitch, isTrue);
    st.tidyOf(sid).switchMode();
    expect(st.prefs.voiceTidyMode, isNotEmpty);
    expect(n, greaterThan(0));
    st.dispose();
  });

  test('the switch off skips the tidy', () async {
    final (st, _) = await start();
    expect(st.prefs.voiceAiTidy, isTrue);
    st.setVoiceAiTidy(false);
    expect(st.tidyOf(sid).begin(long, VoicePick.send), isFalse);
    expect(UiPrefs.load(d.deviceDir('dev1')).voiceAiTidy, isFalse);
    expect(jsonDecode(File('${d.deviceDir('dev1')}/gui.json').readAsStringSync())['voice_ai_tidy'], false);
    st.dispose();
  });

  test('the think switch, off by default, goes with the tidy and is saved', () async {
    final (st, _) = await start();
    expect(st.prefs.voiceAiThink, isFalse);
    st.tidyOf(sid).begin(long, VoicePick.send);
    st.tidyOf(sid).interrupt();
    st.setVoiceAiThink(true);
    st.tidyOf(sid).begin(long, VoicePick.send);
    expect(api.thinks, [false, true]);
    expect(jsonDecode(File('${d.deviceDir('dev1')}/gui.json').readAsStringSync())['voice_ai_think'], true);
    st.dispose();
  });

  test('the hotwords come from the gateway, at most every 10 minutes, and go to each recording', () async {
    var now = DateTime(2026, 11, 21, 9);
    final voice = VoiceInput();
    final (st, _) = await start(clock: () => now, voice: voice);
    await until(() => st.voiceHotwords().isNotEmpty);
    expect(voice.hotwords!(), ['Dify', 'Lovable']);
    final asked = api.hotwordAsks.length;
    st.voiceHotwords();
    now = now.add(const Duration(minutes: 9));
    st.voiceHotwords();
    await pump();
    expect(api.hotwordAsks.length, asked);
    api.words = const ['Notion'];
    now = now.add(const Duration(minutes: 2));
    st.voiceHotwords();
    await until(() => st.voiceHotwords().contains('Notion'));
    expect(api.hotwordAsks.length, asked + 1);
    st.dispose();
  });

  test('a new endpoint asks again at once; none set asks nothing', () async {
    final (st, _) = await start(endpoint: false);
    expect(st.voiceHotwords(), isEmpty);
    await pump();
    expect(api.hotwordAsks, isEmpty);
    st.setLlm(const LlmEndpoint(url: 'localhost:28001', key: 'k2'));
    await until(() => st.voiceHotwords().isNotEmpty);
    expect(api.hotwordAsks.last.key, 'k2');
    st.dispose();
  });

  test('no endpoint skips the tidy', () async {
    final (st, _) = await start(endpoint: false);
    final before = st.hint;
    expect(st.tidyOf(sid).begin(long, VoicePick.send), isFalse);
    expect(api.calls, isEmpty);
    expect(st.hint, before);
    st.dispose();
  });

  test('a secure focus skips the tidy', () async {
    final (st, port) = await start();
    port.emit(SecureFocusEvent(sid, true));
    expect(st.tidyOf(sid).begin(long, VoicePick.send), isFalse);
    st.dispose();
  });

  test('reconnect moves the tidy to the new session', () async {
    final (st, port) = await start();
    final tidy = st.tidyOf(sid);
    tidy.begin(long, VoicePick.send);
    port.emit(DisconnectedEvent(sid, 'boom'));
    await settle();
    await st.reconnect(key);
    await pump();
    port.emit(WindowsEvent(sid + 10, [win(3)]));
    await settle();
    expect(st.currentRemote!.sid, sid + 10);
    expect(st.tidyIfAny(sid), isNull);
    expect(st.tidyOf(sid + 10), same(tidy));
    expect(tidy.phase, TidyPhase.tidying);
    api.calls.single.complete(const LlmDone(tidied));
    await pump();
    expect(sends(port, sid + 10), [
      [
        {'text': tidied}
      ]
    ]);
    st.dispose();
  });

  // Review 2026-11-20 Important #1: the old session's end before the new one opens.
  test('the old session closing before the reconnect opens keeps the original', () async {
    final held = <void Function()>[];
    final (st, port) = await start(held: held);
    st.tidyOf(sid).begin(long, VoicePick.send); // still tidying when the link drops
    port.emit(DisconnectedEvent(sid, 'boom'));
    await settle();
    unawaited(st.reconnect(key));
    await until(() => held.isNotEmpty);
    port.emit(ClosedEvent(sid, 'gone'));
    await pump();
    expect(st.tidyIfAny(sid), isNull);
    held.single();
    await until(() => st.remote[sid + 10] != null);
    expect(st.remote[sid + 10]!.composer.draftText, contains(long));
    st.dispose();
  });

  // Review 2026-11-20 Important #2: the panel's editor is attached when the window goes.
  test('closing with the panel open keeps the original in its draft record', () async {
    final (st, port) = await start();
    final c = st.currentRemote!.composer;
    final e = FakeEditor();
    await c.attach(e);
    e.value = '我打的字'; // typed after the panel opened: not in the draft copy yet
    st.tidyOf(sid).begin(long, VoicePick.send);
    st.endCurrent();
    port.emit(ClosedEvent(sid, 'rapp-client: quit'));
    await until(() => lines().isNotEmpty);
    final text = lines().single['text'] as String;
    expect(text, contains('我打的字'));
    expect(text, contains(long));
    st.dispose();
  });

  // Review 2026-11-20 minors.
  test('quitting while a tidy runs brings the original back on the next open', () async {
    final (st, _) = await start();
    st.tidyOf(sid).begin(long, VoicePick.send);
    await pump();
    st.dispose(); // the app quits (or dies) with the card still waiting
    final (again, _) = await start();
    expect(again.currentRemote!.composer.draftText, contains(long));
    again.dispose();
    final (third, _) = await start();
    // It is in the draft now (drafts last across opens), and only once: the held copy went.
    expect(long.allMatches(third.currentRemote!.composer.draftText), hasLength(1));
    third.dispose();
  });

  test('a tidy that ended leaves nothing for the next open', () async {
    final (st, _) = await start();
    st.tidyOf(sid).begin(long, VoicePick.send);
    st.tidyOf(sid).sendNow();
    st.currentRemote!.composer.done(1, null);
    await until(() => lines().length == 1);
    await settle();
    st.dispose();
    final (again, _) = await start();
    expect(again.currentRemote!.composer.draftText, isNot(contains(long)));
    again.dispose();
  });

  test('asking for a closed session\'s tidy leaves none behind', () async {
    final (st, port) = await start();
    st.endCurrent();
    port.emit(ClosedEvent(sid, 'rapp-client: quit'));
    await until(() => st.remote[sid] == null);
    st.tidyOf(sid); // a last build of the gone session's layer
    expect(st.tidyIfAny(sid), isNull);
    st.dispose();
  });

  test('tidy lines go to the log', () async {
    final logged = <String>[];
    final (st, _) = await start(log: logged.add);
    st.tidyOf(sid).begin(long, VoicePick.send);
    api.calls.single.complete(const LlmDone(tidied));
    await pump();
    expect(logged.where((l) => l.contains('voice tidy: dictation start')), hasLength(1));
    expect(logged.where((l) => l.contains('voice tidy: dictation done')), hasLength(1));
    st.dispose();
  });

  test('a tidy in a background session says so in the hint', () async {
    final (st, port) = await start();
    st.tidyOf(sid).begin(long, VoicePick.send);
    await st.openOrSwitch('111', 'com.bb', 'B');
    await until(() => st.currentRemote?.sid == 'com.bb'.length);
    port.emit(WindowsEvent('com.bb'.length, [win(4)]));
    api.calls.last.complete(const LlmDone(tidied));
    await pump();
    expect(sends(port, sid), [
      [
        {'text': tidied}
      ]
    ]);
    expect(st.hint, 'A：已用 AI 整理并发出');
    // A failure goes on quietly (§8.1 D3): the original is sent, no word of the failure.
    st.remote[sid]!.composer.done(1, null);
    st.tidyOf(sid).begin(long, VoicePick.send);
    api.calls.last.complete(const LlmFailed('连不上 LLM 接入点'));
    await pump();
    expect(sends(port, sid).last, [
      {'text': long}
    ]);
    expect(st.hint, isNot(contains('失败')));
    st.tidyOf(sid).begin(long, VoicePick.edit);
    api.calls.last.complete(const LlmDone(tidied));
    await pump();
    expect(st.hint, 'A：AI 整理好了，放在写作面板里');
    st.dispose();
  });

  test('a letter typed on the picture while tidying stops it: the original goes in the panel first (§8.2)',
      () async {
    final (st, _) = await start();
    final rs = st.currentRemote!;
    st.tidyOf(sid).begin(long, VoicePick.send);
    rs.apply(ComposeKeyEvent(sid));
    expect(api.calls.single.cancelled, isTrue);
    expect(st.tidyOf(sid).phase, TidyPhase.idle);
    expect(rs.composer.open, isTrue);
    expect(rs.composer.draftText, long); // the letter comes after it, replayed into the editor
    expect(rs.composer.takeReplay(), isTrue);
    st.dispose();
  });

  test('the edit pick: the AI text opens in the panel over the original, one undo away (§8.2)', () async {
    final (st, _) = await start();
    final rs = st.currentRemote!;
    st.tidyOf(sid).begin(long, VoicePick.edit);
    api.calls.single.complete(const LlmDone(tidied));
    await pump();
    expect(rs.composer.open, isTrue);
    final e = FakeEditor();
    await rs.composer.attach(e);
    expect(e.value, tidied);
    expect(e.undoTo, long.trim());
    st.dispose();
  });

  test('the undo under the AI text is the fixed words, as 还原 (spec D6)', () async {
    final (st, _) = await start();
    final rs = st.currentRemote!;
    st.tidyOf(sid).begin('打开Python跑一下这个测试脚本吧', VoicePick.edit, heard: '打开拍森跑一下这个测试脚本吧');
    api.calls.single.complete(const LlmDone('打开Python跑一下这个测试脚本。'));
    await pump();
    final e = FakeEditor();
    await rs.composer.attach(e);
    expect(e.undoTo, '打开Python跑一下这个测试脚本吧');
    expect(rs.composer.pendingAi!.original, '打开拍森跑一下这个测试脚本吧');
    st.dispose();
  });

  // The edit pick, then the user fixes a word in the panel and sends.
  Future<(MainState, FakeSessionPort)> edited({bool secure = false}) async {
    final (st, port) = await start();
    final rs = st.currentRemote!;
    st.tidyOf(sid).begin('嗯那个我们明天用黑猫瑞开会', VoicePick.edit);
    api.calls.single.complete(const LlmDone('我们明天用黑猫瑞开会。'));
    await pump();
    final e = FakeEditor();
    await rs.composer.attach(e);
    e.value = '我们明天用Hemory开会。';
    if (secure) port.emit(SecureFocusEvent(sid, true));
    await rs.composer.submit();
    return (st, port);
  }

  test('an edited AI text offers what it teaches', () async {
    final (st, _) = await edited();
    expect(st.tidyOf(sid).offer!.items.single.label, '黑猫瑞 → Hemory');
    st.dispose();
  });

  test('remember posts and forgets the hotwords', () async {
    final (st, _) = await edited();
    await until(() => st.voiceHotwords().isNotEmpty);
    final asked = api.hotwordAsks.length;
    st.tidyOf(sid).remember();
    await until(() => api.learns.isNotEmpty);
    expect(api.learns.single.label, '黑猫瑞 → Hemory');
    await pump();
    st.voiceHotwords();
    await until(() => api.hotwordAsks.length > asked);
    expect(api.hotwordAsks.length, asked + 1);
    st.dispose();
  });

  test('a password field gets no offer and posts nothing', () async {
    final (st, _) = await edited(secure: true);
    expect(st.tidyOf(sid).offer, isNull);
    expect(api.learns, isEmpty);
    st.dispose();
  });

  group('learning without the AI (spec D8, D9)', () {
    // A voice hold's 编辑 without the AI: the fixed words in the panel, what was heard with them; the user makes
    // the panel say [sent] and sends.
    Future<(MainState, FakeSessionPort)> editVoice(String heard, String sent,
        {List<FixRule>? rules, bool secure = false}) async {
      api.rulesGiven = rules;
      final (st, port) = await start();
      st.prefs.voiceAiTidy = false;
      if (rules != null) await until(() => !st.voiceRules.isEmpty);
      final rs = st.currentRemote!;
      final fixed = st.voiceFix(sid, heard).text;
      await rs.composer.keep(fixed);
      rs.composer.pendingHeard = VoiceHeard(heard: heard, fixed: fixed);
      final e = FakeEditor();
      await rs.composer.attach(e);
      expect(e.value, fixed);
      e.value = sent;
      if (secure) port.emit(SecureFocusEvent(sid, true));
      await rs.composer.submit();
      return (st, port);
    }

    test('editing without AI offers to remember', () async {
      final (st, _) = await editVoice('徐逊说打开黑猫瑞', '徐迅说打开Hemory', rules: const [FixRule.replace('徐逊', '徐迅', FixSource.vocabulary)]);
      expect(st.tidyOf(sid).offer!.items, [const LearnItem.replace(observed: '黑猫瑞', output: 'Hemory', excerpt: '徐逊说打开黑猫瑞')]);
      st.dispose();
    });

    test('reverting a learned fix offers preserve', () async {
      final (st, _) = await editVoice('我们现在打开拍森看看', '我们现在打开拍森看看', rules: const [FixRule.replace('拍森', 'Python', FixSource.learned)]);
      expect(st.tidyOf(sid).offer!.items, [const LearnItem.preserve(observed: '拍森', avoid: 'Python', excerpt: '我们现在打开拍森看看')]);
      st.dispose();
    });

    test('reverting a vocabulary fix offers nothing', () async {
      final (st, _) = await editVoice('徐逊来了', '徐逊来了', rules: const [FixRule.replace('徐逊', '徐迅', FixSource.vocabulary)]);
      expect(st.tidyOf(sid).offer, isNull);
      expect(api.learns, isEmpty);
      st.dispose();
    });

    test('reverting a vocabulary fix wider than the diff offers nothing', () async {
      final (st, _) = await editVoice('运行一下拍森脚本看看结果', '运行一下拍森脚本看看结果',
          rules: const [FixRule.replace('拍森脚本', 'Python脚本', FixSource.vocabulary)]);
      expect(st.tidyOf(sid).offer, isNull);
      expect(api.learns, isEmpty);
      st.dispose();
    });

    test('no learn offer under secure focus', () async {
      final (st, _) = await editVoice('我们现在打开黑猫瑞看看', '我们现在打开Hemory看看', secure: true);
      expect(st.tidyOf(sid).offer, isNull);
      expect(api.learns, isEmpty);
      st.dispose();
    });

    test('a tidy that fails on 编辑 puts the fixed words in the panel with what was heard', () async {
      api.rulesGiven = const [FixRule.replace('黑猫瑞', 'Hemory', FixSource.learned)];
      final (st, _) = await start();
      await until(() => !st.voiceRules.isEmpty);
      final rs = st.currentRemote!;
      st.tidyOf(sid).begin('我们现在打开Hemory看看', VoicePick.edit, heard: '我们现在打开黑猫瑞看看');
      api.calls.single.complete(const LlmFailed('连不上 LLM 接入点'));
      await pump();
      expect(rs.composer.pendingAi, isNull);
      expect(rs.composer.pendingHeard?.heard, '我们现在打开黑猫瑞看看');
      expect(rs.composer.pendingHeard?.fixed, '我们现在打开Hemory看看');
      final e = FakeEditor();
      await rs.composer.attach(e);
      e.value = '我们现在打开黑猫瑞看看';
      await rs.composer.submit();
      expect(st.tidyOf(sid).offer!.items,
          [const LearnItem.preserve(observed: '黑猫瑞', avoid: 'Hemory', excerpt: '我们现在打开黑猫瑞看看')]);
      st.dispose();
    });

    test('an AI edit that reverts a vocabulary fix offers nothing either', () async {
      api.rulesGiven = const [FixRule.replace('徐逊', '徐迅', FixSource.vocabulary)];
      final (st, _) = await start();
      await until(() => !st.voiceRules.isEmpty);
      final rs = st.currentRemote!;
      st.tidyOf(sid).begin('嗯那个徐迅明天用黑猫瑞开会', VoicePick.edit, heard: '嗯那个徐逊明天用黑猫瑞开会');
      api.calls.single.complete(const LlmDone('徐迅明天用黑猫瑞开会。'));
      await pump();
      final e = FakeEditor();
      await rs.composer.attach(e);
      e.value = '徐逊明天用Hemory开会。';
      await rs.composer.submit();
      final items = st.tidyOf(sid).offer!.items;
      expect(items.where((i) => i.action == LearnAction.preserve), isEmpty);
      expect(items, contains(const LearnItem.replace(observed: '黑猫瑞', output: 'Hemory', excerpt: '嗯那个徐逊明天用黑猫瑞开会')));
      st.dispose();
    });
  });

  test('a tidy in the session on show leaves the hint to the card', () async {
    final (st, _) = await start();
    final before = st.hint;
    st.tidyOf(sid).begin(long, VoicePick.send);
    api.calls.single.complete(const LlmDone(tidied));
    await pump();
    expect(st.hint, before);
    st.dispose();
  });

  test('closing the session keeps the original in its draft record', () async {
    final (st, port) = await start();
    st.tidyOf(sid).begin(long, VoicePick.send);
    st.endCurrent();
    port.emit(ClosedEvent(sid, 'rapp-client: quit'));
    await until(() => lines().isNotEmpty);
    final r = lines().single;
    expect(r['kind'], 'draft');
    expect(r['text'] as String, contains(long));
    expect(api.calls.single.cancelled, isTrue);
    expect(st.tidyIfAny(sid), isNull);
    st.dispose();
  });

  test('a tidy that ends while the app is locked sends nothing, its own path neither: the words wait', () async {
    final (st, port) = await start();
    var own = 0;
    st.voiceSends[sid] = (t, v) {
      own++;
      return null;
    };
    st.tidyOf(sid).begin(long, VoicePick.send);
    st.setAppLocked(true);
    api.calls.single.complete(const LlmDone(tidied));
    await pump();
    await settle();
    expect(own, 0);
    expect(sends(port, sid), isEmpty);
    expect(st.remote[sid]!.composer.draftText, contains(tidied));

    // A card's own key with no session behind it: the words go into its editor.
    const card = 'card:1';
    final edited = <String>[];
    st.voiceSends[card] = (t, v) {
      own++;
      return null;
    };
    st.voiceEdits[card] = (t, ai) => edited.add(t);
    st.tidyOf(card).begin(long, VoicePick.send);
    api.calls.last.complete(const LlmDone(tidied));
    await pump();
    await settle();
    expect(own, 0);
    expect(edited, [tidied]);
    st.dispose();
  });
}
