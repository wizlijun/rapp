import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/layout/layout_model.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/session_model.dart' show Standby;
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';

// Session overhaul step 4 (plan 2026-12-04-rapp-session-history): < > and ⌃⌘[ / ⌃⌘] walk the sessions viewed here,
// as a browser's back and forward; the top bar's list heads 最近 with the last few. Step 3: a project's members that
// are not open stand as dashed cards wherever its sessions are listed.
void main() {
  late FakeTransport t;
  late HubClient hub;
  late Directory tmp;
  late DataDir data;

  Future<void> pump() => Future<void>.delayed(Duration.zero);

  Map<String, dynamic> opened(int sid, String id, String app) =>
      {'event': 'opened', 'sid': sid, 'id': id, 'app': app, 'path': 'lan'};

  setUp(() async {
    tmp = Directory.systemTemp.createTempSync('session_history_test');
    data = DataDir(tmp.path);
    Directory(data.localDir).createSync(recursive: true);
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': '111', 'name': 'mini'},
        {'id': '222', 'name': 'gpu'},
      ],
    });
    await pump();
  });

  tearDown(() {
    if (tmp.existsSync()) tmp.deleteSync(recursive: true);
  });

  MainState make() {
    final st = MainState(hub: hub, data: data, prefs: UiPrefs());
    addTearDown(st.dispose);
    return st;
  }

  /// Opens 111/<app> for each of [apps] (sids 1, 2, …) through the hub, no embedding.
  Future<MainState> withOpen(List<String> apps) async {
    final st = make();
    for (final (i, a) in apps.indexed) {
      t.emit(opened(i + 1, '111', a));
    }
    await pump();
    return st;
  }

  group('history', () {
    test('back and forward walk the sessions in the order they were viewed', () async {
      final st = await withOpen(['a', 'b', 'c']);
      st.select('111/c');
      st.select('111/a');
      st.select('111/b');
      expect((st.canGoBack, st.canGoForward), (true, false));
      st.goBack();
      expect(st.currentKey, '111/a');
      st.goBack();
      expect(st.currentKey, '111/c');
      expect((st.canGoBack, st.canGoForward), (false, true));
      st.goBack(); // nothing further back: stays
      expect(st.currentKey, '111/c');
      st.goForward();
      expect(st.currentKey, '111/a');
      st.goForward();
      expect(st.currentKey, '111/b');
      expect(st.canGoForward, isFalse);
    });

    test('nothing viewed yet: neither way goes anywhere', () async {
      final st = make();
      expect((st.canGoBack, st.canGoForward), (false, false));
      st.goBack();
      st.goForward();
      expect(st.currentKey, isNull);
    });

    test('a session viewed again moves to the newest place; it is in the history once', () async {
      final st = await withOpen(['a', 'b', 'c']);
      st.select('111/a');
      st.select('111/b');
      st.select('111/c');
      st.select('111/a');
      st.goBack();
      expect(st.currentKey, '111/c');
      st.goBack();
      expect(st.currentKey, '111/b');
      expect(st.canGoBack, isFalse, reason: 'a was moved to the newest place');
    });

    test('selecting something new after going back drops the forward part', () async {
      final st = await withOpen(['a', 'b', 'c', 'd']);
      for (final k in ['a', 'b', 'c']) {
        st.select('111/$k');
      }
      st.goBack();
      expect(st.currentKey, '111/b');
      st.select('111/d');
      expect(st.canGoForward, isFalse);
      st.goBack();
      expect(st.currentKey, '111/b');
      st.goBack();
      expect(st.currentKey, '111/a');
      expect(st.canGoBack, isFalse);
    });

    test('keeps the last 50', () async {
      final apps = [for (var i = 0; i < 55; i++) 'x$i'];
      final st = await withOpen(apps);
      for (final a in apps) {
        st.select('111/$a');
      }
      var steps = 0;
      while (st.canGoBack) {
        st.goBack();
        steps++;
      }
      expect(steps, MainState.historyMax - 1);
      expect(st.currentKey, '111/x5');
    });

    test('a closed session is skipped both ways', () async {
      final st = await withOpen(['a', 'b', 'c']);
      for (final k in ['a', 'b', 'c']) {
        st.select('111/$k');
      }
      t.emit({'event': 'closed', 'sid': 2});
      await pump();
      st.goBack();
      expect(st.currentKey, '111/a');
      expect(st.canGoBack, isFalse);
      st.goForward();
      expect(st.currentKey, '111/c');
      // Only closed ones behind: nothing to go back to.
      t.emit({'event': 'closed', 'sid': 1});
      await pump();
      expect(st.canGoBack, isFalse);
    });

    test('going back to a session of another project takes the scope there', () async {
      final st = await withOpen(['a', 'b']);
      final p = st.createProject('P')!;
      final q = st.createProject('Q')!;
      st.addMember(p.id, const AppRef('111', 'a', 'a'));
      st.addMember(q.id, const AppRef('111', 'b', 'b'));
      st.switchProject(p.id);
      expect(st.currentKey, '111/a');
      st.switchProject(q.id);
      expect(st.currentKey, '111/b');
      st.goBack();
      expect((st.currentProject, st.currentKey), (p.id, '111/a'));
      st.goForward();
      expect((st.currentProject, st.currentKey), (q.id, '111/b'));
    });

    test('back into 自由区 from a project goes to 自由区', () async {
      final st = await withOpen(['a', 'b']);
      final p = st.createProject('P')!;
      st.addMember(p.id, const AppRef('111', 'a', 'a'));
      st.switchFreeZone();
      st.select('111/b');
      st.switchProject(p.id);
      expect(st.currentKey, '111/a');
      st.goBack();
      expect((st.freeZone, st.currentKey), (true, '111/b'));
    });

    test('in a layout: back to a session in a cell focuses it, one in no cell is peeked at; the layout stays', () async {
      final st = await withOpen(['a', 'b', 'c']);
      st.select('111/a');
      final id = st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/b');
      st.select('111/b');
      expect(st.focusCell, 2);
      st.select('111/c');
      expect(st.peekKey, '111/c');
      st.goBack();
      expect((st.focusCell, st.currentKey, st.peekKey), (2, '111/b', null));
      st.goBack();
      expect((st.focusCell, st.currentKey), (1, '111/a'));
      st.goForward();
      st.goForward();
      expect((st.currentKey, st.peekKey, st.loadedLayout?.id), ('111/c', '111/c', id));
    });

    test('a cell key moves the history too', () async {
      final st = await withOpen(['a', 'b']);
      st.select('111/a');
      st.newLayout(LayoutPreset.leftRight);
      st.placeInCell(2, '111/b');
      st.focusCellN(2);
      st.goBack();
      expect((st.focusCell, st.currentKey), (1, '111/a'));
    });

    test('最近: the last viewed first, not the current one, open ones only, at most 5', () async {
      final apps = ['a', 'b', 'c', 'd', 'e', 'f', 'g'];
      final st = await withOpen(apps);
      for (final a in apps) {
        st.select('111/$a');
      }
      expect(st.recentKeys, ['111/f', '111/e', '111/d', '111/c', '111/b']);
      t.emit({'event': 'closed', 'sid': 5}); // e
      await pump();
      expect(st.recentKeys, ['111/f', '111/d', '111/c', '111/b', '111/a']);
      // Going back counts as viewing.
      st.goBack();
      expect(st.currentKey, '111/f');
      expect(st.recentKeys.first, '111/g');
    });
  });

  group('project members', () {
    test('a member not open here stands as a dashed 打开 card in its project only', () async {
      final st = await withOpen(['a']);
      final p = st.createProject('P')!;
      st.addMember(p.id, const AppRef('111', 'a', 'a'));
      st.addMember(p.id, const AppRef('222', 'com.x', 'X'));
      expect(st.memberEntries, isEmpty, reason: '全部 lists no members');
      st.switchProject(p.id);
      final m = st.memberEntries.single;
      expect((m.key, m.standby, m.lamp, m.title), ('222/com.x', Standby.open, Lamp.notOpened, 'X'));
      expect(st.wallEntries.map((e) => e.key), containsAll(['111/a', '222/com.x']));
      // The side panel's groups and the top bar list have it too.
      expect([for (final g in st.groups) for (final e in g.entries) e.key], contains('222/com.x'));
    });

    test('a terminal member: 打开 while it runs, no card once gone (SF-261218-04); waits for the list; a desktop is not a member card',
        () async {
      final st = make();
      final p = st.createProject('P')!;
      st.addMember(p.id, const AppRef('111', 'term:pty:t1', 't1'));
      st.addMember(p.id, const AppRef('111', 'term:pty:t2', 't2'));
      st.addMember(p.id, const AppRef('111', 'desktop:', '桌面'));
      st.switchProject(p.id);
      expect(st.memberEntries, isEmpty, reason: 'the terminal list has not come');
      hub.termLists['111'] = const TermList('111', terms: [
        TermRow('term:pty:t1', 't1', 'zsh', null, 1, 0, 0, false, false),
      ]);
      final byKey = {for (final e in st.memberEntries) e.key: e.standby};
      expect(byKey, {'111/term:pty:t1': Standby.open});
      // The gone one is the column's 「已结束 1 个」.
      expect(st.endedMembers('111').map((e) => e.key), ['111/term:pty:t2']);
      // The overview lists the running one once.
      expect(st.wallEntries.where((e) => e.key == '111/term:pty:t1'), hasLength(1));
    });

    test('a member of an offline device stands on it; one of a device no longer added does not', () async {
      final st = make();
      final p = st.createProject('P')!;
      st.addMember(p.id, const AppRef('222', 'com.x', 'X'));
      st.addMember(p.id, const AppRef('999', 'com.y', 'Y'));
      st.probes['222'] = DeviceProbe(Lamp.offline, '离线');
      st.switchProject(p.id);
      expect(st.deviceOffline('222'), isTrue);
      expect(st.memberEntries.map((e) => e.key), ['222/com.x']);
    });

    test('自由区 lists the members kept in 自由区 too', () async {
      final st = make();
      final p = st.createProject('P')!;
      st.addMember(p.id, const AppRef('111', 'com.x', 'X'));
      st.addMember(p.id, const AppRef('111', 'com.y', 'Y'));
      st.setSessionFreeZone('111/com.y', true);
      st.switchFreeZone();
      expect(st.memberEntries.map((e) => e.key), ['111/com.y']);
    });
  });
}
