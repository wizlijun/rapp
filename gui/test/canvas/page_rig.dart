// A canvas controller and the app's state for the canvas page's widget tests: project `p` (「rapp」) whose repo is
// on d1 (「mini-mac」), the controller opened and settled, the page told it is ready.
import 'dart:async';
import 'dart:io';

import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_controller.dart';
import 'package:rapp/canvas/canvas_index.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/canvas/canvas_pane.dart';
import 'package:rapp/canvas/live.dart';
import 'package:rapp/paths.dart';
import 'package:rapp/hub_client.dart';
import 'package:rapp/ui/main_state.dart';
import 'package:rapp/ui/prefs.dart';
import 'package:rapp/ui/tokens.dart' show tokensFor;
import 'package:rapp/ui/workspace_store.dart';

import '../fakes.dart';
import 'fake_canvas.dart';

const progressFile = 'canvas/进度.canvas';
const releaseFile = 'canvas/发布.canvas';

class PageRig {
  PageRig({
    List<String> canvases = const [progressFile, releaseFile],
    String? canvasDir = 'canvas/',
    bool repo = true,
    List<Project>? projects,
    Directory? dir,
  }) {
    this.dir = dir ?? Directory.systemTemp.createTempSync('canvas-page');
    link = FakeCanvasLink(() => Duration.zero)..up.add('d1');
    if (repo) link.lists['d1'] = ListReply(canvasDir, canvases);
    for (final f in canvases) {
      link.canvases[f] = (digest: 'v1', bundle: bundleOf(f));
    }
    records = FakeRecords(this.dir.path);
    index = CanvasIndex(
      link: link,
      records: records,
      localDir: this.dir.path,
      context: () async => {
        'p': ['d1'],
      },
      projects: () => projects ?? [Project('p', 'rapp')],
    );
    pane = FakePane(() => Duration.zero);
    state = MainState(hub: HubClient(FakeTransport()), data: DataDir(this.dir.path), prefs: UiPrefs());
  }

  late final Directory dir;
  late final FakeCanvasLink link;
  late final FakeRecords records;
  late final CanvasIndex index;
  late final FakePane pane;
  late final MainState state;
  late final CanvasController controller;
  final lives = <String, CanvasLive>{};
  final said = <String>[];
  final copied = <String>[];

  /// Makes the controller, opens it and lets it find the repo and draw.
  Future<void> open(WidgetTester t, {bool drag = true, bool touch = false}) async {
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') copied.add((call.arguments as Map)['text'] as String);
      return null;
    });
    controller = CanvasController(
      project: 'p',
      projectName: index.projects().firstWhere((p) => p.id == 'p').name,
      link: link,
      records: records,
      index: index,
      liveOf: (d, term) => lives['$d/$term'],
      sessions: state,
      pane: pane,
      drag: drag,
      touch: touch,
      theme: () => canvasTheme(tokensFor(state.prefs.theme), state.prefs.canvasLook),
      deviceName: (id) => id == 'd1' ? 'mini-mac' : '$id 的设备名',
      say: said.add,
    );
    pane.emit(const CanvasReady());
    unawaited(controller.open());
    await settle(t);
  }

  /// Lets the fakes answer and the controller's second of merging pass.
  Future<void> settle(WidgetTester t) async {
    for (var i = 0; i < 4; i++) {
      await t.pump(const Duration(milliseconds: 600));
    }
  }

  /// Takes everything down; the widgets first. [keep]: the data directory stays, for a rig made again on it.
  Future<void> down(WidgetTester t, {bool keep = false}) async {
    await t.pumpWidget(const SizedBox());
    controller.dispose();
    index.dispose();
    state.dispose();
    t.binding.defaultBinaryMessenger.setMockMethodCallHandler(SystemChannels.platform, null);
    if (keep) return;
    await t.runAsync(() async {
      try {
        dir.deleteSync(recursive: true);
      } on FileSystemException {
        // Gone already.
      }
    });
  }
}
