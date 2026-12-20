// 常用语 (iOS): long-kept replies sent in one tap — the text, then Return — without touching the draft.
// Spec: docs/superpowers/specs/2026-11-22-rapp-ios-phrases-design.md.
import '../l10n/embed/embed_l10n.dart';
import '../l10n/language.dart';

/// One entry of the 常用语条: a [Phrase] or a StripCmd (strip_cmds.dart). Not sealed: StripCmd lives in another library.
abstract interface class StripItem {
  Map<String, Object?> toJson();
}

/// [all] with the items of kind [T] replaced by [items], in order (cmd-menu design): the slots [T] holds take [items] one
/// by one, slots left over are dropped (a delete removes the item from [all] itself), and any extra go right after [T]'s last slot (or at the end when [T] has none).
/// The other kind stays where it was. The 命令 and 常用语 pages edit their own kind of the one 常用语 doc through this.
List<StripItem> withKind<T extends StripItem>(List<StripItem> all, List<T> items) {
  final out = <StripItem>[];
  var k = 0;
  int? after;
  for (final it in all) {
    if (it is! T) {
      out.add(it);
    } else if (k < items.length) {
      out.add(items[k++]);
      after = out.length;
    }
  }
  out.insertAll(after ?? out.length, items.skip(k));
  return out;
}

/// One 常用语. [put] (放进输入框) appends it to the draft instead of sending. [id] names it for stars, counts and sync
/// (quick-row spec §9); it is not part of `==`, and QuickPrefs gives every phrase one.
class Phrase implements StripItem {
  const Phrase(this.text, {this.put = false, this.id});
  final String text;
  final bool put;
  final String? id;

  Phrase copyWith({String? text, bool? put}) => Phrase(text ?? this.text, put: put ?? this.put, id: id);

  Phrase withId(String id) => Phrase(text, put: put, id: id);

  @override
  Map<String, Object> toJson() => {'text': text, if (put) 'put': true, 'id': ?id};

  /// Null when [j] is not a phrase with a non-blank text. A blank or non-string id reads as none.
  static Phrase? fromJson(Object? j) {
    if (j is! Map) return null;
    final t = j['text'];
    if (t is! String || t.trim().isEmpty) return null;
    final id = j['id'];
    return Phrase(t, put: j['put'] == true, id: id is String && id.isNotEmpty ? id : null);
  }

  @override
  bool operator ==(Object other) => other is Phrase && other.text == text && other.put == put;

  @override
  int get hashCode => Object.hash(text, put);
}

/// The seven a fresh install starts with, after the six commands (strip-commands spec §7), in [l]: words the user
/// sends to the AI tool as they are, so each language has its own (i18n S5). A saved list is never rewritten to them.
List<Phrase> defaultPhrasesFor(AppLanguage l) {
  final w = lookupEmbedL10n(l.locale);
  return [
    Phrase(w.phrasesDefaultContinue),
    Phrase(w.phrasesDefaultYourCall),
    Phrase(w.phrasesDefaultProgress),
    Phrase(w.phrasesDefaultFinishAll),
    Phrase(w.phrasesDefaultPlanFirst),
    Phrase(w.phrasesDefaultRunTests),
    Phrase(w.phrasesDefaultCommitPush),
  ];
}

/// The default phrases in the app's current language ([currentLanguage]): what a fresh install and 恢复默认 take.
List<Phrase> get defaultPhrases => defaultPhrasesFor(currentLanguage);

/// Every language's default phrases, for what must know a default whatever the language it was made in (the fixed
/// ids of quick_prefs.dart).
List<Phrase> get allDefaultPhrases => [for (final l in AppLanguage.values) ...defaultPhrasesFor(l)];

/// A second tap inside this window after a send is ignored (spec §4.3).
const phraseRepeatWindow = Duration(seconds: 1);

/// How long a sent chip shows its green ✓.
const phraseTickTime = Duration(milliseconds: 800);

/// How long the reason for a refused tap stays on the strip.
const phraseHintTime = Duration(seconds: 2);

/// The strip's height inside the key bar: the 30-point chips and the 6-point gap to the keys.
const phraseStripChip = 30.0;
const phraseStripGap = 6.0;
const phraseStripHeight = phraseStripChip + phraseStripGap;
