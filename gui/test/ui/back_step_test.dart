import 'dart:io';

import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/ui/back_step.dart';
import 'package:rapp/ui/fullscreen.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/main_window.dart';
import 'package:rapp/ui/prefs.dart';

import '../fakes.dart';
import 'helpers.dart';

void main() {
test('backStep closes one layer at a time, then the overview, then the system', () {
  BackStep s({bool c = false, bool p = false, bool l = false, bool k = false, bool f = false, bool o = false}) =>
      backStep(corner: c, panel: p, logs: l, composer: k, fullscreen: f, overview: o);
  expect(s(c: true, p: true, k: true, f: true), BackStep.closeCorner);
  expect(s(p: true, k: true), BackStep.closePanel);
  expect(s(l: true, k: true), BackStep.closeLogs);
  expect(s(k: true, f: true), BackStep.closeComposer);
  expect(s(f: true), BackStep.leaveFullscreen);
  expect(s(), BackStep.toOverview);
  expect(s(o: true), BackStep.toSystem);
  expect(s(o: true, f: true), BackStep.leaveFullscreen);
});

// The same MainState as main_window_test.dart, on the overview.
MainState overviewState() {
  final tmp = Directory.systemTemp.createTempSync('back_step_test');
  final s = MainState(hub: HubClient(FakeTransport()), data: DataDir(tmp.path), prefs: UiPrefs())..overview = true;
  addTearDown(() {
    s.dispose();
    tmp.deleteSync(recursive: true);
  });
  return s;
}

testWidgets('back on the overview moves the app to the back', (t) async {
  var back = 0;
  // wrap() is MaterialApp(home: …), so MainWindow sits under a ModalRoute and PopScope gets the back key.
  await t.pumpWidget(wrap(
    MainWindow(
      state: overviewState(),
      monitor: null,
      control: null,
      fullscreen: const NoFullscreen(),
      onBack: () async => back++,
    ),
    disableAnimations: true,
  ));
  await t.pump();
  await t.binding.handlePopRoute();
  await t.pump();
  expect(back, 1);
});

testWidgets('without onBack there is no PopScope', (t) async {
  await t.pumpWidget(wrap(
    MainWindow(state: overviewState(), monitor: null, control: null, fullscreen: const NoFullscreen()),
    disableAnimations: true,
  ));
  await t.pump();
  expect(find.byWidgetPredicate((w) => w is PopScope), findsNothing);
});
}
