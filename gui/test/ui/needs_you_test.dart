import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/model_tier.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/tokens.dart';
import 'package:rapp/ui/controls.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/host_profile_model.dart';
import 'package:rapp/ui/host_onboard.dart';
import 'package:rapp/ui/host_settings_page.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/workspace_store.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/char_table/entry.dart' show deskRtKnightsOpen;
import 'package:rapp/roundtable/knights_window.dart';
import 'package:rapp/roundtable/roundtable_page.dart';

import '../canvas/fake_canvas.dart';
import '../fakes.dart';
import 'helpers.dart';
import 'host_settings_page_test.dart' show FakeComps, FakeLink;

const gb = 1000000000;

/// A load line for [id]: one disk `/` (with terminal a) and one `/Volumes/x` (with terminal b).
/// [top]: the device says it can list its processes.
Map<String, dynamic> loadEv(String id, List<(String, String, String)> warnings,
        {int headroom = 50, double cpu = 10, bool top = false}) => {
      'event': 'load', 'id': id, 'at': 1764100000, 'headroom': headroom, 'tightest': 'cpu', 'term': true,
      if (top) 'top': true,
      'items': {'cpu': {'pct': cpu}},
      'disks': [
        {
          'mount': '/', 'total': 100 * gb, 'avail': 6 * gb, 'level': 'warn',
          'paths': [
            {'kind': 'home', 'path': '/Users/x'},
            {'kind': 'term', 'path': '/Users/x/git/rapp', 'term': 'term:pty:a'},
          ],
        },
        {
          'mount': '/Volumes/x', 'total': 100 * gb, 'avail': 60 * gb, 'level': 'normal',
          'paths': [{'kind': 'term', 'path': '/Volumes/x/w', 'term': 'term:pty:b'}],
        },
      ],
      'warnings': [for (final (item, level, text) in warnings) {'item': item, 'level': level, 'text': text}],
      'history': [],
    };

