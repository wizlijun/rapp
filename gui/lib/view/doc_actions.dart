// The actions on a document's page, defined once (reader-toolbar spec §3.1), and the one bar that shows them (§3.2): the
// Flutter viewer and the reader both take theirs from here. Which ones there are and what they do is the page's to say.
import 'package:flutter/material.dart';

import '../ui/bar_icon.dart';
import '../ui/tokens.dart';

enum DocAction {
  back('back', Icons.chevron_left, '返回'),
  outline('outline', Icons.toc, '大纲'),
  card('card', Icons.style_outlined, '卡片'),
  askCard('ask-card', Icons.auto_awesome_outlined, '生成卡片'),
  original('original', Icons.hd_outlined, '原图'),
  share('share', Icons.ios_share, '分享'),
  forward('forward', Icons.chevron_right, '前进'),
  browser('browser', Icons.open_in_browser, '在浏览器打开'),
  fit('fit', Icons.fit_screen_outlined, '适合窗口'),
  look('look', Icons.palette_outlined, '外观'),
  done('done', Icons.close, '完成');

  const DocAction(this.id, this.icon, this.label);
  final String id;
  final IconData icon;

  /// Its words: the tooltip, and its name to a screen reader.
  final String label;

  Key get key => Key('doc-$id');
}

/// One action on the bar; [onTap] null: grey.
class DocBarItem {
  const DocBarItem(this.action, this.onTap);
  final DocAction action;
  final VoidCallback? onTap;
}

/// The bar over a document: as high as the main window's TopBar, on its ground, with its line below. 返回 on the left, the
/// name, then [items] in their order, and 「完成」 at the right end when there is [onDone].
class DocBar extends StatelessWidget {
  const DocBar({super.key, required this.title, this.titleChild, required this.onBack, required this.items, this.onDone});

  final String title;

  /// Drawn in place of [title]'s words when given (the canvas's name with its ▾).
  final Widget? titleChild;
  final VoidCallback? onBack;
  final List<DocBarItem> items;

  /// Closes the whole browser (built-in browser spec §16, 4); null: no 「完成」.
  final VoidCallback? onDone;

  Widget _button(DocAction a, VoidCallback? onTap) => barIcon(key: a.key, icon: a.icon, tip: a.label, onTap: onTap);

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Container(
      key: const Key('doc-bar'),
      height: topBarHeight,
      decoration: BoxDecoration(color: t.bg, border: Border(bottom: t.side())),
      child: Row(children: [
        _button(DocAction.back, onBack),
        Expanded(
          child: MediaQuery.withClampedTextScaling(
            maxScaleFactor: 1.3,
            child: titleChild ??
                Text(title,
                    maxLines: 1,
                    overflow: TextOverflow.ellipsis,
                    style: Theme.of(context).textTheme.bodyMedium?.copyWith(color: t.text, fontWeight: FontWeight.w600)),
          ),
        ),
        for (final i in items) _button(i.action, i.onTap),
        if (onDone case final done?) _button(DocAction.done, done),
      ]),
    );
  }
}
