// 开第一个终端 (first-run spec 5.2): the line under the first computer a phone adds, with its 终端 card whose verb is
// drawn as the main button, until a first terminal is opened.
import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/phone/devices_page.dart';
import 'package:rapp/phone/phone_nav.dart';
import 'package:rapp/platform_caps.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

import '../fakes.dart';
import '../ui/first_run_words.dart';

void main() {
  late Directory tmp;
  late PlatformCaps was;
  late FakeTransport t;
  late MainState s;
  MainState? state;
  PhoneNav? phoneNav;
  var sid = 0;
  var newFails = false;
  var rows = <Map<String, Object?>>[];
  var saved = <Map<String, Object?>>[];

  Future<void> flush() => Future<void>.delayed(Duration.zero);

  setUp(() {
    was = caps;
    caps = PlatformCaps.forOs('ios');
    sid = 0;
    newFails = false;
    rows = [];
    saved = [];
    tmp = Directory.systemTemp.createTempSync('first_term_test');
  });
  tearDown(() {
    phoneNav?.dispose();
    state?.dispose();
    phoneNav = null;
    state = null;
    caps = was;
    tmp.deleteSync(recursive: true);
  });

  Map<String, Object?> termsEvent({Object? req}) => {
        'event': 'terms',
        'id': 'm1',
        'path': 'lan',
        'terms': rows,
        'hosts': [
          {'host': null, 'launchers': ['Terminal'], 'saved': saved},
        ],
        'req': ?req,
      };

  Future<void> emit(WidgetTester tester, Map<String, dynamic> m) async {
    t.emit(m);
    await tester.runAsync(flush);
    await tester.pump();
  }

  Future<void> boot(WidgetTester tester, {UiPrefs? prefs, List<Map<String, Object?>>? hostsAtOnce}) async {
    tester.view.physicalSize = const Size(390, 844);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    if (state != null) {
      await tester.pumpWidget(const SizedBox());
      phoneNav!.dispose();
      state!.dispose();
    }
    t = FakeTransport();
    final hub = HubClient(t);
    if (hostsAtOnce != null) t.emit({'event': 'hosts', 'hosts': hostsAtOnce});
    await tester.runAsync(flush);
    s = state = MainState(hub: hub, data: DataDir(tmp.path), prefs: prefs ?? UiPrefs(), port: FakeSessionPort());
    phoneNav = PhoneNav(s);
    t.onSend = (m) {
      switch (m['cmd']) {
        case 'open_term':
          if (newFails) {
            t.emit({'event': 'error', 'req': m['req'], 'error': 'test'});
          } else {
            rows = [...rows, {'id': 'term:pty:n1', 'name': 'n1', 'command': 'zsh'}];
            t.emit({'event': 'term_created', 'req': m['req'], 'term': 'term:pty:n1'});
          }
        case 'terms':
          t.emit(termsEvent(req: m['req']));
        case 'open':
          t.emit({'event': 'opened', 'sid': ++sid, 'id': m['id'], 'app': m['app'], 'path': 'lan', 'req': m['req']});
        default:
          if (m['req'] is int) t.emit({'event': 'error', 'req': m['req'], 'error': 'test'});
      }
    };
    await tester.pumpWidget(MaterialApp(
      key: UniqueKey(),
      theme: themeDataFor(RappTheme.matrix),
      home: Scaffold(body: DeviceList(state: s, nav: phoneNav!)),
    ));
    await tester.runAsync(flush);
    await tester.pump();
  }

  /// The phone had no device, then adds m1.
  Future<void> added(WidgetTester tester) async {
    await emit(tester, {'event': 'hosts', 'hosts': []});
    await emit(tester, {
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini'},
      ],
    });
  }

  /// m1's terminal list arrives with [live] rows.
  Future<void> listed(WidgetTester tester, {List<Map<String, Object?>> live = const []}) async {
    rows = [...live];
    await emit(tester, termsEvent());
  }

  Future<void> tapNew(WidgetTester tester) async {
    await tester.tap(find.byKey(const Key('phone-first-term-card-m1/terms:')));
    await tester.runAsync(() async {
      for (var i = 0; i < 8; i++) {
        await flush();
      }
    });
    await tester.pump();
  }

  const line = Key('phone-first-term-m1');
  const card = Key('phone-first-term-card-m1/terms:');

  testWidgets('first computer added: 开第一个终端 above its 终端 card, whose 新建 is drawn as the main button', (tester) async {
    await boot(tester);
    await added(tester);
    await listed(tester);
    final l = find.byKey(line);
    expect(find.descendant(of: l, matching: find.text('开第一个终端')), findsOneWidget);
    final lead = find.byKey(const Key('phone-first-term-card-lead-m1/terms:'));
    expect(find.descendant(of: lead, matching: find.text('新建')), findsOneWidget);
    final box = tester.widget<Container>(lead).decoration! as BoxDecoration;
    expect(box.color, RappTokens.of(tester.element(lead)).text);
    expect(tester.getTopLeft(l).dy, lessThan(tester.getTopLeft(lead).dy));
    expect(s.prefs.firstTerm, FirstTerm.pending);
    expectNoJargon(tester, l);
  });

  testWidgets('the small line: 开在这台电脑的主目录 once its list shows no live terminal; 在这台电脑上开一个终端 before that or with one live',
      (tester) async {
    await boot(tester);
    await added(tester);
    expect(find.descendant(of: find.byKey(line), matching: find.text('在这台电脑上开一个终端')), findsOneWidget); // list not here yet
    await listed(tester);
    expect(find.descendant(of: find.byKey(line), matching: find.text('开在这台电脑的主目录')), findsOneWidget);
    await listed(tester, live: [
      {'id': 'term:pty:a', 'name': 'a', 'command': 'zsh'},
    ]);
    expect(find.descendant(of: find.byKey(line), matching: find.text('在这台电脑上开一个终端')), findsOneWidget); // one live there
  });

  testWidgets('新建 makes a terminal: the line and its card go, done is saved', (tester) async {
    await boot(tester);
    await added(tester);
    await listed(tester);
    await tapNew(tester);
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), hasLength(1));
    expect(find.byKey(line), findsNothing);
    expect(find.byKey(card), findsNothing);
    expect(s.prefs.firstTerm, FirstTerm.done);
  });

  testWidgets('a 新建 that fails leaves the line there', (tester) async {
    newFails = true;
    await boot(tester);
    await added(tester);
    await listed(tester);
    await tapNew(tester);
    expect(t.sent.where((m) => m['cmd'] == 'open_term'), hasLength(1));
    expect(find.byKey(line), findsOneWidget);
    expect(find.byKey(card), findsOneWidget);
    expect(s.prefs.firstTerm, FirstTerm.pending);
    await tester.pump(const Duration(seconds: 10)); // the hint's own timer
  });

  testWidgets('after a restart (prefs read back) the line does not come back', (tester) async {
    await boot(tester);
    await added(tester);
    await listed(tester);
    await tapNew(tester);
    s.prefs.save(tmp.path);
    await boot(tester, prefs: UiPrefs.load(tmp.path), hostsAtOnce: [
      {'id': 'm1', 'name': 'mini'},
    ]);
    await listed(tester);
    expect(find.byKey(line), findsNothing);
    expect(s.prefs.firstTerm, FirstTerm.done);
  });

  testWidgets('restarted before any terminal: the line is still there', (tester) async {
    await boot(tester);
    await added(tester);
    s.prefs.save(tmp.path);
    await boot(tester, prefs: UiPrefs.load(tmp.path), hostsAtOnce: [
      {'id': 'm1', 'name': 'mini'},
    ]);
    await listed(tester);
    expect(find.byKey(line), findsOneWidget);
    expect(find.byKey(card), findsOneWidget);
  });

  testWidgets('a second device: no line, for either, and not later either', (tester) async {
    await boot(tester);
    await added(tester);
    await emit(tester, {
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini'},
        {'id': 'm2', 'name': 'book'},
      ],
    });
    expect(find.textContaining('开第一个终端'), findsNothing);
    expect(s.prefs.firstTerm, FirstTerm.done);
    await emit(tester, {
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini'},
      ],
    });
    expect(find.textContaining('开第一个终端'), findsNothing);
  });

  testWidgets('a phone that already had its computer (an update): no line', (tester) async {
    await boot(tester);
    await emit(tester, {
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini'},
      ],
    });
    await listed(tester);
    expect(find.textContaining('开第一个终端'), findsNothing);
    expect(s.prefs.firstTerm, FirstTerm.none);
  });

  testWidgets('the only device removed before a terminal, then another added: no line', (tester) async {
    await boot(tester);
    await added(tester);
    await emit(tester, {'event': 'hosts', 'hosts': []});
    await emit(tester, {
      'event': 'hosts',
      'hosts': [
        {'id': 'm3', 'name': 'other'},
      ],
    });
    expect(find.textContaining('开第一个终端'), findsNothing);
    expect(s.prefs.firstTerm, FirstTerm.done);
  });

  testWidgets('a terminal saved from before (not one that starts with the computer): the plain words, not home', (tester) async {
    await boot(tester);
    await added(tester);
    saved = [
      {'key': 'k1', 'name': 'work', 'saved': 10},
    ];
    await listed(tester);
    expect(find.descendant(of: find.byKey(line), matching: find.text('在这台电脑上开一个终端')), findsOneWidget);
    expect(find.descendant(of: find.byKey(const Key('phone-first-term-card-lead-m1/terms:')), matching: find.text('新建')),
        findsOneWidget);
  });

  testWidgets('a phone that had its computer, removed it and added another this run: no line', (tester) async {
    await boot(tester);
    await emit(tester, {
      'event': 'hosts',
      'hosts': [
        {'id': 'm1', 'name': 'mini'},
      ],
    });
    await emit(tester, {'event': 'hosts', 'hosts': []});
    await emit(tester, {
      'event': 'hosts',
      'hosts': [
        {'id': 'm3', 'name': 'other'},
      ],
    });
    expect(find.textContaining('开第一个终端'), findsNothing);
    expect(s.prefs.firstTerm, FirstTerm.none);
  });
}