void main() {
  late Directory tmp;
  late FakeTransport t;
  late HubClient hub;
  late MainState s;
  var now = DateTime(2026, 11, 26, 12);

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  Future<void> emit(WidgetTester tester, Map<String, dynamic> m) async {
    t.emit(m);
    await tester.runAsync(flush);
    await tester.pump();
  }

  /// [os]: what each device says it is, by id.
  Future<void> setUpState(WidgetTester tester, {Map<String, String> os = const {}}) async {
    // A row with its buttons is tall: room for the popover below the anchor.
    tester.view.physicalSize = const Size(1000, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    tmp = Directory.systemTemp.createTempSync('needs_you_test');
    addTearDown(() => tmp.deleteSync(recursive: true));
    t = FakeTransport();
    hub = HubClient(t);
    t.emit({
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini', 'os': ?os['m1']},
        {'id': 'm2', 'name': 'box', 'os': ?os['m2']},
        {'id': 'm3', 'name': 'pi', 'os': ?os['m3']},
      ],
    });
    await tester.runAsync(flush);
    now = DateTime(2026, 11, 26, 12);
    s = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), clock: () => now);
    addTearDown(s.dispose);
    // Every request is answered at once, so no hub wait is left running.
    t.onSend = (m) {
      if (m['req'] is int) t.emit({'event': 'error', 'req': m['req'], 'error': 'test: ${m['cmd']}'});
    };
    await tester.pumpWidget(wrap(SizedBox(
      width: 1000,
      height: 1400,
      // As in the top bar: the button is a bar high.
      child: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
    )));
  }

  /// Lets every load go stale, so its stale timer has run before the test ends.
  Future<void> staleLoads(WidgetTester tester) async {
    now = now.add(loadStaleAfter + const Duration(seconds: 1));
    await tester.pump(loadStaleAfter + const Duration(seconds: 1));
  }

  Future<void> openNeeds(WidgetTester tester) async {
    s.toggleCorner(Corner.needs);
    await tester.pump();
  }

  Finder inRow(String target, Finder f) => find.descendant(of: find.byKey(Key('need-row-$target')), matching: f);

  testWidgets('a tier reminder (model tier spec §6) only says so: no button; ✕ puts it aside', (tester) async {
    final saved = ModelTable.current;
    ModelTable.current = ModelTable.parse(File('assets/model_tiers.json').readAsStringSync());
    addTearDown(() => ModelTable.current = saved);
    await setUpState(tester);
    final p = s.createProject('发版')!;
    p.members.add(Member(const AppRef('m1', 'term:pty:1', 'build')));
    s.setProjectMinTier(p.id, Tier.strong);
    hub.termLists['m1'] = TermList('m1', terms: [
      const TermRow('term:pty:1', 'build', 'claude', null, 1, 0, 0, false, false,
          ai: AiRun(prog: 'claude', model: 'claude-sonnet-5-5', effort: 'high')),
    ]);
    await openNeeds(tester);
    expect(inRow('term:pty:1', find.text('「build」在用 So·H（中档），项目「发版」要求至少强档')), findsOneWidget);
    expect(inRow('term:pty:1', find.byType(RappButton)), findsNothing);
    await tester.tap(find.byKey(const Key('need-ignore-term:pty:1')));
    await tester.pump();
    expect(s.needs.where((n) => n.kind == NeedKind.modelTier), isEmpty);
  });

  testWidgets('an AI CLI not started for want of a model: the row says why, with 打开', (tester) async {
    await setUpState(tester);
    hub.termLists['m1'] = TermList('m1', terms: [
      const TermRow('term:pty:2', 'deploy', 'zsh', null, 1, 0, 0, false, false, need: '这台电脑的 codex 用不了默认模型 GPT-6.2 Sol（套餐或版本不支持）。写明模型再开，比如：codex -m gpt-6-luna'),
    ]);
    await openNeeds(tester);
    expect(inRow('term:pty:2', find.textContaining('deploy @ mini：这台电脑的 codex 用不了默认模型')), findsOneWidget);
    expect(find.byKey(const Key('need-open-term:pty:2')), findsOneWidget);
    expect(find.byKey(const Key('need-ignore-term:pty:2')), findsOneWidget);
  });

  testWidgets('a load row only says so: no button, whatever the item and however free another device is', (tester) async {
    await setUpState(tester);
    await emit(tester, {
      'event': 'terms', 'id': 'm1',
      'terms': [
        {'id': 'term:pty:a', 'name': 'a', 'command': 'zsh', 'activity': 1},
      ],
      'hosts': [],
    });
    await emit(tester, loadEv('m2', [], headroom: 80));
    const items = ['cpu', 'gpu', 'mem', 'heat', 'disk:/', 'inode:/', 'battery'];
    await emit(tester, loadEv('m1', [for (final i in items) (i, 'danger', '$i 不够了')], headroom: 5, cpu: 99, top: true));
    await openNeeds(tester);
    for (final i in items) {
      expect(inRow('m1\n$i', find.text('mini $i 不够了')), findsOneWidget);
      expect(inRow('m1\n$i', find.byType(RappButton)), findsNothing, reason: i);
      expect(inRow('m1\n$i', find.byKey(Key('need-ignore-m1\n$i'))), findsOneWidget);
    }
    expect(find.textContaining('box'), findsNothing);
    await staleLoads(tester);
  });

  testWidgets('找原因 on a Mac\'s CPU, memory and disk rows only; it opens 资源诊断 through the hub (SF-261211-01)', (tester) async {
    await setUpState(tester, os: {'m1': 'macos', 'm2': 'linux'});
    const items = ['cpu', 'gpu', 'mem', 'heat', 'disk:/', 'inode:/', 'battery'];
    for (final id in ['m1', 'm2', 'm3']) {
      await emit(tester, loadEv(id, [for (final i in items) (i, 'danger', '$i 不够了')], headroom: 5, cpu: 99));
    }
    await openNeeds(tester);
    for (final i in items) {
      final yes = i == 'cpu' || i == 'mem' || i == 'disk:/';
      expect(find.byKey(Key('need-diag-m1\n$i')), yes ? findsOneWidget : findsNothing, reason: i);
      expect(inRow('m1\n$i', find.text('找原因')), yes ? findsOneWidget : findsNothing, reason: i);
      // Not a Mac, or not known to be one: none.
      expect(find.byKey(Key('need-diag-m2\n$i')), findsNothing, reason: i);
      expect(find.byKey(Key('need-diag-m3\n$i')), findsNothing, reason: i);
    }
    expect(s.canDiagnose('m1'), isTrue);
    expect(s.canDiagnose('m2'), isFalse);

    await tester.ensureVisible(find.byKey(const Key('need-diag-m1\ncpu')));
    await tester.pump();
    await tester.tap(find.byKey(const Key('need-diag-m1\ncpu')));
    await tester.runAsync(flush);
    for (var i = 0; i < 4; i++) {
      await tester.pump();
    }
    expect(s.corner, isNull);
    expect(find.text('资源诊断 · mini'), findsOneWidget);
    // A phone or tablet asks its hub (a computer its service, which this test has none of).
    if (!caps.hasService) {
      expect([for (final m in t.sent) if (m['cmd'] == 'diag') (m['id'], m['act'])].first, ('m1', 'show'));
    }
    // Refused here (no service, or the hub refuses everything): said in words.
    expect(find.byKey(const Key('diag-error')), findsOneWidget);
    await tester.tap(find.byKey(const Key('diag-close')));
    await tester.pump();
    await staleLoads(tester);
  });

  testWidgets('stale_load_row_goes: no line for more than 20 s takes the row away, with no event', (tester) async {
    await setUpState(tester);
    await emit(tester, loadEv('m1', [('mem', 'warn', '内存只剩 8%')]));
    await openNeeds(tester);
    expect(find.text('mini 内存只剩 8%'), findsOneWidget);
    now = now.add(const Duration(seconds: 21));
    await tester.pump(const Duration(seconds: 21));
    expect(find.text('mini 内存只剩 8%'), findsNothing);
    expect(s.needCount, 0);
  });

  testWidgets('load_error_row_goes: a stream error takes the row away', (tester) async {
    await setUpState(tester);
    await emit(tester, loadEv('m1', [('mem', 'warn', '内存只剩 8%')]));
    await openNeeds(tester);
    expect(find.text('mini 内存只剩 8%'), findsOneWidget);
    await emit(tester, {'event': 'load', 'id': 'm1', 'error': 'connection lost'});
    expect(find.text('mini 内存只剩 8%'), findsNothing);
    await staleLoads(tester);
  });

  testWidgets('✕ on a load row puts it in 已忽略 for good, where it can be restored', (tester) async {
    await setUpState(tester);
    await emit(tester, loadEv('m1', [('battery', 'warn', '电池只剩 18%')]));
    await openNeeds(tester);
    expect(find.text('mini 电池只剩 18%'), findsOneWidget);
    expect(inRow('m1\nbattery', find.byType(TextButton)).evaluate().length +
        inRow('m1\nbattery', find.byType(OutlinedButton)).evaluate().length +
        inRow('m1\nbattery', find.byType(FilledButton)).evaluate().length, 0);
    expect(find.text('已忽略 0'), findsNothing);
    await tester.tap(find.byKey(const Key('need-ignore-m1\nbattery')));
    await tester.pump();
    expect(find.byKey(const Key('need-row-m1\nbattery')), findsNothing);
    expect(s.needCount, 0);
    // Folded: the row is not shown until 已忽略 opens.
    expect(find.text('已忽略 1'), findsOneWidget);
    expect(find.byKey(const Key('need-quiet-m1\nbattery')), findsNothing);
    await tester.tap(find.byKey(const Key('needs-quiet-fold')));
    await tester.pump();
    expect(find.text('mini 电池只剩 18%'), findsOneWidget);
    expect(find.byKey(const Key('need-mute-m1\nbattery')), findsNothing);
    expect(find.byKey(const Key('need-muted-m1\nbattery')), findsOneWidget);
    await tester.tap(find.byKey(const Key('need-restore-m1\nbattery')));
    await tester.pump();
    expect(s.needCount, 1);
    expect(find.byKey(const Key('need-row-m1\nbattery')), findsOneWidget);
    expect(find.text('已忽略 1'), findsNothing);
    await staleLoads(tester);
  });

  testWidgets('grey_need_row_is_muted_counted_and_inert', (tester) async {
    await setUpState(tester);
    final dir = Directory.systemTemp.createTempSync('needs_grey');
    addTearDown(() => dir.deleteSync(recursive: true));
    final sync = FakeStateSync(dir.path)..ids['F'] = 'm1';
    final st = MainState(hub: hub, data: DataDir(tmp.path), prefs: UiPrefs(), stateSync: sync, clock: () => now);
    addTearDown(st.dispose);
    t.emit({'event': 'presence', 'id': 'm1', 'online': true});
    await tester.runAsync(flush);
    t.emit({'event': 'presence', 'id': 'm1', 'online': false});
    await tester.runAsync(flush);
    sync
      ..status = StateStatus.connected
      ..needs = [
        {'fp': 'F', 'id': 'm1', 'session': 't1', 'kind': 'permission', 'since': 5},
      ]
      ..push();
    await tester.pumpWidget(wrap(SizedBox(
      width: 1000,
      height: 1400,
      child: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: st))),
    )));
    st.toggleCorner(Corner.needs);
    await tester.pump();
    final text = st.needs.firstWhere((n) => n.greyWord != null).text;
    expect(find.text('$text · 设备离线'), findsOneWidget);
    expect(tester.widget<Text>(find.text('$text · 设备离线')).style!.color, RappTokens.of(tester.element(find.text('$text · 设备离线'))).muted);
    expect(find.text('打开'), findsNothing);
    // Read out as the other rows are, with the word for why it is grey; not a button.
    final handle = tester.ensureSemantics();
    expect(find.bySemanticsLabel('$text，设备离线'), findsOneWidget);
    expect(tester.getSemantics(find.bySemanticsLabel('$text，设备离线')).flagsCollection.isButton, isFalse);
    handle.dispose();
    expect(tester.widget<Text>(find.byKey(const Key('needs-count'))).data, '${st.needs.length}');
    await tester.tap(find.text('$text · 设备离线'));
    await tester.pump();
    expect(st.currentKey, isNull);
    expect(st.corner, Corner.needs);
  });

  group('scope', () {
    late Project a, b;

    Map<String, dynamic> termsEv(List<(String, bool)> ts) => {
          'event': 'terms', 'id': 'm1', 'hosts': [],
          'terms': [
            for (final (id, blocked) in ts)
              {'id': 'term:pty:$id', 'name': id, 'command': 'zsh', 'activity': 1, if (blocked) 'ps': {'state': 'blocked', 'seq': 3}},
          ],
        };

    // t2 (B only) and claude (A and B) wait; t1 is calm in A.
    Future<void> setUpScoped(WidgetTester tester) async {
      await setUpState(tester);
      await emit(tester, termsEv([('t1', false), ('t2', true), ('claude', true)]));
      a = s.createProject('A')!;
      b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('m1', 'term:pty:t1', 't1'));
      s.addMember(b.id, const AppRef('m1', 'term:pty:t2', 't2'));
      s.addMember(a.id, const AppRef('m1', 'term:pty:claude', 'claude'));
      s.addMember(b.id, const AppRef('m1', 'term:pty:claude', 'claude'));
      // Device m2 goes offline: a physical need, no scope hides it.
      t.emit({'event': 'presence', 'id': 'm2', 'online': true});
      await tester.runAsync(flush);
      t.emit({'event': 'presence', 'id': 'm2', 'online': false});
      await tester.runAsync(flush);
      await tester.pump();
    }

    late WidgetTester tester;
    String count() => tester.widget<Text>(find.byKey(const Key('needs-count'))).data!;

    testWidgets('only the scope is counted; the rest folds into 其他', (tt) async {
      tester = tt;
      await setUpScoped(tt);
      s.switchProject(a.id);
      await tt.pump();
      // claude + the offline device m2.
      expect(count(), '2');
      await openNeeds(tt);
      expect(find.textContaining('claude @ mini'), findsOneWidget);
      expect(find.textContaining('t2 @ mini'), findsNothing);
      expect(find.byKey(const Key('other-fold-needs')), findsOneWidget);
      expect(find.text('其他 1'), findsOneWidget);
      expect(find.byKey(const Key('other-fold-needs-dot')), findsOneWidget);
      await tt.tap(find.byKey(const Key('other-fold-needs')));
      await tt.pump();
      expect(find.textContaining('t2 @ mini'), findsOneWidget);
      // A switch folds it again.
      s.switchProject(b.id);
      await tt.pump();
      expect(count(), '3');
      expect(find.byKey(const Key('other-fold-needs')), findsNothing);
    });

    testWidgets('devices show in every scope, never under 其他', (tt) async {
      tester = tt;
      await setUpScoped(tt);
      await openNeeds(tt);
      for (final go in [() => s.switchProject(a.id), () => s.switchProject(b.id), s.switchFreeZone, s.leaveProject]) {
        go();
        await tt.pump();
        expect(find.byKey(const Key('need-row-m2')), findsOneWidget);
      }
    });

    testWidgets('on a phone a scope with nothing waiting shows no button; 全部 always does', (tt) async {
      tester = tt;
      await setUpState(tt);
      s.setPhone(form: true);
      await emit(tt, termsEv([('t1', false), ('t2', true)]));
      a = s.createProject('A')!;
      b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('m1', 'term:pty:t1', 't1'));
      s.addMember(b.id, const AppRef('m1', 'term:pty:t2', 't2'));
      expect(find.byKey(const Key('needs-you')), findsOneWidget);
      s.switchProject(a.id);
      await tt.pump();
      expect(find.byKey(const Key('needs-you')), findsNothing);
      s.switchProject(b.id);
      await tt.pump();
      expect(count(), '1');
      s.leaveProject();
      await tt.pump();
      expect(count(), '1');
      // Nothing waits at all: 全部 still has the calm button.
      await emit(tt, termsEv([('t1', false), ('t2', false)]));
      expect(find.byKey(const Key('needs-you')), findsOneWidget);
      expect(find.byKey(const Key('needs-count')), findsNothing);
    });

    testWidgets('on a phone a popover left open does not come back with the scope', (tt) async {
      tester = tt;
      await setUpState(tt);
      s.setPhone(form: true);
      await emit(tt, termsEv([('t1', false), ('t2', true)]));
      a = s.createProject('A')!;
      b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('m1', 'term:pty:t1', 't1'));
      s.addMember(b.id, const AppRef('m1', 'term:pty:t2', 't2'));
      s.switchProject(b.id);
      await tt.pump();
      await openNeeds(tt);
      expect(s.corner, Corner.needs);
      s.switchProject(a.id);
      await tt.pump();
      expect(find.byKey(const Key('needs-you')), findsNothing);
      expect(s.corner, isNull);
      s.switchProject(b.id);
      await tt.pump();
      expect(s.corner, isNull);
      expect(find.byKey(const Key('need-row-term:pty:t2')), findsNothing);
    });

    testWidgets('on a phone the last need of the scope resolving closes the popover; the next does not reopen it', (tt) async {
      tester = tt;
      await setUpState(tt);
      s.setPhone(form: true);
      await emit(tt, termsEv([('t1', false), ('t2', true)]));
      a = s.createProject('A')!;
      b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('m1', 'term:pty:t1', 't1'));
      s.addMember(b.id, const AppRef('m1', 'term:pty:t2', 't2'));
      s.switchProject(b.id);
      await tt.pump();
      await openNeeds(tt);
      expect(s.corner, Corner.needs);
      await emit(tt, termsEv([('t1', false), ('t2', false)]));
      expect(find.byKey(const Key('needs-you')), findsNothing);
      expect(s.corner, isNull);
      expect(s.currentProject, b.id);
      await emit(tt, termsEv([('t1', false), ('t2', true)]));
      expect(count(), '1');
      expect(s.corner, isNull);
      expect(find.byKey(const Key('need-row-term:pty:t2')), findsNothing);
    });

    testWidgets('the fold is collapsed again after a scope switch', (tt) async {
      tester = tt;
      await setUpScoped(tt);
      s.switchProject(a.id);
      await tt.pump();
      await openNeeds(tt);
      await tt.tap(find.byKey(const Key('other-fold-needs')));
      await tt.pump();
      expect(find.textContaining('t2 @ mini'), findsOneWidget);
      s.leaveProject();
      s.switchProject(a.id);
      await tt.pump();
      expect(find.byKey(const Key('other-fold-needs')), findsOneWidget);
      expect(find.textContaining('t2 @ mini'), findsNothing);
    });

    // rt-entry (12-25): on a computer 「圆桌 ›」 lives in this list, so the button never hides.
    testWidgets('on a computer the button stays in a scope with nothing waiting; the list says so under 圆桌', (tt) async {
      tester = tt;
      await setUpState(tt);
      await emit(tt, termsEv([('t1', false), ('t2', true)]));
      a = s.createProject('A')!;
      b = s.createProject('B')!;
      s.addMember(a.id, const AppRef('m1', 'term:pty:t1', 't1'));
      s.addMember(b.id, const AppRef('m1', 'term:pty:t2', 't2'));
      s.switchProject(a.id);
      await tt.pump();
      expect(find.byKey(const Key('needs-you')), findsOneWidget);
      expect(find.byKey(const Key('needs-count')), findsNothing);
      s.switchFreeZone();
      await tt.pump();
      expect(find.byKey(const Key('needs-you')), findsOneWidget);
      await tt.tap(find.byKey(const Key('needs-you')));
      await tt.pump();
      expect(s.corner, Corner.needs);
      expect(find.byKey(const Key('needs-roundtable')), findsOneWidget);
      expect(find.text('没有需要你处理的事'), findsOneWidget);
      expect(tt.getTopLeft(find.byKey(const Key('needs-roundtable'))).dy,
          lessThan(tt.getTopLeft(find.text('没有需要你处理的事')).dy));
    });

    testWidgets('on a computer the list stays open when the scope\'s last need resolves', (tt) async {
      tester = tt;
      await setUpState(tt);
      await emit(tt, termsEv([('t1', false), ('t2', true)]));
      b = s.createProject('B')!;
      s.addMember(b.id, const AppRef('m1', 'term:pty:t2', 't2'));
      s.switchProject(b.id);
      await tt.pump();
      await openNeeds(tt);
      await emit(tt, termsEv([('t1', false), ('t2', false)]));
      expect(s.corner, Corner.needs);
      expect(find.byKey(const Key('needs-you')), findsOneWidget);
      expect(find.byKey(const Key('needs-roundtable')), findsOneWidget);
      expect(find.text('没有需要你处理的事'), findsOneWidget);
    });

    testWidgets('a row under 其他 goes to its own project', (tt) async {
      tester = tt;
      await setUpScoped(tt);
      s.switchProject(a.id);
      await tt.pump();
      await openNeeds(tt);
      await tt.tap(find.byKey(const Key('other-fold-needs')));
      await tt.pump();
      await tt.tap(find.byKey(const Key('need-row-term:pty:t2')));
      await tt.pump();
      expect(s.currentProject, b.id);
    });
  });

  group('圆桌 ›, the list\'s first row (rt-entry)', () {
    setUp(() {
      final was = newCanvasPane;
      newCanvasPane = () => FakePane(() => Duration.zero);
      addTearDown(() => newCanvasPane = was);
    });

    testWidgets('圆桌骑士 › sits above it and opens the round table\'s own window as the list closes (rt-mac-pack)',
        (tester) async {
      final was = knightsWindow;
      final fake = _FakeKnights(const KnightsResult(KnightsHow.opened));
      knightsWindow = fake;
      addTearDown(() => knightsWindow = was);
      await setUpState(tester);
      wireKnights(() => tester.element(find.byType(NeedsYouAnchor)));
      addTearDown(() => deskRtKnightsOpen.value = null);
      await openNeeds(tester);
      final k = find.byKey(const Key('needs-char-table'));
      expect(find.descendant(of: k, matching: find.text('圆桌骑士 ›')), findsOneWidget);
      expect(tester.getTopLeft(k).dy, lessThan(tester.getTopLeft(find.byKey(const Key('needs-roundtable'))).dy));
      await tester.tap(k);
      await tester.pumpAndSettle();
      expect(s.corner, isNull);
      expect(fake.opened, 1);
      expect(find.byType(RoundtablePage), findsNothing);
      expect(find.byType(SnackBar), findsNothing);
    });

    testWidgets('圆桌骑士 › with no window in this rApp says so at the bottom', (tester) async {
      final was = knightsWindow;
      knightsWindow = _FakeKnights(const KnightsResult(KnightsHow.missing));
      addTearDown(() => knightsWindow = was);
      await setUpState(tester);
      wireKnights(() => tester.element(find.byType(NeedsYouAnchor)));
      addTearDown(() => deskRtKnightsOpen.value = null);
      await openNeeds(tester);
      await tester.tap(find.byKey(const Key('needs-char-table')));
      await tester.pump();
      await tester.pump();
      expect(find.text('这个 rApp 里没有圆桌骑士，装上最新版的 rApp 就有了'), findsOneWidget);
    });

    testWidgets('is first, also with nothing waiting, and opens the round table as the list closes', (tester) async {
      await setUpState(tester);
      await openNeeds(tester);
      final rt = find.byKey(const Key('needs-roundtable'));
      expect(rt, findsOneWidget);
      expect(find.descendant(of: rt, matching: find.text('圆桌画布 ›')), findsOneWidget);
      expect(tester.getTopLeft(rt).dy, lessThan(tester.getTopLeft(find.text('没有需要你处理的事')).dy));
      await tester.tap(rt);
      await tester.pumpAndSettle();
      expect(s.corner, isNull);
      expect(find.byType(RoundtablePage), findsOneWidget);
      await tester.tap(find.byKey(const Key('rt-back')));
      await tester.pumpAndSettle();
      expect(find.byType(RoundtablePage), findsNothing);
    });

    testWidgets('sits above what waits; the button only opens the list, handling nothing', (tester) async {
      await setUpState(tester);
      await emit(tester, {
        'event': 'terms', 'id': 'm1', 'hosts': [],
        'terms': [{'id': 'term:pty:t2', 'name': 't2', 'command': 'zsh', 'activity': 1, 'ps': {'state': 'blocked', 'seq': 3}}],
      });
      final sent = <Map<String, dynamic>>[];
      final answer = t.onSend;
      t.onSend = (m) {
        sent.add(m);
        answer?.call(m);
      };
      await tester.tap(find.byKey(const Key('needs-you')));
      await tester.pump();
      expect(s.corner, Corner.needs);
      expect(sent, isEmpty);
      expect(find.byType(RoundtablePage), findsNothing);
      final rt = find.byKey(const Key('needs-roundtable'));
      final row = find.byKey(const Key('need-row-term:pty:t2'));
      expect(row, findsOneWidget);
      expect(tester.getTopLeft(rt).dy, lessThan(tester.getTopLeft(row).dy));
    });

    testWidgets('is not on a phone, whose round table is in the chat list', (tester) async {
      await setUpState(tester);
      s.setPhone(form: true);
      await tester.pump();
      await openNeeds(tester);
      expect(find.text('没有需要你处理的事'), findsOneWidget);
      expect(find.byKey(const Key('needs-roundtable')), findsNothing);
    });
  });

  testWidgets('设置 Host › on the 超过 5 个终端 row: 上岗, then the Host\'s settings saying it is starting', (tester) async {
    await setUpState(tester);
    final link = FakeLink(comps: FakeComps(on: false))..config = null;
    hub.components['m1'] = [
      {'id': 'host', 'name': 'Host', 'on': false, 'supported': true, 'status': 'off'},
    ];
    hub.termLists['m1'] = TermList('m1', terms: [
      for (var i = 0; i < 6; i++) TermRow('term:pty:$i', '$i', 'claude', null, 1, 0, 0, false, false, ps: TermPs('working', seq: 1)),
    ]);
    await tester.pumpWidget(MaterialApp(
      theme: themeDataFor(RappTheme.matrix),
      builder: (context, c) => MediaQuery(
        // The test font draws every letter a full square, wider than a real one: a little smaller, so the row's two
        // buttons fit beside the text as they do with a real font.
        data: MediaQuery.of(context).copyWith(textScaler: const TextScaler.linear(.9)),
        child: HostProfilesScope(
          profiles: HostProfiles((id, tag) async => <String, dynamic>{}),
          child: HostSettingsScope(link: link, child: c!),
        ),
      ),
      home: Scaffold(
        body: SizedBox(
          width: 1000,
          height: 1400,
          child: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
        ),
      ),
    ));
    // Working for a minute without a break.
    s.needs;
    now = now.add(const Duration(seconds: 61));
    await openNeeds(tester);
    await tester.tap(find.byKey(const Key('need-host-hostsuggest\nm1')));
    await tester.pumpAndSettle();
    expect(find.byType(HostOnboard), findsOneWidget);
    for (final k in ['onboard-next', 'onboard-next', 'onboard-go']) {
      await tester.tap(find.byKey(Key(k)));
      await tester.pumpAndSettle();
    }
    expect(link.inits, hasLength(1));
    expect(find.byType(HostSettingsPage), findsOneWidget);
    expect(find.text('上岗了，Host 正在启动'), findsOneWidget);
  });
}

class _FakeKnights extends KnightsWindow {
  _FakeKnights(this.result) : super(os: 'macos');
  final KnightsResult result;
  int opened = 0;

  @override
  Future<KnightsResult> open() async {
    opened++;
    return result;
  }
}
