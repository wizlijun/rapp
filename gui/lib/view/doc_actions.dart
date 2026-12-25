// The actions on a document's page, defined once (reader-toolbar spec §3.1), and the one bar that shows them (§3.2): the
// Flutter viewer and the reader both take theirs from here. Which ones there are and what they do is the page's to say.
import 'package:flutter/material.dart';

import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../l10n/words.dart';
import '../ui/bar_icon.dart';
import '../ui/tokens.dart';

enum DocAction {
  back('back', Icons.chevron_left),
  outline('outline', Icons.toc),
  card('card', Icons.style_outlined),
  askCard('ask-card', Icons.auto_awesome_outlined),
  original('original', Icons.hd_outlined),
  refresh('refresh', Icons.refresh),
  notes('notes', Icons.sticky_note_2_outlined),
  share('share', Icons.ios_share),
  forward('forward', Icons.chevron_right),
  browser('browser', Icons.open_in_browser),
  outside('outside', Icons.open_in_new),
  fit('fit', Icons.fit_screen_outlined),
  look('look', Icons.palette_outlined),
  more('more', Icons.more_horiz),
  done('done', Icons.close);

  const DocAction(this.id, this.icon);
  final String id;
  final IconData icon;

  /// Its words: the tooltip, and its name to a screen reader. In a widget take [labelIn] with `context.phoneWords`.
  String get label => labelIn(phoneWordsNow);

  /// Its words in [w]'s language.
  String labelIn(PhoneL10n w) => switch (this) {
        DocAction.back => w.viewDocBack,
        DocAction.outline => w.viewDocOutline,
        DocAction.card => w.viewDocCard,
        DocAction.askCard => w.viewDocAskCard,
        DocAction.original => w.viewDocOriginal,
        DocAction.refresh => w.viewDocRefresh,
        DocAction.notes => w.viewDocNotes,
        DocAction.share => w.viewDocShare,
        DocAction.forward => w.viewDocForward,
        DocAction.browser => w.viewDocBrowser,
        DocAction.outside => w.viewDocOutside,
        DocAction.fit => w.viewDocFit,
        DocAction.look => w.viewDocLook,
        DocAction.more => w.viewDocMore,
        DocAction.done => w.viewDocDone,
      };

  Key get key => Key('doc-$id');
}

/// One action on the bar; [onTap] null: grey.
class DocBarItem {
  const DocBarItem(this.action, this.onTap, {this.count = 0});
  final DocAction action;
  final VoidCallback? onTap;

  /// Stands on the icon when there is any.
  final int count;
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

  Widget _button(BuildContext context, DocAction a, VoidCallback? onTap) =>
      barIcon(key: a.key, icon: a.icon, tip: a.labelIn(context.phoneWords), onTap: onTap);

  Widget _item(BuildContext context, DocBarItem i) {
    final button = _button(context, i.action, i.onTap);
    if (i.count == 0) return button;
    final t = RappTokens.of(context);
    return Stack(children: [
      button,
      Positioned(
        top: 6,
        right: 4,
        child: IgnorePointer(
          child: MediaQuery.withNoTextScaling(
            child: Text(i.count > 99 ? '99+' : '${i.count}',
                key: Key('doc-${i.action.id}-count'),
                style: TextStyle(color: t.accent, fontSize: 11, fontWeight: FontWeight.w700)),
          ),
        ),
      ),
    ]);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return Container(
      key: const Key('doc-bar'),
      height: topBarHeight,
      decoration: BoxDecoration(color: t.bg, border: Border(bottom: t.side())),
      child: Row(children: [
        _button(context, DocAction.back, onBack),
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
        for (final i in items) _item(context, i),
        if (onDone case final done?) _button(context, DocAction.done, done),
      ]),
    );
  }
}
