// The report of a past card (canvas spec §10.1, plan C C11–C13, U20): what the record itself says, its time, who did
// it, its session and its links. It never leads into a terminal: a past card's session is over or is not this card's.
// The same view is the column beside the canvas on a computer and the sheet that rises on a phone or a tablet.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/common/common_l10n.dart';
import '../l10n/language.dart' show currentLanguage;
import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../l10n/words.dart';
import '../ui/tokens.dart';
import '../view/reader.dart' show openView;
import '../view/show_copy.dart' show ViewFile;
import '../view/web_page.dart' show openLink;
import 'canvas_controller.dart';
import 'canvas_link.dart' show CanvasFail;
import 'live.dart' show sessionOf;

/// A record's `kind` (canvas spec §5.3) in [words] (the app's language when not given); a word not known as it is
/// (U20). SLO is the same in every language.
String kindWord(String kind, [PhoneL10n? words]) {
  final w = words ?? phoneWordsNow;
  return (switch (kind) {
        'delivery' => w.canvasKindDelivery,
        'milestone' => w.canvasKindMilestone,
        'item' => w.canvasKindItem,
        'gate' => w.canvasKindGate,
        'defect' => w.canvasKindDefect,
        'testrun' => w.canvasKindTestrun,
        'alert' => w.canvasKindAlert,
        'deploy' => w.canvasKindDeploy,
        'action' => w.canvasKindAction,
        'message' => w.canvasKindMessage,
        'recovery' => w.canvasKindRecovery,
        'risk' => w.canvasKindRisk,
        'metric' => w.canvasKindMetric,
        'slo' => 'SLO',
        _ => null,
      }) ??
      kind;
}

/// A record's `state` (canvas spec §5.3) in [words] (the app's language when not given); a word not known as it is
/// (U20).
String stateWord(String state, [PhoneL10n? words]) {
  final w = words ?? phoneWordsNow;
  return (switch (state) {
        'done' => w.canvasStateDone,
        'blocked' => w.canvasStateBlocked,
        'planned' => w.canvasStatePlanned,
        'hit' => w.canvasStateHit,
        'missed' => w.canvasStateMissed,
        'todo' => w.canvasStateTodo,
        'doing' => w.canvasStateDoing,
        'review' => w.canvasStateReview,
        'pass' || 'passed' => w.canvasStatePassed,
        'fail' || 'failed' => w.canvasStateFailed,
        'waived' => w.canvasStateWaived,
        'open' => w.canvasStateOpen,
        'fixed' => w.canvasStateFixed,
        'closed' => w.canvasStateClosed,
        'mitigating' => w.canvasStateMitigating,
        'ok' => w.canvasStateOk,
        'warn' => w.canvasStateWarn,
        'breach' => w.canvasStateBreach,
        _ => null,
      }) ??
      state;
}

/// What is said when a file of the repo could not be had from [device] (its name; null when not known) for [word], in
/// [words] (the app's language when not given).
String fetchFailWords(String word, String? device, [PhoneL10n? words]) {
  final w = words ?? phoneWordsNow;
  return switch (word) {
    'offline' => w.canvasFetchOffline(awayWords(device, w)),
    'not_found' => w.canvasFetchNotFound,
    'outside' => w.canvasFetchOutside,
    'too_big' => w.canvasFetchTooBig,
    'unsupported' => device == null ? w.canvasFetchOldAppRepo : w.canvasFetchOldApp(device),
    _ => w.canvasFetchFailed,
  };
}

/// Shows a file brought from the repo; tests put their own in.
@visibleForTesting
Future<void> Function(BuildContext context, ViewFile f) canvasOpenView = openView;

/// Brings [path] (relative to the repo) from the repo device into [dataRoot] and opens it (C13); says why when it
/// cannot, also when the report it was asked from has closed meanwhile.
Future<void> openCanvasFile(BuildContext context, CanvasController c, String path, {required String dataRoot}) async {
  // Taken before the wait: the report may be gone after it.
  final w = context.phoneWords;
  final ViewFile f;
  try {
    f = await c.fetchFile(path, dataRoot: dataRoot);
  } on CanvasFail catch (e) {
    final dev = c.device;
    c.say(fetchFailWords(e.word, dev == null ? null : c.deviceName(dev), w));
    return;
  } catch (e) {
    debugPrint('rapp: canvas file: $e');
    c.say(fetchFailWords('', null, w));
    return;
  }
  if (!context.mounted) return c.say(w.canvasReportClosed);
  await canvasOpenView(context, f);
}

