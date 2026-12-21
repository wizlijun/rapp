// A document that is followed (live documents spec §6.1): the hub's 'doc' events go to the one who follows it, and to nobody
// else; and who may follow one.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/open_file.dart';
import 'package:rapp/term/term_select.dart' show FileTarget;
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/view/show_copy.dart';

import 'fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  List<Map<String, dynamic>> asked() => [for (final m in t.sent) if (m['cmd'] == 'doc_watch') m];

  setUp(() {
    t = FakeTransport();
    hub = HubClient(t);
  });

  Stream<Map<String, dynamic>> watch(String tag) => hub.watchDoc(tag, device: '111', addr: 'rapp://111/t/w/a.md');

  test('following one asks the hub, once it is listened to; leaving it says so', () async {
    final events = watch('r1');
    expect(asked(), isEmpty);
    final sub = events.listen((_) {});
    expect(asked(), [{'cmd': 'doc_watch', 'tag': 'r1', 'on': true, 'id': '111', 'addr': 'rapp://111/t/w/a.md'}]);
    await sub.cancel();
    expect(asked().last, {'cmd': 'doc_watch', 'tag': 'r1', 'on': false});
  });

  test('each hears its own tag, and no listener of the hub is told', () async {
    final one = <Object?>[], two = <Object?>[];
    var told = 0;
    watch('r1').listen((m) => one.add(m['state']));
    final sub = watch('r2').listen((m) => two.add(m['state']));
    hub.addListener(() => told++);
    t.emit({'event': 'doc', 'tag': 'r1', 'state': 'catching'});
    t.emit({'event': 'doc', 'tag': 'r2', 'state': 'late'});
    t.emit({'event': 'doc', 'tag': 'r3', 'state': 'live'});
    await pumpEventQueue();
    expect(one, ['catching']);
    expect(two, ['late']);
    expect(told, 0);
    await sub.cancel();
    t.emit({'event': 'doc', 'tag': 'r2', 'state': 'live'});
    await pumpEventQueue();
    expect(two, ['late'], reason: 'it is left');
  });

  test('a refresh is the same tag again, with a fetch', () async {
    watch('r1').listen((_) {});
    hub.refreshDoc('r1', device: '111', addr: 'rapp://111/t/w/a.md');
    expect(asked().last, {'cmd': 'doc_watch', 'tag': 'r1', 'on': true, 'id': '111', 'addr': 'rapp://111/t/w/a.md', 'fetch': true});
    expect(asked().where((m) => m['on'] == false), isEmpty);
  });

  test('a hub that is started again is asked again', () async {
    final seen = <Object?>[];
    watch('r1').listen((m) => seen.add(m['state']));
    final next = FakeTransport();
    await hub.restart(() => next);
    await pumpEventQueue();
    expect(seen, ['catching'], reason: 'what it last said may not hold any more');
    expect(next.sent.where((m) => m['cmd'] == 'doc_watch').single['tag'], 'r1');
    next.emit({'event': 'doc', 'tag': 'r1', 'state': 'live'});
    await pumpEventQueue();
    expect(seen, ['catching', 'live']);
  });

  test('a hub that does not start again leaves nobody waiting', () async {
    final seen = <Object?>[];
    watch('r1').listen((m) => seen.add(m['state']));
    await expectLater(hub.restart(() => throw StateError('no')), throwsStateError);
    await pumpEventQueue();
    expect(seen, ['catching', 'late']);
  });

  test('a hub that is gone leaves nobody with "live"', () async {
    final seen = <Object?>[];
    watch('r1').listen((m) => seen.add(m['state']));
    await t.die();
    await pumpEventQueue();
    expect(seen, ['late']);
  });

  test('whether following is on there is what the device\'s list says', () async {
    final live = HubLive(hub, 'm1', 'rapp://m1/t/w/a.md');
    expect(live.on, isFalse, reason: 'not known');
    Future<void> list(bool on) async {
      t.emit({'event': 'components', 'id': 'm1', 'components': [{'id': 'load', 'on': true}, {'id': 'docs', 'on': on}]});
      await pumpEventQueue();
    }

    await list(true);
    expect(live.on, isTrue);
    await list(false);
    expect(live.on, isFalse);
  });

  group('the files of a session', () {
    final savedCaps = caps;
    late Directory tmp;
    setUp(() => tmp = Directory.systemTemp.createTempSync('hubdoc'));
    tearDown(() {
      caps = savedCaps;
      tmp.deleteSync(recursive: true);
    });

    MainState state() => MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), port: FakeSessionPort(), files: HubFiles(hub));

    test('are followed on a phone or tablet, by what they are got by', () async {
      caps = PlatformCaps.forOs('ios');
      File('${tmp.path}/a.md').writeAsStringSync('# a');
      final s = state();
      addTearDown(s.dispose);
      t.onSend = (m) {
        if (m['cmd'] == 'res_get') t.emit({'event': 'res_get', 'id': 'm1', 'path': '${tmp.path}/a.md', 'req': m['req']});
      };
      ViewFile? shown;
      const f = TermFile(addr: 'rapp://m1/t/w/a.md', path: '/w/a.md', size: 3);
      await s.fileOpenerFor('m1', 'term:pty:a')!.open(FileTarget(f, 'a.md'),
          confirm: (_, {required there}) async => BigFile.cancel,
          view: (v) async {
            shown = v;
            return true;
          });
      final live = shown!.live!;
      expect(asked(), isEmpty, reason: 'only a page that shows it follows it');
      final sub = live.open().listen((_) {});
      final first = asked().single;
      expect((first['on'], first['id'], first['addr']), (true, 'm1', 'rapp://m1/t/w/a.md'));
      live.refresh();
      expect((asked().last['tag'], asked().last['fetch']), (first['tag'], true));
      await sub.cancel();
      expect(asked().last, {'cmd': 'doc_watch', 'tag': first['tag'], 'on': false});
    });

    test('are not on a computer', () {
      caps = PlatformCaps.forOs('macos');
      final s = state();
      addTearDown(s.dispose);
      expect(s.fileOpenerFor('m1', 'term:pty:a')!.liveOf, isNull);
    });
  });
}
