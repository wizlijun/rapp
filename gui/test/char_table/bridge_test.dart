// The character table's `rt` bridge (rt-ios-parity §2): what each op the page asks for does, what it answers, and what
// it refuses; the channel's `rt` from the native side; the page wiring it to its pane.
import 'dart:async';
import 'dart:io' show Directory;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/char_table/bridge.dart';
import 'package:rapp/char_table/char_table_controller.dart';
import 'package:rapp/char_table/char_table_page.dart';
import 'package:rapp/char_table/center.dart' show RtCenter;
import 'package:rapp/char_table/char_table_pane.dart';
import 'package:rapp/char_table/onboard.dart';
import 'package:rapp/char_table/speak.dart';
import 'package:rapp/char_table/tv.dart';
import 'package:rapp/chat/chat_model.dart' show ChatBoard;
import 'package:rapp/chat/chat_source.dart' show ChatException;
import 'package:rapp/chat/metric_bar.dart';
import 'package:rapp/embed/voice_input.dart';
import 'package:rapp/hub_client.dart' show HubException;
import 'package:rapp/l10n/chat/chat_l10n.dart';
import 'package:rapp/l10n/embed/embed_words.dart';
import 'package:rapp/l10n/phone/phone_now.dart';
import 'package:rapp/llm_api.dart' show LlmEndpoint;
import 'package:rapp/ui/tokens.dart';

import '../roundtable/fake_rt.dart';
import 'fake_char_table.dart';

final _zh = lookupChatL10n(const Locale('zh'));

/// What the bridge's ways were asked, in order.
class _Asked {
  final calls = <(String, Object?)>[];
  Map<String, dynamic> sayReply = {'ok': true, 'result': 'sent', 'when': 'now', 'name': '森·太一'};
  Map<String, dynamic> stopReply = {'ok': true, 'name': '森·太一'};
  Map<String, dynamic> logReply = {'ok': true, 'device': 'd1', 'rows': <Object?>[]};
  Object? sayThrows, logThrows;
  String? leadIs = 'd2';
  /// [spoken] of each say, in order.
  final spoken = <bool>[];
  /// [all] of each say, in order; the seated Hosts' devices; what saying to one of them throws.
  final all = <bool>[];
  List<String> seatedAre = ['d1', 'd2'];
  final throwsFor = <String, Object>{};
}

CharTableBridge _bridge(_Asked a,
        {bool view = true,
        CharTableVoice? voice,
        CharTableTv? tv,
        CharTableSpeak? speak,
        CharTableOnboard? onboard,
        Future<CharRtAnswer> Function(String, String?, {String? addr})? viewWith}) =>
    CharTableBridge(
      log: (device, limit) async {
        a.calls.add(('log', (device, limit)));
        if (a.logThrows case final e?) throw e;
        return a.logReply;
      },
      say: (device, text, {required queue, trace, required spoken, required all}) async {
        a.calls.add(('say', (device, text, queue, trace)));
        a.spoken.add(spoken);
        a.all.add(all);
        if (a.sayThrows case final e?) throw e;
        if (a.throwsFor[device] case final e?) throw e;
        return a.sayReply;
      },
      lead: () async {
        a.calls.add(('lead', null));
        return a.leadIs;
      },
      seated: () async {
        a.calls.add(('seated', null));
        return a.seatedAre;
      },
      stop: (device) async {
        a.calls.add(('stop', device));
        return a.stopReply;
      },
      view: !view
          ? null
          : viewWith ??
              (target, device, {addr}) async {
                a.calls.add(('view', addr == null ? (target, device) : (target, device, addr)));
                return {'ok': true, 'shown': 'browser'};
              },
      voice: voice,
      tv: tv,
      speak: speak,
      onboard: onboard,
      deviceName: (d) => 'Mac $d',
      words: () => _zh,
    );

/// A computer that does whatever it is asked.
class _OnboardAsk implements OnboardAsk {
  final acts = <String>[];
  final args = <Map<String, Object?>>[];

  @override
  List<String> online() => ['d1'];

  @override
  Future<Map<String, dynamic>> ask(String via, String act, Map<String, Object?> a) async {
    acts.add(act);
    args.add(a);
    return {'ok': true, 'act': act};
  }
}

/// A center service with nothing in it.
class _NoDocs implements RtCenter {
  @override
  Future<Map<String, Object?>> all() async => {};

