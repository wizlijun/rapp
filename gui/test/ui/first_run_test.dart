import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/first_run.dart';
import 'package:rapp/ui/prefs.dart';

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
      expect(f.steps, [FirstRunStep.connectable, FirstRunStep.addDevice, FirstRunStep.firstTerm]);
      expect(f.current, FirstRunStep.connectable);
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

    test('a peer while the card is up: 接入过 is kept, step 2 stays ✓ after it leaves and after a restart', () {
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

    test('restarted while connected, after 接入过: the card stays for step 3', () {
      prefs.firstRunPeerSeen = true;
      final f = restart();
      feed(f, status: const ServiceStatus(id: 'me', sessions: [_peer]));
      expect(f.showCard, isTrue);
      expect(prefs.firstRunDone, isFalse);
      expect(f.current, FirstRunStep.connectable);
    });

    test('without the two permissions (not macOS): two steps, 加上你的另一台设备 first', () {
      final f = make(permissions: false);
      feed(f);
      expect(f.steps, [FirstRunStep.addDevice, FirstRunStep.firstTerm]);
      expect(f.current, FirstRunStep.addDevice);
    });

    test('the order is one list: put the permissions last and step 1 goes last', () {
      expect(
          firstRunSteps(
              permissions: true,
              order: const [FirstRunStep.addDevice, FirstRunStep.firstTerm, FirstRunStep.connectable]),
          [FirstRunStep.addDevice, FirstRunStep.firstTerm, FirstRunStep.connectable]);
      expect(firstRunSteps(permissions: true), firstRunOrder);
      expect(firstRunOrder.first, FirstRunStep.connectable);
    });

    test('a terminal no one watches, or a dead one, or one on another computer, is not step 3', () {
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
}
