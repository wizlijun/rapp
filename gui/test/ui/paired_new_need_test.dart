// SF-261213-31 ①: a device let in on this machine's device password shows in 「需要你」, with 「改密码」 to 「本机」.

import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/needs_you.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
  late Directory tmp;
  late MainState s;
  late ServiceMonitor m;

  void boot() {
    tmp = Directory.systemTemp.createTempSync('paired_new_need');
    addTearDown(() => tmp.deleteSync(recursive: true));
    m = ServiceMonitor(readToken: () async => null);
    addTearDown(m.dispose);
    s = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs(), monitor: m);
    addTearDown(s.dispose);
  }

  List<NeedItem> rows() => s.needs.where((n) => n.kind == NeedKind.pairedNew).toList();

  test('the service says who came in on the password', () {
    final st = ServiceStatus.fromJson({
      'paired_new': [
        {'fp': 'ab' * 32, 'name': 'iPad', 'id': '123456789', 'since': '2026-12-24T03:04:05Z'},
        {'name': 'no fp'},
      ],
    });
    expect(st.pairedNew.map((p) => (p.fp, p.name, p.since)), [('ab' * 32, 'iPad', '2026-12-24T03:04:05Z')]);
    expect(ServiceStatus.fromJson({}).pairedNew, isEmpty);
  });

  testWidgets('one row each; 改密码 opens 本机; a new password (no one left) takes it away', (tester) async {
    boot();
    expect(rows(), isEmpty);
    m.status = ServiceStatus.fromJson({
      'id': '999',
      'name': 'bruce-mac',
      'paired_new': [
        {'fp': 'cd' * 32, 'name': '陌生 Mac', 'since': '2026-12-24T03:04:05Z'},
      ],
    });
    final n = rows().single;
    expect(n.target, 'paired\n${'cd' * 32}');
    expect(n.text, startsWith('「陌生 Mac」用设备密码连上了这台电脑（'));
    expect(n.text, endsWith('）。不是你加的，就改设备密码'));
    await tester.pumpWidget(wrap(SizedBox(
      width: 1000,
      height: 800,
      child: Align(alignment: Alignment.topRight, child: SizedBox(height: 48, child: NeedsYouAnchor(state: s))),
    )));
    s.selectDevice('elsewhere');
    s.toggleCorner(Corner.needs);
    await tester.pump();
    await tester.tap(find.byKey(Key('need-password-${n.target}')));
    await tester.pump();
    expect((s.panel, s.deviceTab, s.corner), (PanelTab.devices, null, null));
    m.status = ServiceStatus.fromJson({'id': '999', 'name': 'bruce-mac', 'paired_new': []});
    expect(rows(), isEmpty);
  });
}
