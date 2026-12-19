// The ways into a project's canvas (canvas spec §9, U17; plan C C1, C14): what the 画布 block on 全景 and the phone
// home's rows say, and how a tap there opens the canvas: the main area on a computer, a page of the built-in browser on
// a tablet or a phone.
import 'dart:async';

import 'package:flutter/widgets.dart';

import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../platform_caps.dart';
import '../ui/main_state.dart';
import '../view/browser.dart' show closeBrowser, openInBrowser;
import 'canvas_controller.dart' show canvasTime;
import 'canvas_index.dart';
import 'canvas_page.dart';

/// What an entry says of a project's canvas: [value] large, [sub] under it.
typedef CanvasEntryWords = ({String value, String sub});

/// A project with canvases, in one line: how many containers its first canvas has, and when the newest card came.
/// [words]: the app's language when not given.
String canvasReadyLine(CanvasSummary s, DateTime now, {PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  final frames = w.canvasFrames(s.frames);
  final at = s.latest;
  return at == null ? frames : w.canvasReadyLatest(frames, canvasTime(at, now));
}

/// The 画布 block's words for summary [s] (C14); [away]: the name of the canvas now in a window of its own. [words]:
/// the app's language when not given.
CanvasEntryWords canvasEntryWords(CanvasSummary? s, {required DateTime now, String? away, PhoneL10n? words}) {
  final w = words ?? phoneWordsNow;
  if (away != null) return (value: away, sub: w.canvasInOwnWindow);
  final first = s?.canvases.firstOrNull;
  final name = first == null ? w.canvasWord : canvasName(first);
  return switch (s?.state) {
    SummaryState.ready => (value: name, sub: canvasReadyLine(s!, now, words: w)),
    SummaryState.none => (value: w.canvasNoneYet, sub: w.canvasNoneHint),
    SummaryState.noRepo => (value: w.canvasWord, sub: w.canvasNoRepoShort),
    SummaryState.offline => (value: name, sub: w.canvasRepoDeviceOffline),
    SummaryState.loading || null => (value: w.canvasWord, sub: ''),
  };
}

/// The 画布 block on a computer's or a tablet's 全景 was tapped: [project]'s canvas opens.
void openProjectCanvas(BuildContext context, MainState state, String project) {
  if (caps.canvas == CanvasHost.embedded) {
    final open = state.canvas;
    if (open != null && open.project == project) {
      // In its own window: the main area shows where it went, and the window comes to the front.
      state.showCanvas();
      if (state.canvasDetached) unawaited(open.pane.raise().catchError((Object _) {}));
      return;
    }
    state.openCanvas(project, drag: true, touch: false);
    return;
  }
  unawaited(openCanvasPage(context, state, project, drag: true, onEnter: (page, device, term, name) {
    closeBrowser(page);
    unawaited(state.openOrSwitch(device, term, name, tagCurrentProject: false));
  }));
}

/// Opens [project]'s canvas as a page of the built-in browser (tablets, phones; C1); the canvas lasts as long as the
/// page.
Future<void> openCanvasPage(BuildContext context, MainState state, String project,
    {required bool drag, required EnterTerm onEnter}) {
  final c = state.openCanvas(project, drag: drag, touch: true);
  return openInBrowser(
      context, (_) => CanvasPage(state: state, controller: c, host: CanvasHost.browser, onEnter: onEnter));
}
