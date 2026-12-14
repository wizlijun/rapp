// The canvas page when there is no canvas to draw (canvas spec §15 acceptance 10, D32; plan C C15; mock 5): what a
// canvas is and the one command that makes one, where to run it; no repo; the repo device away; still looking.
import 'package:flutter/material.dart';

import '../ui/tokens.dart';
import 'canvas_controller.dart';
import 'canvas_report.dart' show copyCanvasText;

class CanvasEmpty extends StatelessWidget {
  const CanvasEmpty({super.key, required this.controller});
  final CanvasController controller;

  @override
  Widget build(BuildContext context) {
    final c = controller;
    final name = c.projectName;
    // A phone only looks (D17): it cannot drag, and it has no terminal of its own to make a canvas in.
    final phone = c.touch && !c.drag;
    switch (c.status) {
      case CanvasStatus.finding || CanvasStatus.ready:
        return const Center(child: BusyMark(spinner: CircularProgressIndicator()));
      case CanvasStatus.empty:
        return _Panel(title: '$name 还没有画布', children: [
          const _Words('画布把 Host 和你做完的事排成时间线和看板，点一张卡片就能看到当时的汇报。'),
          _Words(phone ? '手机上建不了。在一台有 $name 仓库的电脑上，进到仓库里运行：' : '在 $name 的仓库里打开终端，运行：'),
          _Command(controller: c, command: 'rapp canvas new ${c.canvasDir ?? 'canvas/'}进度.canvas'),
          const _Words('建好以后，这里会自动显示。'),
        ]);
      case CanvasStatus.noRepo:
        return _Panel(title: '找不到 $name 的仓库', children: [
          const _Words('在有这个仓库的电脑上，进到仓库里运行：'),
          _Command(controller: c, command: 'rapp ctx here $name'),
          const _Words('运行以后，这里会自动显示。'),
        ]);
      case CanvasStatus.offline:
        final dev = c.device;
        return _Panel(title: '${dev == null ? '有仓库的设备' : c.deviceName(dev)} 不在线', children: const [
          _Words('画布的文件在它上面。它上线以后，这里会自动显示。'),
        ]);
    }
  }
}

/// The framed panel in the middle of the page.
class _Panel extends StatelessWidget {
  const _Panel({required this.title, required this.children});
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

class _Words extends StatelessWidget {
  const _Words(this.words);
  final String words;

  @override
  Widget build(BuildContext context) => Padding(
        padding: const EdgeInsets.only(bottom: 12),
        child: Text(words,
            style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: RappTokens.of(context).text, height: 1.6)),
      );
}

/// A command to run, and 「复制」.
class _Command extends StatelessWidget {
  const _Command({required this.controller, required this.command});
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
          onPressed: () => copyCanvasText(controller, command),
          child: Text('复制', style: TextStyle(color: t.muted)),
        ),
      ]),
    );
  }
}