/// Copies [text] and says so, in [words] (the app's language when not given).
Future<void> copyCanvasText(CanvasController c, String text, [CommonL10n? words]) async {
  final w = words ?? lookupCommonL10n(currentLanguage.locale);
  await Clipboard.setData(ClipboardData(text: text));
  c.say(w.copied);
}

/// The report of [report]'s card. [computer]: there is no reader page here, a file opens in the viewer.
class CanvasReportView extends StatelessWidget {
  const CanvasReportView({
    super.key,
    required this.report,
    required this.controller,
    required this.dataRoot,
    required this.computer,
    required this.onClose,
  });

  final CanvasReport report;
  final CanvasController controller;

  /// Where files from other devices are kept (`files/from/`).
  final String dataRoot;
  final bool computer;
  final VoidCallback onClose;

  static Map<String, Object?> _map(Object? v) => v is Map ? Map<String, Object?>.from(v) : const {};
  static String? _text(Object? v) => v is String && v.isNotEmpty ? v : null;
  static int? _secs(Object? v) => v is num ? v.toInt() : null;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final text = Theme.of(context).textTheme;
    final rapp = _map(report.card['rapp']);
    final data = _map(rapp['data']);
    final style = _map(rapp['style']);
    final r = report.record;
    final now = controller.clock();
    final w = context.phoneWords;
    final common = context.commonWords;

    final title = _text(r?['title']) ?? _text(data['title']) ?? '';
    final at = _secs(r?['at']) ?? _secs(data['at']);
    final until = r == null ? null : _secs(r['until']);
    final when = at == null
        ? null
        : until == null
            ? canvasTime(at, now)
            : w.canvasTimeRange(canvasTime(at, now), canvasTime(until, now));

    final rows = <(String, Widget)>[];
    Widget plain(String s) => Text(s, style: text.bodyMedium?.copyWith(color: t.text));
    if (when != null) rows.add((w.canvasReportTime, plain(when)));
    if (r != null) {
      final by = _map(r['by']);
      final who = _text(by['name']) ??
          (switch (by['who']) {
            'host' => 'Host',
            'person' => w.canvasReportBySomeone,
            'program' => w.canvasReportByProgram,
            _ => null,
          });
      if (who != null) rows.add((w.canvasReportBy, plain(who)));
      final ref = _map(r['ref']);
      if (sessionOf(ref['session']) case final s?) {
        final shown = '${controller.deviceName(s.device)} · ${s.term.replaceFirst('term:pty:', '')}';
        final how = !controller.link.online(s.device)
            ? w.canvasSessionDeviceOffline
            : controller.liveOf(s.device, s.term) != null
                ? w.canvasSessionOpen
                : w.canvasSessionEnded;
        rows.add((
          w.canvasReportSession,
          Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            plain(shown),
            Text(how, style: text.bodySmall?.copyWith(color: t.muted)),
          ]),
        ));
      }
      if (_text(ref['commit']) case final commit?) {
        rows.add((
          w.canvasReportCommit,
          Row(children: [
            Expanded(child: plain(commit.length > 8 ? commit.substring(0, 8) : commit)),
            _SmallButton(key: const Key('canvas-copy-commit'), label: common.copy, onTap: () => copyCanvasText(controller, commit, common)),
          ]),
        ));
      }
    }

    final chips = <Widget>[
      if (_text(r?['state']) case final s?) _Chip(stateWord(s, w), tone: _tone(t, style['tone'])),
      if (_text(r?['kind']) case final k?) _Chip(kindWord(k, w)),
      if (r?['layer'] == 'personal' || style['personal'] == true) _Chip(w.canvasReportPersonal),
    ];
    final ref = _map(r?['ref']);
    final file = _text(ref['file']), url = _text(ref['url']);
    final body = r == null ? null : _text(r['text']);

    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(18, 12, 18, 18),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          Expanded(child: Text(w.canvasReportTitle, style: text.bodySmall?.copyWith(color: t.muted))),
          IconButton(
            key: const Key('canvas-report-close'),
            icon: const Icon(Icons.close, size: 20),
            tooltip: common.close,
            onPressed: onClose,
          ),
        ]),
        Text(title, style: text.titleMedium?.copyWith(color: t.on, fontWeight: FontWeight.w600)),
        const SizedBox(height: 10),
        if (chips.isNotEmpty) ...[
          Wrap(spacing: 6, runSpacing: 6, children: chips),
          const SizedBox(height: 12),
        ],
        if (body != null) ...[
          Text(body, style: text.bodyMedium?.copyWith(color: t.text, height: 1.6)),
          const SizedBox(height: 14),
        ],
        for (final (label, value) in rows)
          Container(
            padding: const EdgeInsets.symmetric(vertical: 7),
            decoration: BoxDecoration(border: Border(top: t.side())),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              SizedBox(width: 78, child: Text(label, style: text.bodyMedium?.copyWith(color: t.muted))),
              Expanded(child: value),
            ]),
          ),
        if (rows.isNotEmpty) const SizedBox(height: 14),
        if (file != null)
          _Link(
            key: const Key('canvas-open-file'),
            what: w.canvasLinkFile,
            target: file,
            action: computer ? w.canvasOpenHere : w.canvasOpenInReader,
            onTap: () => openCanvasFile(context, controller, file, dataRoot: dataRoot),
          ),
        if (url != null)
          _Link(
            key: const Key('canvas-open-url'),
            what: w.canvasLinkUrl,
            target: url,
            action: w.canvasOpenInBrowser,
            onTap: () => openLink(context, url),
          ),
      ]),
    );
  }

  /// The colour of a card's `rapp.style.tone`; null for none.
  static Color? _tone(RappTokens t, Object? tone) => switch (tone) {
        'ok' => t.ok,
        'warn' => t.warn,
        'bad' => t.danger,
        'idle' => t.muted,
        _ => null,
      };
}

