import 'package:flutter/material.dart';

import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import 'tokens.dart';

/// What the second line of a kept terminal's card adds once its device opened it again after it was taken away
/// (kept-restart spec §7): 「自动重开 12-18 08:02」, for a day; null for [restarted] 0, and after that.
String? restartedWord(int restarted, DateTime now) {
  if (restarted <= 0) return null;
  final at = DateTime.fromMillisecondsSinceEpoch(restarted * 1000);
  if (now.difference(at) > const Duration(hours: 24)) return null;
  String two(int n) => n.toString().padLeft(2, '0');
  return lookupUiAL10n(currentLanguage.locale)
      .keepMarkRestarted('${two(at.month)}-${two(at.day)} ${two(at.hour)}:${two(at.minute)}');
}

/// The word a terminal opened to stay carries (`rapp term open --keep`): one that is not among the 8 its opener may have
/// at work. A small framed word, as the Host's mark has, not a pin: a pin is what a starred card has.
class KeepMark extends StatelessWidget {
  const KeepMark({super.key});

  /// What the mark says, and what a screen reader says of it (in the app's language, for words made outside a widget).
  static String get word => lookupUiAL10n(currentLanguage.locale).keepMarkWord;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.labelSmall ?? const TextStyle(fontSize: 11);
    return Container(
      key: const Key('keep-mark'),
      padding: const EdgeInsets.symmetric(horizontal: 5),
      decoration: BoxDecoration(border: t.frame(t.muted), borderRadius: BorderRadius.circular(4)),
      child: Text(context.uiAWords.keepMarkWord, maxLines: 1, style: style.copyWith(color: t.muted, fontWeight: FontWeight.w600, height: 1.3)),
    );
  }
}

/// The word a terminal handed to its Host carries (adopt-term spec §2.1.4 第 3 条): its card stands under the Host's, and this
/// tells it from what the Host opened. The same framed word as [KeepMark].
class AdoptMark extends StatelessWidget {
  const AdoptMark({super.key});

  /// What the mark says, and what a screen reader says of it (in the app's language, for words made outside a widget).
  static String get word => lookupUiAL10n(currentLanguage.locale).keepMarkAdopted;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.labelSmall ?? const TextStyle(fontSize: 11);
    return Container(
      key: const Key('adopt-mark'),
      padding: const EdgeInsets.symmetric(horizontal: 5),
      decoration: BoxDecoration(border: t.frame(t.muted), borderRadius: BorderRadius.circular(4)),
      child: Text(context.uiAWords.keepMarkAdopted, maxLines: 1, style: style.copyWith(color: t.muted, fontWeight: FontWeight.w600, height: 1.3)),
    );
  }
}
