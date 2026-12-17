import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/device_os.dart';
import 'package:rapp/ui/first_run.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import 'first_run_fakes.dart';

const _peer = ServiceSession(1, '10.0.0.5', 'term:pty:a', 'lan', 0, id: 'phone1');

TermList _watched({int attached = 1}) => termListFromJson({
      'terms': [
        {'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'attached': attached},
      ],
    }, 'local');

void main() {
  late Directory tmp;
  late UiPrefs prefs;
  var writes = 0;
  setUp(() {
    tmp = Directory.systemTemp.createTempSync('rapp_first_run');
    prefs = UiPrefs();
    writes = 0;
  });
  tearDown(() {
    try {
      tmp.deleteSync(recursive: true);
    } catch (_) {}
  });

  FirstRun make({bool permissions = true}) =>
      FirstRun(prefs: prefs, write: () => writes++, permissions: permissions);

  /// The prefs saved and read back, as after a restart.
  FirstRun restart({bool permissions = true}) {
    prefs.save(tmp.path);
    prefs = UiPrefs.load(tmp.path);
    return make(permissions: permissions);
  }

  bool feed(FirstRun f,
          {bool hostsKnown = true, int hosts = 0, ServiceStatus? status = const ServiceStatus(id: 'me'), TermList? terms}) =>
      f.update(hostsKnown: hostsKnown, hosts: hosts, status: status, localTerms: terms);

  const granted = ServiceStatus(id: 'me', screenRecording: true, accessibility: true);

  group('FirstRun', () {
    test('a new Mac: nothing until the hub and the service have both answered, then three steps in order', () {
      final f = make();
      expect(f.showCard, isFalse);
      feed(f, hostsKnown: false);
      expect(f.showCard, isFalse);
      feed(f, status: null);
      expect(f.showCard, isFalse);
      expect(feed(f), isTrue);
      expect(f.showCard, isTrue);
      expect(f.steps, [FirstRunStep.addDevice, FirstRunStep.firstTerm, FirstRunStep.connectable]);
      expect(f.current, FirstRunStep.addDevice);
      expect(prefs.firstRunDone, isFalse);
      expect(writes, 0);
    });

    test('a Mac that has added a device: no card, marked done at once (an update)', () {
      final f = make();
      feed(f, hosts: 1);
      expect(f.showCard, isFalse);
      expect(prefs.firstRunDone, isTrue);
      expect(writes, 1);
    });

    test('a Mac being connected in at its first start: no card, marked done (an update)', () {
      final f = make();
      feed(f, status: const ServiceStatus(id: 'me', sessions: [_peer]));
      expect(f.showCard, isFalse);
      expect(prefs.firstRunDone, isTrue);
      expect(writes, 1);
    });

    test('this Mac itself, or a file side connection, is not another device', () {
      final f = make();
      feed(f,
          status: const ServiceStatus(id: 'me', sessions: [
            ServiceSession(1, '127.0.0.1', 'term:pty:a', 'lan', 0, id: 'me'),
            ServiceSession(2, '10.0.0.5', 'files', 'lan', 0, id: 'phone1', side: true),
          ]));
      expect(f.showCard, isTrue);
      expect(prefs.firstRunPeerSeen, isFalse);
      expect(f.isDone(FirstRunStep.addDevice), isFalse);
    });

    test('a peer while the card is up: 接入过 is kept, step 1 stays ✓ after it leaves and after a restart', () {
      var f = make();
      feed(f, status: granted);
      expect(f.isDone(FirstRunStep.addDevice), isFalse);
      expect(feed(f, status: const ServiceStatus(id: 'me', screenRecording: true, accessibility: true, sessions: [_peer])),
          isTrue);
      expect(prefs.firstRunPeerSeen, isTrue);
      expect(f.isDone(FirstRunStep.addDevice), isTrue);
      expect(f.current, FirstRunStep.firstTerm);
      expect(writes, 1);
      feed(f, status: granted);
      expect(f.isDone(FirstRunStep.addDevice), isTrue);
      f = restart();
      feed(f, status: granted);
      expect(f.showCard, isTrue);
      expect(f.isDone(FirstRunStep.addDevice), isTrue);
    });

    test('restarted while connected, after 接入过: the card stays for step 2', () {
      prefs.firstRunPeerSeen = true;
      final f = restart();
      feed(f, status: const ServiceStatus(id: 'me', sessions: [_peer]));
      expect(f.showCard, isTrue);
      expect(prefs.firstRunDone, isFalse);
      expect(f.current, FirstRunStep.firstTerm);
    });

    test('the permissions are the last step: a device and a watched terminal first, then they wait for both ✓', () {
      final f = make();
      feed(f);
      feed(f, status: const ServiceStatus(id: 'me', sessions: [_peer]), terms: _watched());
      expect(f.isDone(FirstRunStep.addDevice), isTrue);
      expect(f.isDone(FirstRunStep.firstTerm), isTrue);
      expect(f.current, FirstRunStep.connectable);
      expect(f.finished, isNull);
      expect(prefs.firstRunDone, isFalse);
      feed(f,
          status: const ServiceStatus(id: 'me', screenRecording: true, sessions: [_peer]), terms: _watched());
      expect(f.current, FirstRunStep.connectable, reason: 'one of the two is not enough');
      feed(f,
          status: const ServiceStatus(id: 'me', screenRecording: true, accessibility: true, sessions: [_peer]),
          terms: _watched());
      expect(f.current, isNull);
      expect(f.finished, (devices: 1, terms: 1));
      expect(prefs.firstRunDone, isTrue);
    });

    test('permissions given before the card: step 3 shows ✓ from the start, step 1 is still the one on', () {
      final f = make();
      feed(f, status: granted);
      expect(f.isDone(FirstRunStep.connectable), isTrue);
      expect(f.current, FirstRunStep.addDevice);
    });

    test('without the two permissions (not macOS): two steps, 加上你的另一台设备 first', () {
      final f = make(permissions: false);
      feed(f);
      expect(f.steps, [FirstRunStep.addDevice, FirstRunStep.firstTerm]);
      expect(f.current, FirstRunStep.addDevice);
    });

    test('the order is one list: the permissions last (the owner, 2026-12-18); another order is one change', () {
      expect(firstRunOrder, [FirstRunStep.addDevice, FirstRunStep.firstTerm, FirstRunStep.connectable]);
      expect(firstRunSteps(permissions: true), firstRunOrder);
      expect(
          firstRunSteps(
              permissions: true,
              order: const [FirstRunStep.connectable, FirstRunStep.addDevice, FirstRunStep.firstTerm]),
          [FirstRunStep.connectable, FirstRunStep.addDevice, FirstRunStep.firstTerm]);
      expect(firstRunSteps(permissions: false), [FirstRunStep.addDevice, FirstRunStep.firstTerm]);
    });

    test('a terminal no one watches, or a dead one, or one on another computer, is not step 2', () {
      expect(watchedTerms(_watched(attached: 0)), isEmpty);
      expect(watchedTerms(null), isEmpty);
      expect(
          watchedTerms(termListFromJson({
            'terms': [
              {'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'attached': 1, 'dead': true},
              {'id': 'term:pty:b', 'name': 'b', 'command': 'zsh', 'attached': 1, 'host': 'other'},
            ],
          }, 'local')),
          isEmpty);
      expect(watchedTerms(_watched()), hasLength(1));
    });

    test('all done: done is saved, the counts are those of that moment, and a restart shows nothing', () {
      var f = make();
      feed(f, status: granted);
      const on = ServiceStatus(id: 'me', screenRecording: true, accessibility: true, sessions: [
        _peer,
        ServiceSession(3, '10.0.0.5', 'term:pty:b', 'lan', 0, id: 'phone1'),
      ]);
      feed(f, status: on, terms: _watched(attached: 0));
      expect(f.finished, isNull);
      expect(feed(f, status: on, terms: _watched()), isTrue);
      expect(prefs.firstRunDone, isTrue);
      expect(f.finished, (devices: 1, terms: 1));
      expect(f.showCard, isTrue);
      feed(f, status: granted);
      expect(f.finished, (devices: 1, terms: 1));
      expect(f.showCard, isTrue);
      f = restart();
      feed(f, status: granted);
      expect(f.showCard, isFalse);
    });

    test('hide: saved; a restart shows nothing', () {
      var f = make();
      feed(f);
      expect(f.showCard, isTrue);
      f.hide();
      expect(f.showCard, isFalse);
      expect(prefs.firstRunDone, isTrue);
      expect(writes, 1);
      f = restart();
      feed(f);
      expect(f.showCard, isFalse);
    });
  });

  group('MainState', () {
    late PlatformCaps was;
    late FakeTransport t;
    late FirstRunMon mon;
    MainState? state;
    Future<void> flush() => Future<void>.delayed(Duration.zero);

    setUp(() {
      was = caps;
      caps = PlatformCaps.forOs('macos');
      t = FakeTransport();
      mon = FirstRunMon();
    });
    tearDown(() {
      state?.dispose();
      state = null;
      caps = was;
    });

    Future<MainState> boot(WidgetTester tester, {UiPrefs? prefs}) async {
      final hub = HubClient(t);
      await tester.runAsync(flush);
      return state = MainState(
          hub: hub, data: DataDir(tmp.path), prefs: prefs ?? UiPrefs(), monitor: mon, localOs: DeviceOs.macos);
    }

    Future<void> hosts(WidgetTester tester, List<Map<String, Object?>> h) async {
      t.emit({'event': 'hosts', 'hosts': h});
      await tester.runAsync(flush);
      await tester.pump();
    }

    testWidgets('the card waits for both the hub and the service', (tester) async {
      final s = await boot(tester);
      expect(s.firstRunCard, isFalse);
      await hosts(tester, []);
      expect(s.firstRunCard, isFalse, reason: 'the service has not answered');
      var told = 0;
      s.addListener(() => told++);
      mon.setStatus(const ServiceStatus(id: 'me'));
      expect(s.firstRunCard, isTrue);
      expect(told, greaterThan(0));
      expect(s.firstRun.current, FirstRunStep.addDevice);
    });

    testWidgets('the service first, then the hub: the card comes with the hub', (tester) async {
      mon.setStatus(const ServiceStatus(id: 'me'));
      final s = await boot(tester);
      expect(s.firstRunCard, isFalse);
      await hosts(tester, []);
      expect(s.firstRunCard, isTrue);
    });

    testWidgets('an update on a Mac with a device: no card, and it is marked done', (tester) async {
      mon.setStatus(const ServiceStatus(id: 'me'));
      final s = await boot(tester);
      await hosts(tester, [
        {'id': 'm1', 'name': 'mini'},
      ]);
      expect(s.firstRunCard, isFalse);
      expect(s.prefs.firstRunDone, isTrue);
    });

    testWidgets('only sessions change (no load, no id change): step 1 still turns ✓', (tester) async {
      mon.setStatus(const ServiceStatus(id: 'me'));
      final s = await boot(tester);
      await hosts(tester, []);
      var told = 0;
      s.addListener(() => told++);
      mon.set([_peer]);
      expect(s.firstRun.isDone(FirstRunStep.addDevice), isTrue);
      expect(s.prefs.firstRunPeerSeen, isTrue);
      expect(told, greaterThan(0));
      expect(s.firstRunCard, isTrue);
    });

    testWidgets('a watched terminal comes with the terminal list only: step 2 still turns ✓', (tester) async {
      mon.setStatus(const ServiceStatus(id: 'me', screenRecording: true, accessibility: true));
      final s = await boot(tester);
      await hosts(tester, []);
      mon.set([_peer]);
      mon.setTerms(_watched());
      expect(s.firstRun.finished, (devices: 1, terms: 1));
      expect(s.firstRunCard, isTrue);
    });

    testWidgets('put away: the card goes and it is marked done', (tester) async {
      mon.setStatus(const ServiceStatus(id: 'me'));
      final s = await boot(tester);
      await hosts(tester, []);
      s.hideFirstRun();
      expect(s.firstRunCard, isFalse);
      expect(s.prefs.firstRunDone, isTrue);
    });

    testWidgets('not on a computer without a service (iOS): no card', (tester) async {
      caps = PlatformCaps.forOs('ios');
      mon.setStatus(const ServiceStatus(id: 'me'));
      final s = await boot(tester);
      await hosts(tester, []);
      expect(s.firstRunCard, isFalse);
    });
  });
}