  @override
  Future<Object?> doc(String name) async => null;
}

/// Nowhere to play from: for the page's wiring only.
class _NoHere implements TvHere {
  @override
  int? portOf(String device, int port) => null;
  @override
  bool online(String device) => false;
  @override
  Future<String> fetch(String device, String addr, int size) async => throw const TvGetFailed('gone');
  @override
  Future<String> serve(String path, String addr) async => throw const TvGetFailed('gone');
}

void main() {
  TestWidgetsFlutterBinding.ensureInitialized();
  late _Asked a;
  setUp(() => a = _Asked());

  group('hello', () {
    test('lists the ops this rApp has: view only with a browser, voice only with a recogniser', () async {
      final v = CharTableVoice(() => null);
      expect(await _bridge(a, voice: v).call('hello', {}), {
        'v': 1,
        'ops': ['log', 'say', 'stop', 'view', 'voice']
      });
      expect(await _bridge(a, view: false).call('hello', {}), {
        'v': 1,
        'ops': ['log', 'say', 'stop']
      });
      expect(charRtOps, ['log', 'say', 'stop', 'view', 'voice', 'tv', 'speak', 'onboard']);
    });

    test('an op it does not know, or the voice it does not have, is refused', () async {
      final b = _bridge(a);
      await expectLater(b.call('wardrobe', {}), throwsA(isA<CharRtRefused>()));
      await expectLater(b.call('voice', {'action': 'start'}), throwsA(isA<CharRtRefused>()));
      expect(a.calls, isEmpty);
    });
  });

  group('onboard', () {
    late _OnboardAsk ask;
    late CharTableOnboard o;
    setUp(() {
      ask = _OnboardAsk();
      o = CharTableOnboard(ask: ask, center: () => _NoDocs(), cache: Directory.systemTemp, words: () => _zh);
    });

    test('listed only with a center service', () async {
      expect((await _bridge(a, onboard: o).call('hello', {}) as Map)['ops'], contains('onboard'));
      final none = CharTableOnboard(ask: ask, center: () => null, cache: Directory.systemTemp);
      expect((await _bridge(a, onboard: none).call('hello', {}) as Map)['ops'], isNot(contains('onboard')));
      await expectLater(_bridge(a).call('onboard', {'action': 'show', 'device': 'd1'}), throwsA(isA<CharRtRefused>()));
    });

    test("each action goes to a computer's service as the window's command", () async {
      final b = _bridge(a, onboard: o);
      await b.call('onboard', {'action': 'show', 'device': 'd1'});
      await b.call('onboard', {'action': 'start', 'device': 'd1', 'note': '先画脸'});
      await b.call('onboard', {'action': 'start', 'device': 'd1', 'note': '', 'only': 'voice'});
      await b.call('onboard', {'action': 'again', 'device': 'd1', 'which': 'voice', 'words': '再沉一点'});
      await b.call('onboard', {'action': 'pick', 'device': 'd1', 'which': 'voice', 'n': 2.0});
      expect(ask.acts, ['onboard_show', 'onboard_start', 'onboard_start', 'onboard_again', 'onboard_pick']);
      expect(ask.args, [
        {'device': 'd1'},
        {'device': 'd1', 'note': '先画脸'},
        {'device': 'd1', 'only': 'voice'},
        {'device': 'd1', 'which': 'voice', 'words': '再沉一点'},
        {'device': 'd1', 'n': 2, 'voice': true},
      ]);
      expect(await b.call('onboard', {'action': 'files', 'device': 'd1'}), {'faces': [], 'voices': []});
    });

    test('what the page should not have sent is refused, and nothing is asked', () async {
      final b = _bridge(a, onboard: o);
      for (final args in [
        {'action': 'seal', 'device': 'd1'},
        {'action': 'show', 'device': 'a b'},
        {'action': 'show'},
        {'action': 'start', 'device': 'd1', 'only': 'face'},
        {'action': 'start', 'device': 'd1', 'note': 3},
        {'action': 'start', 'device': 'd1', 'note': '字' * (charRtNoteMax + 1)},
        {'action': 'again', 'device': 'd1', 'which': 'hair'},
        {'action': 'again', 'device': 'd1', 'which': 'face', 'words': '字' * (charRtNoteMax + 1)},
        {'action': 'pick', 'device': 'd1', 'which': 'face', 'n': 0},
        {'action': 'pick', 'device': 'd1', 'which': 'face', 'n': 10},
        {'action': 'pick', 'device': 'd1', 'which': 'face', 'n': 1.5},
        {'action': 'pick', 'device': 'd1', 'which': 'face', 'n': '1'},
        {'action': 'pick', 'device': 'd1', 'n': 1},
      ]) {
        await expectLater(b.call('onboard', args), throwsA(isA<CharRtRefused>()), reason: '$args');
      }
      await b.call('onboard', {'action': 'start', 'device': 'd1', 'note': '字' * charRtNoteMax});
      expect(ask.acts, ['onboard_start']);
    });
  });

  group('say', () {
    test("goes to the Host's own device as the owner's, and its answer comes back as it came", () async {
      final r = await _bridge(a).call('say', {'device': 'd1', 'text': '看一下日志', 'queue': true, 'trace': 'rt-7'});
      expect(a.calls, [('say', ('d1', '看一下日志', true, 'rt-7'))]);
      expect(r, a.sayReply);
    });

    test('no device: to whoever takes up what is said to everyone; nobody does: no lead, nothing sent', () async {
      await _bridge(a).call('say', {'device': null, 'text': '大家好', 'queue': false});
      expect(a.calls, [('lead', null), ('say', ('d2', '大家好', false, null))]);
      a.calls.clear();
      a.leadIs = null;
      final r = await _bridge(a).call('say', {'text': '大家好'});
      expect(a.calls, [('lead', null)]);
      expect(r, {'ok': false, 'error': 'no lead', 'message': _zh.everyoneNoLead});
    });

    test('what did not go is {ok: false, error, message}, the rest of the answer kept', () async {
      a.sayReply = {'ok': false, 'error': 'blocked', 'device': 'd1', 'ask': {'msg': '要删掉吗？'}};
      final r = await _bridge(a).call('say', {'device': 'd1', 'text': '好'});
      expect(r, {
        'ok': false,
        'error': 'blocked',
        'message': _zh.rtAnswerFirst,
        'device': 'd1',
        'ask': {'msg': '要删掉吗？'}
      });
      a.sayReply = {'ok': false, 'error': 'working', 'no_queue': true};
      final busy = await _bridge(a).call('say', {'device': 'd1', 'text': '好'}) as Map;
      expect((busy['ok'], busy['error'], busy['no_queue']), (false, 'working', true));
      expect(busy['message'], _zh.chatNotSent(_zh.chatWhyWorking));
      a.sayThrows = HubException('offline');
      final off = await _bridge(a).call('say', {'device': 'd1', 'text': '好'});
      expect(off, {'ok': false, 'error': 'offline', 'message': _zh.chatWhyOffline('Mac d1')});
    });

    test('spoken-say: spoken: true goes on with the words untouched; anything else is not spoken', () async {
      final b = _bridge(a);
      await b.call('say', {'device': 'd1', 'text': '几点了', 'trace': 'rt-1', 'spoken': true});
      await b.call('say', {'device': 'd1', 'text': '几点了'});
      await b.call('say', {'device': 'd1', 'text': '几点了', 'spoken': 'yes'});
      expect(a.calls, [('say', ('d1', '几点了', false, 'rt-1')), ('say', ('d1', '几点了', false, null)), ('say', ('d1', '几点了', false, null))]);
      expect(a.spoken, [true, false, false]);
    });

    test('say-all: all: true with no device goes to every seated Host, each with all; one that did not go stops none', () async {
      a.seatedAre = ['d1', 'd2', 'd3'];
      a.throwsFor['d2'] = HubException('offline');
      final r = await _bridge(a).call('say', {'device': null, 'text': '大家好', 'all': true, 'spoken': true, 'trace': 'rt-9'}) as Map;
      expect(a.calls, [('seated', null), ('say', ('d1', '大家好', false, 'rt-9')), ('say', ('d2', '大家好', false, 'rt-9')), ('say', ('d3', '大家好', false, 'rt-9'))]);
      expect(a.all, [true, true, true]);
      expect(a.spoken, [true, true, true]);
      expect((r['ok'], r['result'], r['all']), (true, 'sent', true));
      final to = (r['to'] as List).cast<Map>();
      expect(to.map((t) => t['device']), ['d1', 'd2', 'd3']);
      expect((to[0]['ok'], to[2]['ok']), (true, true));
      expect(to[1], {'device': 'd2', 'ok': false, 'error': 'offline', 'message': _zh.chatWhyOffline('Mac d2')});
    });

    test('say-all: nobody seated, or none went: not sent, and why', () async {
      a.seatedAre = [];
      expect(await _bridge(a).call('say', {'text': '大家好', 'all': true}), {'all': true, 'ok': false, 'error': 'no seats', 'message': _zh.everyoneNoLead});
      a.seatedAre = ['d1'];
      a.throwsFor['d1'] = HubException('offline');
      final r = await _bridge(a).call('say', {'text': '大家好', 'all': true}) as Map;
      expect((r['ok'], r['error'], r['result'], r['all'], r['message']), (false, 'not sent', 'failed', true, _zh.chatWhyOffline('Mac d1')));
      expect((r['to'] as List).length, 1);
    });

    test('say-all: to one device with all: that one only, told it is to everyone; without all, as before', () async {
      final b = _bridge(a);
      await b.call('say', {'device': 'd1', 'text': '大家好', 'all': true});
      await b.call('say', {'device': null, 'text': '大家好'});
      await b.call('say', {'device': 'd1', 'text': '大家好', 'all': 'yes'});
      expect(a.calls, [('say', ('d1', '大家好', false, null)), ('lead', null), ('say', ('d2', '大家好', false, null)), ('say', ('d1', '大家好', false, null))]);
      expect(a.all, [true, false, false]);
    });

    test('refused: no words, a device that is no id, a number that is not one is dropped', () async {
      final b = _bridge(a);
      await expectLater(b.call('say', {'device': 'd1', 'text': '  '}), throwsA(isA<CharRtRefused>()));
      await expectLater(b.call('say', {'device': 'd1'}), throwsA(isA<CharRtRefused>()));
      await expectLater(b.call('say', {'device': 'a b', 'text': 'x'}), throwsA(isA<CharRtRefused>()));
      await expectLater(b.call('say', {'device': 7, 'text': 'x'}), throwsA(isA<CharRtRefused>()));
      expect(a.calls, isEmpty);
      await b.call('say', {'device': 'd1', 'text': 'x', 'trace': 'no spaces please'});
      expect(a.calls, [('say', ('d1', 'x', false, null))]);
    });
  });

  group('log', () {
    test('reads at most 50 turns, read only; the answer as it came', () async {
      final b = _bridge(a);
      expect(await b.call('log', {'device': 'd1', 'limit': 500}), {...a.logReply, 'ok': true});
      await b.call('log', {'device': 'd1', 'limit': 0});
      await b.call('log', {'device': 'd1', 'limit': 12});
      await b.call('log', {'device': 'd1'});
      expect(a.calls, [('log', ('d1', 50)), ('log', ('d1', 1)), ('log', ('d1', 12)), ('log', ('d1', charRtLimitMax))]);
      expect(charRtLimitMax, 50);
    });

    test('a refusal is {ok: false, error, message}', () async {
      a.logThrows = ChatException('not reached');
      expect(await _bridge(a).call('log', {'device': 'd1'}),
          {'ok': false, 'error': 'not reached', 'message': _zh.chatNotReachedHere});
      await expectLater(_bridge(a).call('log', {'limit': 3}), throwsA(isA<CharRtRefused>()));
    });
  });

  test("stop: to the Host's own device; one that waits on the owner is said so", () async {
    expect(await _bridge(a).call('stop', {'device': 'd1'}), a.stopReply);
    a.stopReply = {'ok': false, 'error': 'asking'};
    expect(await _bridge(a).call('stop', {'device': 'd1'}), {'ok': false, 'error': 'asking', 'message': _zh.chatWhyBlocked});
    a.stopReply = {'ok': false, 'error': 'not working'};
    expect((await _bridge(a).call('stop', {'device': 'd1'}) as Map)['message'], _zh.chatWhyNotWorking);
    expect(a.calls, [('stop', 'd1'), ('stop', 'd1'), ('stop', 'd1')]);
  });

  group('view', () {
    test('opens only a path or an http(s) address', () async {
      final b = _bridge(a);
      for (final ok in ['https://e.test/a?b=1', 'http://localhost:5173/', '/Users/me/notes/a.md', '~/sotvault/x.md', r'C:\Users\me\a.md', 'notes/a.md']) {
        expect(await b.call('view', {'target': ok, 'device': 'd1'}), {'ok': true, 'shown': 'browser'}, reason: ok);
      }
      for (final no in [
        'javascript:alert(1)',
        'file:///etc/passwd',
        'rapp-do:open?key=summary',
        'rapp-chars://table/index.html',
        'data:text/html,x',
        // Relative, without the device whose Host wrote it (rt-doc-open: with it, it is one).
        'notes/a.md',
        '//e.test/x',
        ' /Users/me/a.md',
        '/Users/me/a\nb.md',
        '',
        'https://',
      ]) {
        await expectLater(b.call('view', {'target': no}), throwsA(isA<CharRtRefused>()), reason: no);
      }
      await expectLater(b.call('view', {'target': 7}), throwsA(isA<CharRtRefused>()));
      expect(a.calls.length, 6);
      expect(a.calls.first, ('view', ('https://e.test/a?b=1', 'd1')));
    });

    test('takes a file a Host handed over by its rapp:// address (rt-docs): its device, session and path', () async {
      final b = _bridge(a);
      const addr = 'rapp://297283213/term:pty:1798438389T00/Users/bruce/git/x/%E5%91%A8%E6%8A%A5.md';
      expect(await b.call('view', {'addr': addr}), {'ok': true, 'shown': 'browser'});
      expect(a.calls.single, ('view', ('/Users/bruce/git/x/周报.md', '297283213', addr)));
      for (final no in <Object?>[
        7,
        '',
        'https://e.test/a',
        'rapp://297283213/term:pty:1',
        'rapp:///term:pty:1/a.md',
        'rapp://bad id!/term:pty:1/a.md',
        'rapp://297283213/term:pty:1/a\nb.md',
      ]) {
        await expectLater(b.call('view', {'addr': no}), throwsA(isA<CharRtRefused>()), reason: '$no');
      }
      expect(a.calls.length, 1);
      expect(charRtAddrOf('rapp://d1/term%3Apty%3A1/C:/a%20b.md'), (device: 'd1', term: 'term:pty:1', path: '/C:/a b.md'));
    });

    test('where nothing can be opened: {ok: false, message}', () async {
      expect(await _bridge(a, view: false).call('view', {'target': 'https://e.test'}),
          {'ok': false, 'error': 'unsupported', 'message': phoneWordsNow.viewLinkLeadsOut});
    });

    test('the kind of a target', () {
      expect(charRtTargetOf('https://e.test'), CharRtTarget.url);
      expect(charRtTargetOf('/a'), CharRtTarget.path);
      expect(charRtTargetOf(r'D:/a'), CharRtTarget.path);
      expect(charRtTargetOf('ftp://e.test'), isNull);
      expect(charRtTargetOf('https://e.test/a b'), isNull);
      // What a Host wrote, of its device (rt-doc-open): relative, Windows, with a blank or Chinese in it.
      for (final p in ['docs/周 报.md', './a.md', '../a.md', 'a.md', '~/a.md', r'C:\w\a.md', r'\\?\C:\w\a.md']) {
        expect(charRtTargetOf(p), CharRtTarget.path, reason: p);
      }
      for (final p in ['//server/a', r'\\server\a', '-a.md', 'javascript:alert(1)', 'rapp-copy:x', ' a.md', 'a\nb']) {
        expect(charRtTargetOf(p), isNull, reason: p);
      }
    });

    test('why a path a Host said was not found there (rt-doc-open)', () {
      expect([for (final e in ['offline', 'denied', 'not handed over', 'gone', 'no session', 'unknown op', 'old version', 'x']) charRtSaidCode(e)],
          ['offline', 'denied', 'denied', 'not_found', 'not_found', 'unsupported', 'unsupported', 'failed']);
    });
  });

  group('voice', () {
    const channel = MethodChannel('rapp/speech');
    final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    late List<MethodCall> calls;
    late String startReply;
    setUp(() {
      calls = [];
      startReply = 'ok';
      messenger.setMockMethodCallHandler(channel, (c) async {
        calls.add(c);
        return c.method == 'start' ? startReply : null;
      });
    });
    tearDown(() => messenger.setMockMethodCallHandler(channel, null));

    test("start, the words pushed as they come, stop gives the final; in front, as the button records", () async {
      final v = VoiceInput(finalWait: const Duration(seconds: 5));
      addTearDown(v.dispose);
      final voice = CharTableVoice(() => v);
      final pushed = <Map<String, Object?>>[];
      voice.push = pushed.add;
      final b = _bridge(a, voice: voice);
      expect(await b.call('voice', {'action': 'start'}), {'ok': true});
      expect(calls.single.method, 'start');
      expect(calls.single.arguments, isNull, reason: 'not background: leaving rApp stops it as the button does');
      await v.handle(const MethodCall('partial', {'text': '今天'}));
      await v.handle(const MethodCall('partial', {'text': '今天天气'}));
      expect(pushed, [
        {'partial': '今天'},
        {'partial': '今天天气'}
      ]);
      final stopped = b.call('voice', {'action': 'stop'});
      await Future<void>.delayed(Duration.zero);
      expect(calls.map((c) => c.method), ['start', 'stop']);
      await v.handle(const MethodCall('final', {'text': '今天天气不错'}));
      expect(await stopped, {'ok': true, 'final': '今天天气不错'});
      expect(voice.live, isFalse);
      expect(await b.call('voice', {'action': 'stop'}), {'ok': true, 'final': ''});
    });

    test('a start the system refuses is {ok: false, error, message}; an error while it listens is pushed', () async {
      final v = VoiceInput();
      addTearDown(v.dispose);
      final voice = CharTableVoice(() => v);
      final pushed = <Map<String, Object?>>[];
      voice.push = pushed.add;
      final b = _bridge(a, voice: voice);
      startReply = 'denied';
      expect(await b.call('voice', {'action': 'start'}),
          {'ok': false, 'error': 'denied', 'message': embedNow.voiceInputMicDenied});
      startReply = 'ok';
      expect(await b.call('voice', {'action': 'start'}), {'ok': true});
      await v.handle(const MethodCall('error', {'code': 'audio'}));
      expect(pushed.single['error'], 'audio');
      expect(pushed.single['message'], embedNow.voiceInputMicUnavailable);
      expect(voice.live, isFalse);
    });

    test('cancel drops it: nothing more is pushed; a second start while one is on is busy', () async {
      final v = VoiceInput();
      addTearDown(v.dispose);
      final voice = CharTableVoice(() => v);
      final pushed = <Map<String, Object?>>[];
      voice.push = pushed.add;
      final b = _bridge(a, voice: voice);
      expect(await b.call('voice', {'action': 'start'}), {'ok': true});
      expect((await b.call('voice', {'action': 'start'}) as Map)['error'], 'busy');
      expect(await b.call('voice', {'action': 'cancel'}), {'ok': true});
      await Future<void>.delayed(Duration.zero);
      expect(calls.map((c) => c.method), ['start', 'cancel']);
      await v.handle(const MethodCall('partial', {'text': '晚了'}));
      expect(pushed, isEmpty);
      await expectLater(b.call('voice', {'action': 'louder'}), throwsA(isA<CharRtRefused>()));
    });
  });

  group('the channel', () {
    final messenger = TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger;
    const codec = StandardMethodCodec();

    Future<Object?> fromNative(String id, String op, Map<String, Object?> args) {
      final done = Completer<Object?>();
      messenger.handlePlatformMessage('rapp/char-table', codec.encodeMethodCall(MethodCall('rt', {'id': id, 'op': op, 'args': args})),
          (reply) {
        try {
          done.complete(codec.decodeEnvelope(reply!));
        } catch (e) {
          done.completeError(e);
        }
      });
      return done.future;
    }

    test("native's rt goes to the pane's bridge; its refusal, or no bridge, is an error the page's call rejects with", () async {
      final p = ChannelCharTablePane();
      addTearDown(p.close);
      await expectLater(fromNative(p.id, 'hello', {}), throwsA(isA<PlatformException>()));
      p.rt = _bridge(a).call;
      expect(await fromNative(p.id, 'hello', {}), {
        'v': 1,
        'ops': ['log', 'say', 'stop', 'view']
      });
      expect(await fromNative(p.id, 'say', {'device': 'd1', 'text': '好', 'queue': false, 'owner': true}), a.sayReply);
      await expectLater(fromNative(p.id, 'say', {'device': 'd1'}),
          throwsA(isA<PlatformException>().having((e) => e.code, 'code', 'usage').having((e) => e.message, 'message', 'text')));
      await expectLater(fromNative('another', 'hello', {}), throwsA(isA<PlatformException>()));
    });

    test('rt.voice goes down as JSON', () async {
      final p = ChannelCharTablePane();
      addTearDown(p.close);
      final sent = <MethodCall>[];
      messenger.setMockMethodCallHandler(charTableChannel, (c) async {
        sent.add(c);
        return null;
      });
      addTearDown(() => messenger.setMockMethodCallHandler(charTableChannel, null));
      await p.voice({'partial': '今天'});
      expect(sent.single.method, 'voice');
      expect(sent.single.arguments, {'id': p.id, 'voice': '{"partial":"今天"}'});
    });

    test('rt.speak goes down as JSON; the audio session and the TV\'s origin by their own calls', () async {
      final p = ChannelCharTablePane();
      addTearDown(p.close);
      final sent = <MethodCall>[];
      messenger.setMockMethodCallHandler(charTableChannel, (c) async {
        sent.add(c);
        return null;
      });
      addTearDown(() => messenger.setMockMethodCallHandler(charTableChannel, null));
      await p.speak({'token': 'a', 'pcm': 'AAA='});
      await p.audio();
      await p.tvAllow('http://127.0.0.1:28011');
      await p.tvAllow(null);
      expect([for (final c in sent) c.method], ['speak', 'audio', 'tv', 'tv']);
      expect([for (final c in sent) c.arguments], [
        {'id': p.id, 'speak': '{"token":"a","pcm":"AAA="}'},
        {'id': p.id},
        {'id': p.id, 'allow': 'http://127.0.0.1:28011'},
        {'id': p.id, 'allow': null},
      ]);
    });
  });

  testWidgets("the page hands its bridge to the pane, the voice's pushes to rt.voice, and takes both back when it goes",
      (tester) async {
    final pane = FakeCharTablePane();
    final v = CharTableVoice(() => null);
    ChatBoard? Function()? boardOf;
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: CharTablePage(
        pad: true,
        make: () => CharTableController(
            source: FakeChat([hostJson('a', 0)]), metrics: () async => const MetricBoard(), pane: pane, sync: FakeSync(), pad: true),
        bridge: (context, board) {
          boardOf = board;
          return _bridge(a, voice: v);
        },
      ),
    ));
    await tester.pump();
    expect(pane.rt, isNotNull);
    expect(await pane.rt!('hello', {}), {
      'v': 1,
      'ops': ['log', 'say', 'stop', 'view', 'voice']
    });
    expect(boardOf!()?.hosts.single.device, 'a');
    v.push!({'partial': '今'});
    expect(pane.callsOf('voice'), [
      {'partial': '今'}
    ]);
    await tester.pumpWidget(const SizedBox());
    expect(pane.rt, isNull);
    expect(v.push, isNull);
  });

  testWidgets("the page hands rt.speak, the audio session and the TV's way out to the pane, and takes them back", (tester) async {
    final pane = FakeCharTablePane();
    final sp = CharTableSpeak(() => const LlmEndpoint(), clean: (t) async => t, words: () => _zh);
    final tv = CharTableTv(center: () => null, logic: () => null, here: _NoHere(), names: () => {});
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      home: CharTablePage(
        pad: true,
        make: () => CharTableController(
            source: FakeChat([hostJson('a', 0)]), metrics: () async => const MetricBoard(), pane: pane, sync: FakeSync(), pad: true),
        bridge: (context, board) => _bridge(a, tv: tv, speak: sp),
      ),
    ));
    await tester.pump();
    expect(await pane.rt!('hello', {}), {
      'v': 1,
      'ops': ['log', 'say', 'stop', 'view']
    }, reason: 'no center service, no gateway: neither tv nor speak');
    sp.push!({'token': 'a', 'end': true});
    await sp.ready!();
    await tv.allow!('https://e.test');
    expect(pane.callsOf('speak'), [
      {'token': 'a', 'end': true}
    ]);
    expect(pane.callsOf('audio'), [null]);
    expect(pane.callsOf('tv'), ['https://e.test']);
    await tester.pumpWidget(const SizedBox());
    expect(sp.push, isNull);
    expect(sp.ready, isNull);
    expect(tv.allow, isNull);
  });
}

