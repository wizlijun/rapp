import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/trust_model.dart';

/// No hub process: every request is answered by [_Hub.setTrust].
class _NoWire implements HubTransport {
  final _in = StreamController<String>();
  @override
  Stream<String> get lines => _in.stream;
  @override
  void send(String line) {}
  @override
  Future<void> close() => _in.close();
}

/// A hub whose `set_trust` gives [reply]; what was sent, as `close kind` or `<mark> kind`.
class _Hub extends HubClient {
  _Hub(this.reply) : super(_NoWire());
  final TrustView Function(String kind, String? mark) reply;
  final sent = <String>[];
  @override
  Future<TrustView> setTrust(String id, String kind, {required bool open, String? text, String? mark, int? of}) async {
    sent.add('${mark ?? 'close'} $kind');
    return reply(kind, mark);
  }
}

const n = 3;
var _ts = 0;

/// A line of the record; [host] true (Host related) unless said otherwise.
AuditLine a(String decision, List<String> kinds,
        {String via = 'send', String who = 'person', bool? host = true, String? never, String? text, String? caller, String? target}) =>
    AuditLine(++_ts, via, who, decision,
        kinds: kinds, never: never, text: text, host: host, callerName: caller, targetName: target);

List<AuditLine> times(int k, AuditLine Function() f) => [for (var i = 0; i < k; i++) f()];

List<String> proposed(List<AuditLine> seen, {List<TrustOpen> open = const [], String? hostName}) =>
    [for (final p in trustProposals(seen, open, n: n, hostName: hostName)) '${p.kind} ${p.count}'];

