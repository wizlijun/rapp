import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/components_model.dart';
import 'package:rapp/host_presence.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/components_page.dart';
import 'package:rapp/ui/host_card_menu.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart';

class _State extends MainState {
  _State(Directory tmp) : super(hub: null, data: DataDir(tmp.path), prefs: UiPrefs());
  final log = <String>[];
  final said = <String>[];
  Object? endError;

  @override
  HostPresence? hostPresenceOf(String deviceId) => const HostPresence(HostKind.on, '小明', termId: 'term:pty:7');

  @override
  Future<void> endTerm(String key) async {
    log.add('end $key');
    if (endError != null) throw endError!;
  }

  @override
  void say(String words) => said.add(words);
}

class _Source extends ChangeNotifier implements ComponentsSource {
  _Source(this.log, this.replies);
  final List<String> log;
  final List<Object> replies; // ComponentSet or a thrown error
  @override
  String get deviceName => 'mini';
  @override
  String? get deviceId => 'd1';
  @override
  List<ComponentItem>? get items => const [ComponentItem(id: 'host', name: 'Host', on: true, rev: 3)];
  @override
  bool get old => false;
  @override
  bool get offline => false;
  @override
  Future<void> refresh() async {}
  @override
  Future<ComponentSet> set(String component, {bool? on, Map<String, dynamic>? config, int? rev}) async {
    log.add('set $on rev=$rev');
    final r = replies.removeAt(0);
    if (r is ComponentSet) return r;
    throw r;
  }
}

ComponentSet _ok() => const ComponentSet(ComponentItem(id: 'host', name: 'Host', rev: 4));
ComponentSet _stale(int rev) => ComponentSet(ComponentItem(id: 'host', name: 'Host', on: true, rev: rev), stale: true);

void main() {
  late Directory tmp;
  late _State st;
  late _Source src;
  late BuildContext ctx;

  setUp(() {
    tmp = Directory.systemTemp.createTempSync('host_card_menu');
    st = _State(tmp);
    addTearDown(st.dispose);
  });
  tearDown(() => tmp.deleteSync(recursive: true));

  Future<void> open(WidgetTester tester, List<Object> replies) async {
    src = _Source(st.log, replies);
    await tester.pumpWidget(MaterialApp(theme: themeDataFor(RappTheme.matrix), home: Builder(builder: (c) {
      ctx = c;
      return const SizedBox();
    })));
  }

  Future<void> start(WidgetTester tester) {
    final f = retireHost(ctx, st, 'd1', source: src);
    return f;
  }

  testWidgets('menu has two items', (tester) async {
    final items = hostCardMenuItems('d1');
    expect(items.where((i) => !i.divider).map((i) => i.label), ['设置…', '下岗…']);
    expect(items.last.divider, isTrue);
  });

  testWidgets('retire confirm text; cancel does nothing', (tester) async {
    await open(tester, [_ok()]);
    final f = start(tester);
    await tester.pumpAndSettle();
    expect(find.text(hostRetireQuestion('小明')), findsOneWidget);
    expect(find.textContaining('让小明下岗？它的终端会关掉，正在做的会停下。目录、档案、它开的终端都留着'), findsOneWidget);
    await tester.tap(find.byKey(const Key('host-retire-cancel')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, isEmpty);
  });

  testWidgets('retire order: set then endTerm', (tester) async {
    await open(tester, [_ok()]);
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, ['set false rev=3', 'end d1/term:pty:7']);
  });

  testWidgets('stale retries once on the new rev', (tester) async {
    await open(tester, [_stale(5), _ok()]);
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, ['set false rev=3', 'set false rev=5', 'end d1/term:pty:7']);
  });

  testWidgets('stale twice says why and ends nothing', (tester) async {
    await open(tester, [_stale(5), _stale(6)]);
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, ['set false rev=3', 'set false rev=5']);
    expect(st.said, hasLength(1));
  });

  testWidgets('set fails: no endTerm, says why', (tester) async {
    await open(tester, ['离线']);
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.log, ['set false rev=3']);
    expect(st.said.single, contains('离线'));
  });

  testWidgets('endTerm fails says so', (tester) async {
    await open(tester, [_ok()]);
    st.endError = '忙';
    final f = start(tester);
    await tester.pumpAndSettle();
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    expect(st.said, ['Host 已下岗，但它的终端没关掉：忙']);
  });

  testWidgets('a second tap while one runs is one request', (tester) async {
    await open(tester, [_ok(), _ok()]);
    final f = start(tester);
    await tester.pumpAndSettle();
    final g = retireHost(ctx, st, 'd1', source: src);
    await tester.tap(find.byKey(const Key('host-retire-ok')));
    await tester.pumpAndSettle();
    await f;
    await g;
    expect(st.log.where((l) => l.startsWith('set')), hasLength(1));
  });
}
