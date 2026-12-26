// What MainState gives the push (push spec §7, §9): the muted sessions by device, a tapped push gone to its 需要你 row,
// and the hub kept watching in the background while Android's 后台提醒 is on.
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/push/push_targets.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';

void main() {
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  late MainState st;

  Future<void> pump() => Future<void>.delayed(Duration.zero);

  Future<void> boot() async {
    tmp = Directory.systemTemp.createTempSync('push_state');
    addTearDown(() => tmp.deleteSync(recursive: true));
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
      ],
    });
    await pump();
    File('${tmp.path}/local/service.json')
      ..createSync(recursive: true)
      ..writeAsStringSync('{"id":"M1"}');
    st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs());
    addTearDown(st.dispose);
  }

  void blocked(List<String> ids) {
    hub.termLists['111'] = TermList('111', terms: [
      for (final id in ids)
        TermRow(id, 'build', 'claude', null, 1, 0, 0, false, false, ps: const TermPs('blocked', kind: 'permission', seq: 1)),
    ]);
  }

  NeedItem row(String id) => st.needs.singleWhere((n) => n.kind == NeedKind.terminal && n.target == id);

  test('muted and ignored sessions, by device', () {
    expect(pushMutedOf(['term\n111\nt-2', 'dev\n111', 'load\n111\ncpu'], [(device: '222', term: 't-1'), (device: '111', term: 't-1')]), {
      '111': ['t-1', 't-2'],
      '222': ['t-1'],
    });
  });

  test('MainState: what was muted or ignored in 需要你 is left out of the push', () async {
    await boot();
    blocked(['term:pty:1', 'term:pty:2', 'term:pty:3']);
    expect(st.pushMuted(), isEmpty);
    st.muteNeed(row('term:pty:1'));
    st.ignoreNeed(row('term:pty:2'));
    expect(st.pushMuted(), {
      '111': ['term:pty:1', 'term:pty:2'],
    });
  });

  test('a tapped push goes to its row, also one that comes in a moment later; none: false', () async {
    await boot();
    final f = st.goToPushed('111', 'term:pty:1');
    await pump();
    blocked(['term:pty:1']);
    st.notifyListeners();
    expect(await f, isTrue);
    await pump();
    expect(t.sent.any((m) => '$m'.contains('term:pty:1')), isTrue, reason: '${t.sent}');
    expect(await st.goToPushed('111', 'term:pty:9', wait: const Duration(milliseconds: 20)), isFalse);
  });

  test('in the background the hub is paused, unless it is to keep watching', () async {
    await boot();
    await st.enterBackground();
    expect(t.sent.where((m) => m['cmd'] == 'presence' && m['paused'] == true), hasLength(1));
    await st.enterForeground();
    st.keepWatching = () => true;
    t.sent.clear();
    await st.enterBackground();
    expect(t.sent.where((m) => m['cmd'] == 'presence' && m['paused'] == true), isEmpty);
  });
}