void main() {
  test('counts_to_n', () {
    expect(proposed(times(n, () => a('allowed_once', ['touch']))), ['touch $n']);
    expect(proposed(times(n - 1, () => a('allowed_once', ['touch']))), isEmpty);
    // Newest first counts the same.
    expect(proposed(times(n, () => a('allowed_once', ['touch'])).reversed.toList()), ['touch $n']);
  });

  test('a_denial_resets', () {
    final seen = [...times(n - 1, () => a('allowed_once', ['touch'])), a('denied', ['touch']), a('allowed_once', ['touch'])];
    expect(proposed(seen), isEmpty);
    expect(proposed([...seen, ...times(n - 1, () => a('allowed_once', ['touch']))]), ['touch $n']);
    // A denial by the terminal itself, or not Host related, does not reset.
    expect(proposed([...times(n - 1, () => a('allowed_once', ['touch'])), a('denied', ['touch'], who: 'term'), a('allowed_once', ['touch'])]),
        ['touch $n']);
    expect(proposed([...times(n - 1, () => a('allowed_once', ['touch'])), a('denied', ['touch'], host: false), a('allowed_once', ['touch'])]),
        ['touch $n']);
  });

  test('declined_and_regretted_reset', () {
    for (final d in ['declined', 'regretted', 'closed']) {
      final seen = [...times(n - 1, () => a('allowed_once', ['touch'])), a(d, ['touch'], via: 'trust', host: null), a('allowed_once', ['touch'])];
      expect(proposed(seen), isEmpty, reason: d);
      expect(proposed([...seen, ...times(n - 1, () => a('allowed_once', ['touch']))]), ['touch $n'], reason: d);
    }
    // Not through the page: no reset.
    expect(proposed([...times(n - 1, () => a('allowed_once', ['touch'])), a('closed', ['touch'], via: 'send'), a('allowed_once', ['touch'])]),
        ['touch $n']);
  });

  test('only_host_lines_count', () {
    expect(proposed(times(n, () => a('allowed_once', ['touch'], host: false)), hostName: 'host'), isEmpty);
    expect(proposed(times(n, () => a('allowed_once', ['touch'], host: null, target: 'host')), hostName: 'host'), ['touch $n']);
    expect(proposed(times(n, () => a('allowed_once', ['touch'], host: null, caller: 'host')), hostName: 'host'), ['touch $n']);
    expect(proposed(times(n, () => a('allowed_once', ['touch'], host: null, target: 'cx')), hostName: 'host'), isEmpty);
    expect(proposed(times(n, () => a('allowed_once', ['touch'], host: null, target: 'host'))), isEmpty, reason: 'no Host component');
    expect(proposed(times(n, () => a('allowed_once', ['touch'], who: 'term'))), isEmpty);
  });

  test('never_and_empty_literals', () {
    expect(proposed(times(n, () => a('allowed_once', ['touch'], never: 'delete'))), isEmpty);
    expect(proposed(times(n, () => a('allowed_once', ['lit:e3b0c44298fc1c14'], text: 'x'))), isEmpty);
    expect(proposed(times(n, () => a('allowed_once', ['lit:0123456789abcdef']))), isEmpty);
    expect(proposed(times(n, () => a('allowed_once', ['lit:0123456789abcdef'], text: 'make x'))), ['lit:0123456789abcdef $n']);
  });

  test('open_is_not_proposed', () {
    expect(proposed(times(n, () => a('allowed_once', ['touch'])), open: const [TrustOpen('touch')]), isEmpty);
  });

  test('multi_kind_line', () {
    final seen = [...times(n - 1, () => a('allowed_once', ['ls'])), a('allowed_once', ['ls', 'touch']), ...times(n - 1, () => a('allowed_once', ['touch']))];
    expect(proposed(seen), ['touch $n', 'ls $n'], reason: 'newest last first');
    final p = trustProposals(seen, const [], n: n);
    expect(p.first.lastTs, seen.last.ts);
    expect(p.last.lastTs, seen[n - 1].ts);
  });

  test('literal_text_is_latest', () {
    final seen = [a('allowed_once', ['lit:0123456789abcdef'], text: 'old'), ...times(n - 1, () => a('allowed_once', ['lit:0123456789abcdef'], text: 'new'))];
    expect(trustProposals(seen.reversed.toList(), const [], n: n).single.text, 'new');
    expect(trustProposals(times(n, () => a('allowed_once', ['touch'], text: 'touch x')), const [], n: n).single.text, isNull,
        reason: 'only a literal kind carries its line');
  });

  test('the page gives seen and host_name; an old one neither', () {
    final v = TrustView.parse({
      'open': [],
      'recent': [],
      'seen': [
        {'ts': 2, 'via': 'send', 'who': 'person', 'kind': ['ls'], 'decision': 'allowed_once', 'host': true, 'of': 1, 'by': ['read-only'], 'caller': {'id': 'a', 'name': 'host'}, 'target': {'id': 'b'}},
      ],
      'host_name': 'host',
    });
    final l = v.seen!.single;
    expect((l.host, l.of, l.callerName, l.targetName, l.target), (true, 1, 'host', null, 'b'));
    expect(l.by, ['read-only']);
    expect((v.hostName, v.canMark), ('host', true));
    final old = TrustView.parse({'open': [], 'recent': []});
    expect((old.seen, old.hostName, old.canMark), (null, null, false));
  });

  test('the Host component name', () {
    expect(hostComponentName(null), isNull);
    expect(hostComponentName([{'id': 'load'}]), isNull);
    expect(hostComponentName([{'id': 'host', 'on': false}]), 'host');
    expect(hostComponentName([{'id': 'host', 'config': {'name': 'hq'}}]), 'hq');
  });

  test('what a regret closes', () {
    expect(regretCloses(const AuditLine(1, 'send', 'person', 'allowed_once', kinds: ['touch'])), isEmpty);
    expect(regretCloses(const AuditLine(1, 'answer', 'term', 'allowed_once', kinds: ['ls'], by: ['read-only'])), ['read-only']);
    expect(regretCloses(const AuditLine(1, 'answer', 'term', 'allowed_once', kinds: ['touch'])), ['touch'], reason: 'no by: its kinds');
    expect(regretCloses(const AuditLine(1, 'send', 'term', 'open', kinds: ['ls'], by: ['read-only'])), ['read-only']);
    expect(regretCloses(const AuditLine(1, 'send', 'term', 'denied', kinds: ['ls'])), isEmpty);
  });

  group('another device', () {
    const line = AuditLine(10, 'send', 'term', 'open', kinds: ['ls', 'touch'], by: ['read-only', 'touch']);
    test('a close the device did not take ends the regret, and is what it gives', () async {
      final hub = _Hub((k, m) => k == 'read-only' ? const TrustView(failed: 'no') : const TrustView());
      final v = await HubTrustSource(hub, 'd', deviceName: 'd').regret(line);
      expect(v.failed, 'no');
      expect(hub.sent, ['close read-only']);
    });

    test('a mark the device did not take ends it too', () async {
      final hub = _Hub((k, m) => m == 'regret' ? const TrustView(unsupported: true) : const TrustView());
      final v = await HubTrustSource(hub, 'd', deviceName: 'd').regret(line);
      expect(v.unsupported, isTrue);
      expect(hub.sent, ['close read-only', 'close touch', 'regret ls']);
    });

    test("the Host's answer closes what let it, as an open line", () async {
      final hub = _Hub((k, m) => const TrustView(seen: []));
      final v = await HubTrustSource(hub, 'd', deviceName: 'd')
          .regret(const AuditLine(10, 'answer', 'term', 'allowed_once', kinds: ['ls'], by: ['read-only'], host: true));
      expect(v.canMark, isTrue);
      expect(hub.sent, ['close read-only', 'regret ls']);
    });
  });

  group('this machine', () {
    late Directory dir;
    late LocalTrustSource s;
    List<Map> audit() => [
          for (final f in Directory('${dir.path}/audit').listSync().whereType<File>())
            for (final l in f.readAsLinesSync()) jsonDecode(l) as Map
        ]..sort((x, y) => (x['ts'] as int).compareTo(y['ts'] as int));
    List<String> opened() => [for (final o in (jsonDecode(File('${dir.path}/trust.json').readAsStringSync())['open'] as List)) o['kind'] as String];

    setUp(() {
      dir = Directory.systemTemp.createTempSync('trust');
      var tick = 0;
      s = LocalTrustSource(dir.path, deviceName: '本机', deviceId: 'dev', hostName: () => 'host', now: () => DateTime(2026, 12, 9, 10, 0, tick++));
      Directory('${dir.path}/audit').createSync();
      File('${dir.path}/audit/2026-12-09.jsonl').writeAsStringSync([
        {'ts': 1, 'via': 'send', 'who': 'person', 'kind': ['touch'], 'decision': 'allowed_once', 'host': true},
        {'ts': 2, 'via': 'send', 'who': 'term', 'kind': ['ls', 'touch'], 'decision': 'open', 'by': ['read-only', 'touch']},
        {'ts': 3, 'via': 'send', 'who': 'term', 'kind': ['pwd'], 'decision': 'void'},
      ].map((l) => '${jsonEncode(l)}\n').join());
    });
    tearDown(() => dir.deleteSync(recursive: true));

    test('a write keeps which defaults were added', () async {
      File('${dir.path}/trust.json').writeAsStringSync(jsonEncode({
        'version': 1,
        'defaults': 1,
        'open': [
          {'kind': 'claude', 'since': 5, 'device': trustDefaultDevice},
        ],
      }));
      await s.set('claude', open: false);
      await s.set('touch', open: true);
      final doc = jsonDecode(File('${dir.path}/trust.json').readAsStringSync()) as Map;
      expect(doc['defaults'], 1);
      expect(opened(), ['touch']);
    });

    test('load gives seen (the answers only) and the host name', () async {
      final v = await s.load();
      expect(v.seen!.map((l) => l.ts), [1]);
      expect((v.hostName, v.canMark), ('host', true));
    });

    test('decline writes a line, trust.json untouched', () async {
      await s.set('touch', open: true);
      final before = File('${dir.path}/trust.json').readAsStringSync();
      final v = await s.decline('lit:0123456789abcdef', text: 'make x');
      expect(File('${dir.path}/trust.json').readAsStringSync(), before);
      final l = audit().last;
      expect(l, {'ts': l['ts'], 'via': 'trust', 'who': 'person', 'device': 'dev', 'kind': ['lit:0123456789abcdef'], 'text': 'make x', 'decision': 'declined'});
      expect(v.seen!.first.decision, 'declined');
    });

    test('regret closes what let the line through and marks each kind', () async {
      await s.set('read-only', open: true);
      await s.set('touch', open: true);
      final line = (await s.load()).recent.firstWhere((l) => l.ts == 2);
      await s.regret(line);
      expect(opened(), isEmpty);
      final after = audit().where((l) => l['ts'] as int > 3 && l['decision'] != 'opened').toList();
      expect(after.where((l) => l['decision'] == 'closed').map((l) => (l['kind'] as List).single).toSet(), {'read-only', 'touch'});
      final regretted = after.where((l) => l['decision'] == 'regretted').toList();
      expect(regretted.map((l) => (l['kind'] as List).single).toSet(), {'ls', 'touch'}, reason: 'its kinds only');
      expect(regretted.every((l) => l['of'] == 2 && l['via'] == 'trust' && l['who'] == 'person' && l['device'] == 'dev'), isTrue);
      expect(after.length, 4);
    });

    test('regret of an allowed_once line closes nothing', () async {
      await s.set('touch', open: true);
      final line = (await s.load()).recent.firstWhere((l) => l.ts == 1);
      await s.regret(line);
      expect(opened(), ['touch']);
      final l = audit().last;
      expect((l['decision'], (l['kind'] as List).single, l['of']), ('regretted', 'touch', 1));
      expect(audit().where((l) => l['decision'] == 'closed'), isEmpty);
    });

    test('regret of an open line closes only what let it through', () async {
      await s.set('read-only', open: true);
      await s.set('ls', open: true);
      await s.regret(const AuditLine(10, 'send', 'term', 'open', kinds: ['ls'], by: ['read-only']));
      expect(opened(), ['ls']);
      final marks = audit().where((l) => l['decision'] == 'closed' || l['decision'] == 'regretted').map((l) => '${l['decision']} ${(l['kind'] as List).single}');
      expect(marks, ['closed read-only', 'regretted ls']);
    });

    test("regret of the Host's answer closes what let it", () async {
      await s.set('read-only', open: true);
      await s.set('touch', open: true);
      await s.regret(const AuditLine(10, 'answer', 'term', 'allowed_once', kinds: ['ls'], by: ['read-only'], host: true));
      expect(opened(), ['touch']);
      final marks = audit().where((l) => l['decision'] == 'closed' || l['decision'] == 'regretted').map((l) => '${l['decision']} ${(l['kind'] as List).single}');
      expect(marks, ['closed read-only', 'regretted ls']);
    });

    test('regret of an old open line without by closes the kinds that are open', () async {
      await s.set('touch', open: true);
      await s.regret(const AuditLine(9, 'send', 'term', 'open', kinds: ['ls', 'touch']));
      expect(opened(), isEmpty);
      final marks = audit().where((l) => l['decision'] == 'closed' || l['decision'] == 'regretted').map((l) => '${l['decision']} ${(l['kind'] as List).single}');
      expect(marks, ['closed touch', 'regretted ls', 'regretted touch']);
    });
  });
}
