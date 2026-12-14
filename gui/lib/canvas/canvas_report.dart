// The report of a past card (canvas spec §10.1, plan C C11–C13, U20): what the record itself says, its time, who did
// it, its session and its links. It never leads into a terminal: a past card's session is over or is not this card's.
// The same view is the column beside the canvas on a computer and the sheet that rises on a phone or a tablet.
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../ui/tokens.dart';
import '../view/reader.dart' show openView;
import '../view/show_copy.dart' show ViewFile;
import '../view/web_page.dart' show openLink;
import 'canvas_controller.dart';
import 'canvas_link.dart' show CanvasFail;
import 'live.dart' show sessionOf;

const _kinds = {
  'delivery': '交付', 'milestone': '里程碑', 'item': '工作项', 'gate': '验收', 'defect': '缺陷', 'testrun': '测试',
  'alert': '告警', 'deploy': '部署', 'action': '处置', 'message': '消息', 'recovery': '恢复', 'risk': '风险',
  'metric': '指标', 'slo': 'SLO',
};

const _states = {
  'done': '完成', 'blocked': '卡住了', 'planned': '计划中', 'hit': '达成', 'missed': '没赶上', 'todo': '待办',
  'doing': '进行中', 'review': '评审', 'pass': '通过', 'fail': '没通过', 'waived': '豁免', 'open': '未解决',
  'fixed': '已修复', 'closed': '已关闭', 'passed': '通过', 'failed': '没通过', 'mitigating': '处理中', 'ok': '正常',
  'warn': '要留意', 'breach': '超标',
};

/// A record's `kind` (canvas spec §5.3) in Chinese; a word not known as it is (U20).
String kindWord(String kind) => _kinds[kind] ?? kind;

/// A record's `state` (canvas spec §5.3) in Chinese; a word not known as it is (U20).
String stateWord(String state) => _states[state] ?? state;

/// [secs] as the page writes times (plan B B5): `HH:MM` today, `MM-DD HH:MM` this year, else `YYYY-MM-DD HH:MM`.
String canvasTime(int secs, DateTime now) {
  final t = DateTime.fromMillisecondsSinceEpoch(secs * 1000);
  final here = now.toLocal();
  String two(int n) => n.toString().padLeft(2, '0');
  final hm = '${two(t.hour)}:${two(t.minute)}';
  if (t.year != here.year) return '${t.year}-${two(t.month)}-${two(t.day)} $hm';
  if (t.month != here.month || t.day != here.day) return '${two(t.month)}-${two(t.day)} $hm';
  return hm;
}

/// What is said when a file of the repo could not be had from [device] (its name) for [word].
String fetchFailWords(String word, String device) => switch (word) {
      'offline' => '$device 不在线，取不到这个文件',
      'not_found' => '仓库里没有这个文件',
      'outside' => '这个文件不在项目里，不能取',
      'too_big' => '文件太大，超过 768 KB',
      'unsupported' => '$device 上的 rApp 版本旧，取不到文件',
      _ => '没取到这个文件',
    };

/// Shows a file brought from the repo; tests put their own in.
@visibleForTesting
Future<void> Function(BuildContext context, ViewFile f) canvasOpenView = openView;

/// Brings [path] (relative to the repo) from the repo device into [dataRoot] and opens it (C13); says why when it
/// cannot.
Future<void> openCanvasFile(BuildContext context, CanvasController c, String path, {required String dataRoot}) async {
  final ViewFile f;
  try {
    f = await c.fetchFile(path, dataRoot: dataRoot);
  } on CanvasFail catch (e) {
    final dev = c.device;
    c.say(fetchFailWords(e.word, dev == null ? '有仓库的设备' : c.deviceName(dev)));
    return;
  } on Exception catch (e) {
    debugPrint('rapp: canvas file: $e');
    c.say(fetchFailWords('', ''));
    return;
  }
  if (context.mounted) await canvasOpenView(context, f);
}

/// Copies [text] and says so.
Future<void> copyCanvasText(CanvasController c, String text) async {
  await Clipboard.setData(ClipboardData(text: text));
  c.say('已复制');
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

    final title = _text(r?['title']) ?? _text(data['title']) ?? '';
    final at = _secs(r?['at']) ?? _secs(data['at']);
    final until = r == null ? null : _secs(r['until']);
    final when = at == null ? null : canvasTime(at, now) + (until == null ? '' : ' 到 ${canvasTime(until, now)}');

    final rows = <(String, Widget)>[];
    Widget plain(String s) => Text(s, style: text.bodyMedium?.copyWith(color: t.text));
    if (when != null) rows.add(('时间', plain(when)));
    if (r != null) {
      final by = _map(r['by']);
      final who = _text(by['name']) ?? const {'host': 'Host', 'person': '有人', 'program': '程序'}[by['who']];
      if (who != null) rows.add(('谁做的', plain(who)));
      final ref = _map(r['ref']);
      if (sessionOf(ref['session']) case final s?) {
        final shown = '${controller.deviceName(s.device)} · ${s.term.replaceFirst('term:pty:', '')}';
        final how = !controller.link.online(s.device)
            ? '设备不在线'
            : controller.liveOf(s.device, s.term) != null
                ? '还开着'
                : '已经结束';
        rows.add((
          '会话',
          Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
            plain(shown),
            Text(how, style: text.bodySmall?.copyWith(color: t.muted)),
          ]),
        ));
      }
      if (_text(ref['commit']) case final commit?) {
        rows.add((
          '提交',
          Row(children: [
            Expanded(child: plain(commit.length > 8 ? commit.substring(0, 8) : commit)),
            _SmallButton(key: const Key('canvas-copy-commit'), label: '复制', onTap: () => copyCanvasText(controller, commit)),
          ]),
        ));
      }
    }

    final chips = <Widget>[
      if (_text(r?['state']) case final s?) _Chip(stateWord(s), tone: _tone(t, style['tone'])),
      if (_text(r?['kind']) case final k?) _Chip(kindWord(k)),
      if (r?['layer'] == 'personal' || style['personal'] == true) const _Chip('个人'),
    ];
    final ref = _map(r?['ref']);
    final file = _text(ref['file']), url = _text(ref['url']);
    final body = r == null ? null : _text(r['text']);

    return SingleChildScrollView(
      padding: const EdgeInsets.fromLTRB(18, 12, 18, 18),
      child: Column(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        Row(children: [
          Expanded(child: Text('这件事的汇报', style: text.bodySmall?.copyWith(color: t.muted))),
          IconButton(
            key: const Key('canvas-report-close'),
            icon: const Icon(Icons.close, size: 20),
            tooltip: '关闭',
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
            what: '文件',
            target: file,
            action: computer ? '打开 ›' : '在阅读页打开 ›',
            onTap: () => openCanvasFile(context, controller, file, dataRoot: dataRoot),
          ),
        if (url != null)
          _Link(
            key: const Key('canvas-open-url'),
            what: '网址',
            target: url,
            action: '在浏览器打开 ›',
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
