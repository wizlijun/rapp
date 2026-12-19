// The canvas page when there is no canvas to draw (canvas spec §15 acceptance 10, D32; plan C C15; mock 5): what a
// canvas is and the one command that makes one, where to run it; no repo; the repo device away; still looking.
import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/tokens.dart';
import '../ui/workspace_store.dart';
import 'canvas_controller.dart';
import 'canvas_examples.dart';
import 'canvas_report.dart' show copyCanvasText;

final _plainWord = RegExp(r'^[\p{Alphabetic}\p{N}_.\-]+$', unicode: true);

/// What to type after `rapp ctx here` for project [id], safe to paste into a shell: its name when that is a plain word
/// (letters, digits, `-`, `_`, `.`; not starting with `-`) and no other project in [all] has it, otherwise the id. The
/// CLI's own rule (`ask_word` in rust/cli/src/ctx.rs).
String ctxHereWord(String id, List<Project> all) {
  final name = all.where((p) => p.id == id).firstOrNull?.name;
  if (name == null || name.startsWith('-') || !_plainWord.hasMatch(name)) return id;
  return all.where((p) => p.name == name).length > 1 ? id : name;
}

class CanvasEmpty extends StatelessWidget {
  const CanvasEmpty({super.key, required this.controller});
  final CanvasController controller;

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final w = context.phoneWords;
    final name = c.projectName;
    // A phone or a tablet has no terminal of its own to make a canvas in.
    final phone = c.touch;
    switch (c.status) {
      case CanvasStatus.finding || CanvasStatus.ready:
        return const Center(child: BusyMark(spinner: CircularProgressIndicator()));
      case CanvasStatus.empty:
        return CanvasPanel(title: w.canvasEmptyTitle(name), children: [
          CanvasWords(w.canvasEmptyAbout),
          CanvasWords(phone ? w.canvasEmptyOnPhone(name) : w.canvasEmptyOnComputer(name)),
          CanvasCommand(controller: c, command: 'rapp canvas new ${c.canvasDir ?? 'canvas/'}进度.canvas'),
          CanvasWords(w.canvasEmptyAfter),
          ?_examples(context, c),
        ]);
      case CanvasStatus.noRepo:
        return CanvasPanel(title: w.canvasNoRepoTitle(name), children: [
          CanvasWords(w.canvasNoRepoRun),
          CanvasCommand(controller: c, command: 'rapp ctx here ${ctxHereWord(c.project, c.index.projects())}'),
          CanvasWords(w.canvasNoRepoAfter),
          ?_examples(context, c),
        ]);
      case CanvasStatus.offline:
        final dev = c.device;
        return CanvasPanel(title: awayWords(dev == null ? null : c.deviceName(dev), w), children: [
          CanvasWords(w.canvasOfflineBody),
        ]);
    }
  }
}

/// The examples not deleted yet (SF-261214-05); null when none is left.
Widget? _examples(BuildContext context, CanvasController c) {
  final w = context.phoneWords;
  final all = c.examplesIn(w);
  if (all.isEmpty) return null;
  return Column(key: const Key('canvas-examples'), crossAxisAlignment: CrossAxisAlignment.stretch, children: [
    const SizedBox(height: 4),
    CanvasWords(w.canvasExamplesLead),
    for (final e in all) _ExampleRow(controller: c, example: e),
  ]);
}

/// One example: a tap opens it; 「删除」 and it does not come back.
class _ExampleRow extends StatelessWidget {
  const _ExampleRow({required this.controller, required this.example});
  final CanvasController controller;
  final CanvasExample example;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final text = Theme.of(context).textTheme;
    final w = context.phoneWords;
    return Container(
      margin: const EdgeInsets.only(bottom: 8),
      decoration: BoxDecoration(color: t.bg, border: t.frame()),
      child: Row(children: [
        Expanded(
          child: Material(
            type: MaterialType.transparency,
            child: InkWell(
              key: Key('canvas-example-${example.id}'),
              onTap: () => controller.openExample(example.id),
              child: Padding(
                padding: const EdgeInsets.fromLTRB(12, 8, 8, 8),
                child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
                  Row(children: [
                    Flexible(
                      child: Text(example.name,
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: text.bodyMedium?.copyWith(color: t.on, fontWeight: FontWeight.w600)),
                    ),
                    const SizedBox(width: 6),
                    Container(
                      padding: const EdgeInsets.symmetric(horizontal: 5),
                      decoration: BoxDecoration(border: t.frame(t.muted), borderRadius: BorderRadius.circular(t.r)),
                      child: Text(w.canvasExampleMark, style: text.bodySmall?.copyWith(color: t.muted)),
                    ),
                  ]),
                  const SizedBox(height: 2),
                  Text(example.about, style: text.bodySmall?.copyWith(color: t.muted)),
                ]),
              ),
            ),
          ),
        ),
        TextButton(
          key: Key('canvas-example-del-${example.id}'),
          onPressed: () => controller.deleteExample(example.id),
          child: Text(w.canvasExampleDelete, style: TextStyle(color: t.muted)),
        ),
      ]),
    );
  }
}

/// The framed panel in the middle of the page (also the page that says a web view is missing).
class CanvasPanel extends StatelessWidget {
  const CanvasPanel({super.key, required this.title, required this.children});
  final String title;
  final List<Widget> children;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Center(
      child: SingleChildScrollView(
        padding: const EdgeInsets.all(16),
        child: ConstrainedBox(
          constraints: const BoxConstraints(maxWidth: 560),
          child: Container(
            padding: const EdgeInsets.fromLTRB(28, 26, 28, 14),
            decoration: BoxDecoration(color: t.panel.first, border: t.frame()),
            child: Column(crossAxisAlignment: CrossAxisAlignment.start, mainAxisSize: MainAxisSize.min, children: [
              Text(title, style: Theme.of(context).textTheme.titleMedium?.copyWith(color: t.on, fontWeight: FontWeight.w600)),
              const SizedBox(height: 10),
              ...children,
            ]),
          ),
        ),
      ),
    );
  }
}

class CanvasWords extends StatelessWidget {
  const CanvasWords(this.words, {super.key});
  final String words;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(bottom: 12),
        child: Text(words,
            style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: RappTokens.of(context).text, height: 1.6)),
      );
}

/// A command to run, and 「复制」.
class CanvasCommand extends StatelessWidget {
  const CanvasCommand({super.key, required this.controller, required this.command});
  final CanvasController controller;
  final String command;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Container(
      margin: const EdgeInsets.only(bottom: 12),
      padding: const EdgeInsets.only(left: 12),
      decoration: BoxDecoration(color: t.bg, border: t.frame()),
      child: Row(children: [
        Expanded(
          child: SelectableText(command,
              style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.on, fontFamily: t.mono, fontFamilyFallback: t.monoFallback)),
        ),
        TextButton(
          key: const Key('canvas-copy-cmd'),
          onPressed: () => copyCanvasText(controller, command, context.commonWords),
          child: Text(context.commonWords.copy, style: TextStyle(color: t.muted)),
        ),
      ]),
    );
  }
}