/// A small framed word; filled in [tone] when it has one.
class _Chip extends StatelessWidget {
  const _Chip(this.words, {this.tone});
  final String words;
  final Color? tone;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final fill = tone;
    return Container(
      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 2),
      decoration: BoxDecoration(color: fill, border: t.frame(fill)),
      child: Text(words,
          style: Theme.of(context).textTheme.bodySmall?.copyWith(
                color: fill == null ? t.text : t.bg,
                fontWeight: fill == null ? null : FontWeight.w600,
              )),
    );
  }
}

/// A small framed button (「复制」).
class _SmallButton extends StatelessWidget {
  const _SmallButton({super.key, required this.label, required this.onTap});
  final String label;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return InkWell(
      onTap: onTap,
      child: Container(
        constraints: const BoxConstraints(minHeight: 28, minWidth: 44),
        alignment: Alignment.center,
        padding: const EdgeInsets.symmetric(horizontal: 8),
        decoration: BoxDecoration(border: t.frame()),
        child: Text(label, style: Theme.of(context).textTheme.bodySmall?.copyWith(color: t.muted)),
      ),
    );
  }
}

/// One of the record's links: what it is, where it points, and what a tap does.
class _Link extends StatelessWidget {
  const _Link({super.key, required this.what, required this.target, required this.action, required this.onTap});
  final String what, target, action;
  final VoidCallback onTap;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final text = Theme.of(context).textTheme;
    return Padding(
      padding: const EdgeInsets.only(bottom: 8),
      child: InkWell(
        onTap: onTap,
        child: Container(
          padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 9),
          decoration: BoxDecoration(color: t.bg, border: t.frame()),
          child: Row(children: [
            Container(
              color: t.muted,
              padding: const EdgeInsets.symmetric(horizontal: 5),
              child: Text(what, style: text.labelSmall?.copyWith(color: t.bg)),
            ),
            const SizedBox(width: 10),
            Expanded(
              child: Text(target,
                  maxLines: 1, overflow: TextOverflow.ellipsis, style: text.bodyMedium?.copyWith(color: t.text)),
            ),
            const SizedBox(width: 10),
            Text(action, style: text.bodySmall?.copyWith(color: t.muted)),
          ]),
        ),
      ),
    );
  }
}
