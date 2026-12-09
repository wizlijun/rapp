import 'dart:convert';
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/pages/trust_page.dart';
import 'package:rapp/trust_model.dart';

import 'ui/helpers.dart';

class _Fake implements TrustSource {
  _Fake(this.view);
  TrustView view;
  final asked = <String>[];
  @override
  String get deviceName => 'mac';
  @override
  Future<TrustView> load() async => view;
  @override
  Future<TrustView> set(String kind, {required bool open, String? text}) async {
    asked.add('$kind $open ${text ?? ''}'.trim());
    view = TrustView(open: open ? [...view.open, TrustOpen(kind, text: text)] : [for (final o in view.open) if (o.kind != kind) o], recent: view.recent);
    return view;
  }

  @override
  Future<TrustView> decline(String kind, {String? text}) async => view;
  @override
  Future<TrustView> regret(AuditLine line) async => view;
}

void main() {
  test('this machine: open, close, the audit lines, and what may be opened', () async {
    final dir = Directory.systemTemp.createTempSync('trust');
    var tick = 0;
    final s = LocalTrustSource(dir.path, deviceName: '本机', deviceId: '250068177', now: () => DateTime(2026, 12, 9, 10, 0, tick++));
    expect((await s.load()).open, isEmpty);
    Directory('${dir.path}/audit').createSync();
    File('${dir.path}/audit/2026-12-09.jsonl').writeAsStringSync([
      jsonEncode({'ts': 1, 'via': 'send', 'who': 'term', 'kind': ['cargo test'], 'text': 'cargo test', 'decision': 'denied'}),
      jsonEncode({'ts': 2, 'via': 'send', 'who': 'term', 'never': 'delete', 'text': 'rm -rf /', 'decision': 'denied'}),
      'not json',
    ].map((l) => '$l\n').join());
    var v = await s.load();
    expect(v.recent.map((l) => l.text), ['rm -rf /', 'cargo test'], reason: 'newest first');
    await expectLater(s.set('ls', open: true), throwsStateError);
    v = await s.set('cargo test', open: true);
    v = await s.set('read-only', open: true);
    expect(v.open.map((o) => o.kind), ['cargo test', 'read-only']);
    final saved = jsonDecode(File('${dir.path}/trust.json').readAsStringSync()) as Map;
    expect((saved['version'], (saved['open'] as List).first['device']), (1, '250068177'));
    if (!Platform.isWindows) {
      expect(File('${dir.path}/trust.json').statSync().modeString(), 'rw-------');
    }
    v = await s.set('cargo test', open: false);
    expect(v.open.map((o) => o.kind), ['read-only']);
    final decided = v.recent.where((l) => l.via == 'trust').map((l) => '${l.decision} ${l.kinds.join()} ${l.who}').toList();
    expect(decided, ['closed cargo test person', 'opened read-only person', 'opened cargo test person']);
    dir.deleteSync(recursive: true);
  });

  test('a literal kind needs its own line', () {
    const l = AuditLine(1, 'send', 'term', 'denied', kinds: ['lit:0123456789abcdef'], text: 'echo \$(date)');
    expect(mayOpen('lit:0123456789abcdef', [l], text: 'echo \$(date)'), isTrue);
    expect(mayOpen('lit:0123456789abcdef', [l]), isFalse);
    expect(mayOpen('read-file', const []), isTrue);
    // A question that said nothing of itself (Codex 0.172.0): its literal kind is every such question.
    const none = AuditLine(2, 'answer', 'term', 'refused', kinds: ['lit:e3b0c44298fc1c14'], text: '');
    expect(mayOpen('lit:e3b0c44298fc1c14', [none], text: ''), isFalse);
  });

  testWidgets('a line that says nothing of what was asked has no 放开', (tester) async {
    final f = _Fake(const TrustView(open: [], recent: [AuditLine(1, 'answer', 'term', 'refused', kinds: ['lit:e3b0c44298fc1c14'], caller: 'host', target: 'cx')]));
    await tester.pumpWidget(wrap(TrustPage(source: f)));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.byKey(const Key('trust-line-0')), 100);
    expect(find.descendant(of: find.byKey(const Key('trust-line-0')), matching: find.byType(TextButton)), findsNothing);
    expect(tester.takeException(), isNull);
  });

  testWidgets('the page: the 4 classes switch, what is open closes, a line opens its kind, never has no button', (tester) async {
    final f = _Fake(const TrustView(open: [TrustOpen('cargo test')], recent: [
      AuditLine(3, 'send', 'term', 'denied', kinds: ['lit:0123456789abcdef'], text: 'echo \$(date)', caller: 'host', target: 'sh'),
      AuditLine(2, 'send', 'term', 'denied', never: 'delete', text: 'rm -rf /', caller: 'host'),
      AuditLine(1, 'send', 'term', 'allowed_once', kinds: ['touch'], text: 'touch x', caller: 'host', said: null),
    ]));
    await tester.pumpWidget(wrap(TrustPage(source: f)));
    await tester.pumpAndSettle();
    expect(find.text('放行 · mac'), findsOneWidget);
    await tester.tap(find.byKey(const Key('trust-builtin-read-only')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('收回'));
    await tester.pumpAndSettle();
    await tester.scrollUntilVisible(find.byKey(const Key('trust-open-from-0-lit:0123456789abcdef')), 100);
    await tester.tap(find.byKey(const Key('trust-open-from-0-lit:0123456789abcdef')));
    await tester.pumpAndSettle();
    expect(find.byKey(const Key('trust-line-1')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('trust-line-1')), matching: find.byType(TextButton)), findsNothing, reason: 'always asked');
    expect(f.asked, ['read-only true', 'cargo test false', 'lit:0123456789abcdef true echo \$(date)']);
    expect(tester.takeException(), isNull);
  });
}
