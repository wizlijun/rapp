import 'package:flutter/material.dart';

import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../l10n/words.dart';
import 'mark_frame.dart';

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
/// at work. A small framed word, as the Host's mark has; [compact]: a pin in the same frame (a starred card has a star).
class KeepMark extends StatelessWidget {
  const KeepMark({super.key, this.compact = false});
  final bool compact;

  /// What the mark says, and what a screen reader says of it (in the app's language, for words made outside a widget).
  static String get word => lookupUiAL10n(currentLanguage.locale).keepMarkWord;

  static const icon = Icons.push_pin_outlined;

  static double widthOf(BuildContext context) => FramedMark.widthOf(context, context.uiAWords.keepMarkWord);

  @override
  Widget build(BuildContext context) =>
      FramedMark(key: const Key('keep-mark'), word: context.uiAWords.keepMarkWord, icon: icon, compact: compact);
}

/// The word a terminal handed to its Host carries (adopt-term spec §2.1.4 第 3 条): its card stands under the Host's, and this
/// tells it from what the Host opened. The same framed word as [KeepMark]; [compact]: a raised hand.
class AdoptMark extends StatelessWidget {
  const AdoptMark({super.key, this.compact = false});
  final bool compact;

  /// What the mark says, and what a screen reader says of it (in the app's language, for words made outside a widget).
  static String get word => lookupUiAL10n(currentLanguage.locale).keepMarkAdopted;

  static const icon = Icons.back_hand_outlined;

  static double widthOf(BuildContext context) => FramedMark.widthOf(context, context.uiAWords.keepMarkAdopted);

  @override
  Widget build(BuildContext context) =>
      FramedMark(key: const Key('adopt-mark'), word: context.uiAWords.keepMarkAdopted, icon: icon, compact: compact);
}
