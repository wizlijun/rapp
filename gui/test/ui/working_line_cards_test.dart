// 在干活的卡片 (card-working-line spec): which cards get the flowing line, and how.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/load_model.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/local_terms.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_block.dart';
import 'package:rapp/ui/session_model.dart';
import 'package:rapp/ui/working_line.dart';

import '../fakes.dart';
import 'helpers.dart';

final _line = find.byKey(const Key('working-line'));

void main() {
  group('SessionCard', () {
    Widget card(WorkingLine? w) => wrap(SizedBox(
          width: 260,
          child: SessionCard(
            frameKey: const Key('f'),
            lamp: Lamp.active,
            title: 'claude · rapp',
            second: const Text('在干活'),
            spoken: 'claude · rapp，在干活',
            working: w,
          ),
        ));

    testWidgets('吃力: the line, the same height, a panting lamp', (tester) async {
      await tester.pumpWidget(card(const WorkingLine(strain: Strain.hard, pace: Duration(seconds: 2))));
      expect(_line, findsOneWidget);
      expect(tester.getSize(find.byKey(const Key('f'))).height, sessionBlockHeight);
      expect(find.ancestor(of: find.byType(StatusLamp), matching: find.byType(PantingLamp)), findsOneWidget);
      expect(tester.widget<PantingLamp>(find.byType(PantingLamp)).active, isTrue);
      expect(find.ancestor(of: _line, matching: find.byType(RepaintBoundary)), findsWidgets);
    });

    testWidgets('使劲: the line, the lamp still', (tester) async {
      await tester.pumpWidget(card(const WorkingLine(strain: Strain.push, pace: Duration(seconds: 2))));
      expect(_line, findsOneWidget);
      expect(tester.widget<PantingLamp>(find.byType(PantingLamp)).active, isFalse);
    });

    testWidgets('a strain change keeps the lamp itself', (tester) async {
      await tester.pumpWidget(card(const WorkingLine(strain: Strain.push, pace: Duration(seconds: 2))));
      final before = tester.element(find.byType(StatusLamp));
      await tester.pumpWidget(card(const WorkingLine(strain: Strain.hard, pace: Duration(seconds: 2))));
      expect(tester.element(find.byType(StatusLamp)), same(before));
      expect(tester.widget<PantingLamp>(find.byType(PantingLamp)).active, isTrue);
    });

    testWidgets('not working: neither', (tester) async {
      await tester.pumpWidget(card(null));
      expect(_line, findsNothing);
      expect(find.byType(PantingLamp), findsNothing);
    });

    testWidgets('a screen reader hears the same', (tester) async {
      final h = tester.ensureSemantics();
      await tester.pumpWidget(card(null));
      final plain = tester.getSemantics(find.byKey(const Key('f'))).label;
      await tester.pumpWidget(card(const WorkingLine(strain: Strain.hard, pace: Duration(seconds: 2))));
      expect(tester.getSemantics(find.byKey(const Key('f'))).label, plain);
      h.dispose();
    });
  });

  group('SessionBlock', () {
    late FakeTransport t;
    late HubClient hub;
    late MainState s;
    late Directory tmp;

    setUp(() async {
      tmp = Directory.systemTemp.createTempSync('working_line_cards');
      t = FakeTransport();
      hub = HubClient(t);
      t.emit({
        'event': 'hosts',
        'hosts': [
          {'id': 'A', 'name': 'mini'},
        ],
      });
      await Future<void>.delayed(Duration.zero);
      s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    });

    tearDown(() {
      s.dispose();
      tmp.deleteSync(recursive: true);
    });

    SessionEntry entry(Lamp lamp, {TermPs? ps, Standby? standby, int? bytes}) => SessionEntry(
          sid: 1,
          id: 'A',
          app: 'term:pty:1',
          appName: 'claude',
          device: 'mini',
          path: 'lan',
          lamp: lamp,
          ps: ps,
          standby: standby,
          bytesPerSecond: bytes,
        );

    Widget block(SessionEntry e) => wrap(SizedBox(width: 260, child: SessionBlock(state: s, entry: e)));

    testWidgets('working shows the line only while the session is up', (tester) async {
      const w = TermPs('working');
      for (final l in [Lamp.active, Lamp.idle]) {
        await tester.pumpWidget(block(entry(l, ps: w)));
        expect(_line, findsOneWidget, reason: '$l');
      }
      for (final l in [Lamp.disconnected, Lamp.connecting, Lamp.offline]) {
        await tester.pumpWidget(block(entry(l, ps: w)));
        expect(_line, findsNothing, reason: '$l');
      }
      await tester.pumpWidget(block(entry(Lamp.notOpened, ps: w, standby: Standby.stopped)));
      expect(_line, findsNothing);
    });

    testWidgets('idle and plain 活动 have none', (tester) async {
      await tester.pumpWidget(block(entry(Lamp.active, ps: const TermPs('idle'))));
      expect(_line, findsNothing);
      await tester.pumpWidget(block(entry(Lamp.active, bytes: 12000)));
      expect(_line, findsNothing);
    });

    testWidgets('strain comes from the device 余力', (tester) async {
      hub.loads['A'] = const DeviceLoad(at: 1, headroom: 10, term: true);
      await tester.pumpWidget(block(entry(Lamp.active, ps: const TermPs('working'))));
      expect(tester.widget<WorkingLineBar>(find.byType(WorkingLineBar)).line.strain, Strain.hard);
      hub.loads.remove('A');
      await tester.pumpWidget(block(entry(Lamp.active, ps: const TermPs('working'))));
      expect(tester.widget<WorkingLineBar>(find.byType(WorkingLineBar)).line.strain, Strain.push);
    });

    test('a device holds its strain near a threshold', () {
      hub.loads['A'] = const DeviceLoad(at: 1, headroom: 17, term: true);
      expect(s.deviceStrain('A'), Strain.hard);
      hub.loads['A'] = const DeviceLoad(at: 2, headroom: 23, term: true);
      expect(s.deviceStrain('A'), Strain.hard);
      hub.loads['A'] = const DeviceLoad(at: 3, headroom: 26, term: true);
      expect(s.deviceStrain('A'), Strain.push);
      hub.loads['A'] = const DeviceLoad(at: 4, headroom: 19, term: true);
      expect(s.deviceStrain('A'), Strain.hard);
    });

    testWidgets('a working card that disconnects loses it', (tester) async {
      await tester.pumpWidget(block(entry(Lamp.active, ps: const TermPs('working'))));
      expect(_line, findsOneWidget);
      await tester.pumpWidget(block(entry(Lamp.disconnected, ps: const TermPs('working'))));
      expect(_line, findsNothing);
    });
  });

  group('LocalTerms', () {
    final now = DateTime.utc(2026, 11, 30, 12);
    final secs = now.millisecondsSinceEpoch ~/ 1000;
    TermRow row({TermPs? ps, bool dead = false}) =>
        TermRow('term:pty:a', 'claude · rapp', 'zsh', null, 1, 0, 1, dead, false, ps: ps);
    Widget terms(TermRow r) => wrap(Align(
          alignment: Alignment.topLeft,
          child: SizedBox(width: 260, child: LocalTerms(rows: [r], onNew: () {}, onFront: null, strain: Strain.easy, now: now)),
        ));

    testWidgets('a working row gets the line, by this machine\'s 余力 and its time', (tester) async {
      await tester.pumpWidget(terms(row(ps: TermPs('working', since: secs - 1000))));
      final l = tester.widget<WorkingLineBar>(find.byType(WorkingLineBar)).line;
      expect((l.strain, l.pace), (Strain.easy, const Duration(milliseconds: 1600)));
    });

    testWidgets('a dead row or one without status has none', (tester) async {
      await tester.pumpWidget(terms(row(ps: const TermPs('working'), dead: true)));
      expect(_line, findsNothing);
      await tester.pumpWidget(terms(row()));
      expect(_line, findsNothing);
    });

    testWidgets('Linux desktop: working LocalTerms row shows progress/strain line and respects reduced motion',
        variant: TargetPlatformVariant.only(TargetPlatform.linux), (tester) async {
      await tester.pumpWidget(MediaQuery(
        data: const MediaQueryData(disableAnimations: true),
        child: terms(row(ps: TermPs('working', since: secs - 200, progress: 60))),
      ));
      final bar = tester.widget<WorkingLineBar>(find.byType(WorkingLineBar));
      expect(bar.line.strain, Strain.easy);
      expect(bar.line.pace, const Duration(milliseconds: 2200));
      expect(bar.line.progress, closeTo(0.6, 1e-6));
    });
  });
}
