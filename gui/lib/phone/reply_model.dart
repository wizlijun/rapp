import 'dart:ui' show Locale;

import '../embed/strip_tools.dart';
import '../hub_client.dart' show TermAsk, TermPs, TermRow, TermTier;
import '../l10n/common/common_l10n.dart';
import '../l10n/phone/phone_l10n.dart';
import '../l10n/phone/phone_now.dart';
import '../ui/main_state.dart' show DeviceProbe;
import '../ui/rapp_card.dart';
import 'home_model.dart';
import 'reply_table.dart';

/// Whether device [id] can answer a session without a view (its `apps` capabilities carry `reply`).
bool deviceCanReply(Map<String, DeviceProbe> probes, String id) => probes[id]?.apps?.capabilities?['reply'] == true;

enum ReplyKind { approve, options, review, done, none }

/// The session a reply goes to: device id and terminal id.
class ReplyTarget {
  const ReplyTarget(this.device, this.term);
  final String device, term;

  @override
  bool operator ==(Object other) => other is ReplyTarget && other.device == device && other.term == term;

  @override
  int get hashCode => Object.hash(device, term);
}

/// One button of a request as the program shows it: the [word] says that its [keys] went.
class ReplyButton {
  const ReplyButton(this.label, this.keys, this.word, {this.primary = false, this.risky = false, this.settles = false});
  final String label, word;
  final List<String> keys;

  /// [risky]: needs a second tap.
  /// [settles]: it comes up where another button was, and takes no tap in its first moment.
  final bool primary, risky, settles;
}

/// Which buttons a phone card gets, and the keys behind them.
class CardReply {
  const CardReply(this.kind,
      {this.target,
      this.seq,
      this.allow,
      this.deny,
      this.buttons = const [],
      this.options = const [],
      this.planOk,
      this.planRevise,
      this.plain,
      this.risk,
      this.quote,
      this.quoteAll = false,
      this.fold,
      this.note,
      this.voice = false,
      this.denySays = false,
      this.lasting = false,
      this.allowWord,
      this.tiers = const []});

  const CardReply.none() : this(ReplyKind.none);

  final ReplyKind kind;
  final ReplyTarget? target;
  final int? seq;
  final List<String>? allow, deny;

  /// The program's own buttons, left to right, in place of [allow] and [deny].
  final List<ReplyButton> buttons;

  /// Option labels, in the order the program shows them.
  final List<String> options;
  final List<String>? planOk, planRevise;
  final String? plain;
  final ({String word, String why})? risk;
  final String? quote;

  /// The quote is shown to its end, however long: it is what 「允许」 allows.
  final bool quoteAll;

  /// A plain card of rapp: the command folded under the headline, used instead of [quote].
  final ({String command, bool open, List<String> more})? fold;

  /// What to know before pressing, above the buttons.
  final String? note;
  final bool voice;

  /// A no may carry a sentence for the one who asked (a card of rapp).
  final bool denySays;

  /// The yes holds from now on (「信任这个目录吗」), not just this once.
  final bool lasting;

  /// What 「允许」 says, where the card says it (a card of rapp's `ask`: 「允许使用」, 「允许发送」); null: the usual word.
  final String? allowWord;

  /// Beside 「允许」: let the question through, and the same kind from then on, in this session or in this project
  /// (approve-tier spec §3.9). Only where the device says it may be.
  final List<ReplyButton> tiers;

  /// This, with [lines] added to [note].
  CardReply withNotes(List<String> lines) => lines.isEmpty
      ? this
      : CardReply(kind,
          target: target,
          seq: seq,
          allow: allow,
          deny: deny,
          buttons: buttons,
          options: options,
          planOk: planOk,
          planRevise: planRevise,
          plain: plain,
          risk: risk,
          quote: quote,
          quoteAll: quoteAll,
          fold: fold,
          note: [?note, ...lines].join('\n'),
          voice: voice,
          denySays: denySays,
          lasting: lasting,
          allowWord: allowWord,
          tiers: tiers);

  /// This, with no sentence on the no (the round table on a phone, iOS round-table spec §11): typed words go only
  /// through `say`, never onto the box. Every button stays.
  CardReply withoutWords() => !denySays
      ? this
      : CardReply(kind,
          target: target,
          seq: seq,
          allow: allow,
          deny: deny,
          buttons: buttons,
          options: options,
          planOk: planOk,
          planRevise: planRevise,
          plain: plain,
          risk: risk,
          quote: quote,
          quoteAll: quoteAll,
          fold: fold,
          note: note,
          voice: voice,
          lasting: lasting,
          allowWord: allowWord,
          tiers: tiers);

  /// The keys that pick option [index] (0-based): the program numbers them from 1.
  List<String> optionKeys(int index) => ['${index + 1}'];
}

/// Decides the reply buttons of [item]. Only a waiting or done terminal card with a row on a device that can answer
/// without a view gets any; everything else is go-look only. [words]: null for the language the app shows now.
CardReply replyOf(HomeItem item, {required TermRow? row, required bool deviceReply, PhoneL10n? words}) {
  if (item.kind != HomeKind.waiting && item.kind != HomeKind.done) return const CardReply.none();
  final parts = item.id.split('\n');
  if (parts.length != 3 || parts[0] != 'term' || row == null) return const CardReply.none();
  final target = ReplyTarget(parts[1], parts[2]);
  if (item.kind == HomeKind.done) {
    if (!row.reply || !deviceReply) return const CardReply.none();
    return CardReply(ReplyKind.done, target: target, seq: row.ps?.seq, voice: true);
  }
  return replyOfRow(target, row, deviceReply: deviceReply, points: item.points, words: words);
}

/// The buttons of the question [row] of [target] waits on, for anywhere it is answered (the phone's card, the desktop's
/// 「需要你」 row): none unless the device can answer without a view. [points]: a plan's review points, without which a
/// plan gets none. [words]: null for the language the app shows now.
CardReply replyOfRow(ReplyTarget target, TermRow row, {required bool deviceReply, List<String>? points, PhoneL10n? words}) {
  if (!row.reply || !deviceReply) return const CardReply.none();
  final w = words ?? phoneWordsNow;
  final seq = row.ps?.seq;
  if (row.ps?.app == 'rapp') return _rapp(target, seq, row, w);
  return _ofTool(points, row, target, seq, w).withNotes(noteLines(row.notes));
}

/// A card of rapp (exec-permission spec §4.7): what a terminal asks to run, allowed once or not, by a person only.
CardReply _rapp(ReplyTarget target, int? seq, TermRow row, PhoneL10n w) {
  final c = row.card;
  return CardReply(ReplyKind.approve,
      target: target,
      seq: seq,
      allow: rappAllowKeys,
      deny: rappDenyKeys,
      plain: c?.headline(row.ps?.msg) ?? row.ps?.msg,
      quote: c?.plain == true && row.ps?.ask != null ? null : (c?.askText(row.ps?.ask?.text) ?? row.ps?.ask?.text),
      quoteAll: true,
      fold: c?.plain == true && row.ps?.ask != null
          ? (command: row.ps?.ask?.text ?? '', open: rappFoldOpen(c!), more: rappFoldMore(c))
          : null,
      risk: c?.neverLabelWord == null ? null : (word: w.replyAlwaysAsk, why: c!.neverLabelWord!),
      note: rappCardLines(row).join('\n'),
      denySays: true,
      allowWord: c?.allowWord);
}

CardReply _ofTool(List<String>? points, TermRow row, ReplyTarget target, int? seq, PhoneL10n w) {
  final tool = toolOf(row);
  if (tool?.id == 'opencode') return _opencode(target, row.ps!, w, row.tier);
  if (tool?.id == 'codex' && row.ps?.kind == 'permission' && row.ps?.ask?.kind == 'command') return _codex(target, seq, row.ps!.ask!, w, row.tier);
  if (tool?.id == 'gemini') return _gemini(target, row.ps!, w);
  if (tool?.id == 'dsh') {
    return row.ps?.kind == 'permission' && row.ps?.ask?.kind == 'command' ? _dsh(target, seq, row.ps!.ask!, w, row.tier) : const CardReply.none();
  }
  final keys = toolKeysOf(tool);
  if (tool == null || keys == null) return const CardReply.none();
  if (tool.id == 'claude-code' && row.ps?.kind == 'permission' && row.ps?.msg == trustFolderMsg) return _trustFolder(target, seq, w);
  final ask = parseAsk(tool, row.ps?.kind, row.ps?.msg ?? '');
  switch (ask) {
    case AskApprove a:
      final allow = keys.allow;
      if (allow == null) return const CardReply.none();
      final deny = keys.deny ?? denyKeysFor(tool, row.ps?.msg ?? '');
      final risk = _risk(a.target, w);
      return CardReply(ReplyKind.approve,
          target: target,
          seq: seq,
          allow: allow,
          deny: deny.isEmpty ? null : deny,
          plain: plainWords(a.target, words: w) ?? plainWordsForTool(a.tool, words: w),
          risk: risk,
          quote: a.target,
          tiers: _tiers(row.tier, w, risky: risk != null));
    case AskOptions o:
      if (!keys.options) return const CardReply.none();
      return CardReply(ReplyKind.options, target: target, seq: seq, options: o.options);
    case AskPlan _:
      if (keys.planOk == null || keys.planRevise == null || points == null || points.isEmpty) {
        return const CardReply.none();
      }
      return CardReply(ReplyKind.review, target: target, seq: seq, planOk: keys.planOk, planRevise: keys.planRevise);
    case null:
      return const CardReply.none();
  }
}

/// Codex's request to run a command, read off its screen by the device (measured with 0.172.0): `y` runs it once, Esc
/// refuses and ends Codex's turn. A command that may go on gets no 「允许」.
CardReply _codex(ReplyTarget target, int? seq, TermAsk ask, PhoneL10n w, TermTier? tier) => CardReply(ReplyKind.approve,
    target: target,
    seq: seq,
    allow: ask.whole ? const ['y'] : null,
    deny: const ['Esc'],
    plain: ask.text.contains('\n') ? null : plainWords(ask.text, words: w) ?? plainWordsForTool('Bash', words: w),
    risk: _risk(ask.text, w),
    quote: ask.text,
    quoteAll: true,
    note: ask.whole ? null : w.replyMaybeCut,
    tiers: ask.whole ? _tiers(tier, w, risky: _risk(ask.text, w) != null) : const []);

/// dsh-tui's request, read off its screen by the device (measured with 0.3.0-rc.3): `a` allows it once, `r` refuses it.
/// The box has no 「总是允许」. A command that may go on, or another tool's request, gets no 「允许」. Its questions move
/// with the arrows, not digits: they are answered in the session.
CardReply _dsh(ReplyTarget target, int? seq, TermAsk ask, PhoneL10n w, TermTier? tier) => CardReply(ReplyKind.approve,
    target: target,
    seq: seq,
    allow: ask.whole ? const ['a'] : null,
    deny: const ['r'],
    plain: ask.text.contains('\n') ? null : plainWords(ask.text, words: w) ?? plainWordsForTool('Bash', words: w),
    risk: _risk(ask.text, w),
    quote: ask.text,
    quoteAll: true,
    note: ask.whole ? null : w.replyMaybeCut,
    tiers: ask.whole ? _tiers(tier, w, risky: _risk(ask.text, w) != null) : const []);

/// Gemini CLI's box, read off its screen by the device (measured with 0.74.1): `1` allows it once (Enter may sit on
/// 「以后都允许」), Esc refuses and ends its turn. Only a command read whole gets 「允许」. A change to a file is looked at in
/// the session, and so are its choices that last longer than once: what they let through from now on is not on its
/// screen. One question with its answers gets them.
CardReply _gemini(ReplyTarget target, TermPs ps, PhoneL10n w) {
  final ask = ps.ask;
  if (ps.state != 'blocked' || ask == null) return const CardReply.none();
  switch (ask.kind) {
    case 'command' || 'edit':
      final command = ask.kind == 'command';
      final sure = command && ask.whole;
      return CardReply(ReplyKind.approve,
          target: target,
          seq: ps.seq,
          allow: sure ? const ['1'] : null,
          deny: const ['Esc'],
          plain: command
              ? (ask.text.contains('\n') ? null : plainWords(ask.text, words: w) ?? plainWordsForTool('Bash', words: w))
              : plainWordsForTool('Edit', words: w),
          risk: command ? _unwrapped(ask.text).map((c) => _risk(c, w)).nonNulls.firstOrNull : null,
          quote: ask.text,
          quoteAll: true,
          note: sure ? null : (command ? w.replyMaybeCut : w.replyEditGoIn));
    case 'question' when ask.options.length > 1 && ask.whole:
      return CardReply(ReplyKind.options, target: target, seq: ps.seq, options: ask.options);
    default:
      return const CardReply.none();
  }
}

/// What Claude Code reports while it asks 「信任这个目录吗」 at its start (measured with 2.1.340).
const trustFolderMsg = 'trust this folder';

/// 「信任这个目录吗」: the box opens on 「No, exit」, so 允许 moves down to 「Yes, I trust this folder」 and presses Enter;
/// 拒绝 is Esc, and Claude Code quits.
CardReply _trustFolder(ReplyTarget target, int? seq, PhoneL10n w) => CardReply(ReplyKind.approve,
    target: target,
    seq: seq,
    allow: const ['Down', 'Enter'],
    deny: const ['Esc'],
    plain: w.replyTrustFolder,
    note: w.replyTrustDenyNote,
    lasting: true);

/// Not a key: the device looks at the screen again and presses Enter only when that allows, once, what the card shows.
const _allowOnce = ['Opencode-Allow-Once'];
/// Esc, and the Enter a subagent's request needs after it.
const _reject = ['Opencode-Reject'];

/// With the button's own label behind it: the device moves the focus there, looks again, and only then presses Enter.
const _press = 'Opencode-Press:';
const _always = 'Always allow';

/// The shared words (拒绝, 总是允许) in the language of [w].
CommonL10n _common(PhoneL10n w) => lookupCommonL10n(Locale(w.localeName));

/// A button of the box. One that is not known here has its own words (the label read off the remote screen, as it
/// is). 「总是允许」 only shows what it would allow.
ReplyButton _button(String label, PhoneL10n w, {required bool risky}) => switch (label) {
      'Reject' => ReplyButton(_common(w).deny, _reject, w.replyDenied),
      _always => ReplyButton(_common(w).alwaysAllow, const ['$_press$_always'], w.replyCheckingScope),
      // The key rapp sends for its own allow-once, so that the audit counts it as one (exec-permission p2 spec §5.0).
      'Allow once' => ReplyButton(w.replyAllowOnce, _allowOnce, w.replyAllowed, primary: true, risky: risky),
      _ => ReplyButton(label, ['$_press$label'], w.replyPressed(label), risky: risky),
    };

/// OpenCode's buttons come from what the device read off its screen, never from its message.
CardReply _opencode(ReplyTarget target, TermPs ps, PhoneL10n w, TermTier? tier) {
  final ask = ps.ask;
  if (ps.state != 'blocked' || ask == null) return const CardReply.none();
  switch (ask.kind) {
    case 'command' || 'edit':
      final command = ask.kind == 'command';
      final sure = command && ask.whole;
      final risk = command ? _unwrapped(ask.text).map((c) => _risk(c, w)).nonNulls.firstOrNull : null;
      return CardReply(ReplyKind.approve,
          target: target,
          seq: ps.seq,
          buttons: sure ? [for (final b in ask.buttons.reversed) _button(b, w, risky: risk != null)] : const [],
          allow: sure ? _allowOnce : null,
          deny: _reject,
          plain: command ? (ask.text.contains('\n') ? null : plainWords(ask.text, words: w)) : plainWordsForTool('Edit', words: w),
          risk: risk,
          quote: ask.text,
          quoteAll: true,
          note: sure ? w.replyDenyAllNote : '${command ? w.replyCutNote : w.replyEditNote}\n${w.replyDenyAllNote}',
          tiers: sure ? _tiers(tier, w, risky: risk != null) : const []);
    case 'scope':
      final of = ask.of;
      final risk =
          !ask.whole ? null : [...ask.text.split('\n'), if (of != null) ..._unwrapped(of)].map((c) => _risk(c, w)).nonNulls.firstOrNull;
      return CardReply(ReplyKind.approve,
          target: target,
          seq: ps.seq,
          buttons: [
            ReplyButton(w.replyBack, const ['Opencode-Back'], w.replyWentBack),
            if (ask.whole)
              ReplyButton(w.replyConfirmAlways, const ['$_press$_always'], w.replyAllowed, primary: true, risky: risk != null, settles: true),
          ],
          plain: ask.whole ? w.replyNeverAskInProject : null,
          risk: risk,
          quote: ask.whole ? ask.text : null,
          quoteAll: true,
          note: !ask.whole ? w.replyScopeNote : (of == null ? null : w.replyRunsNow(of)));
    case 'question' when ask.options.length > 1:
      return CardReply(ReplyKind.options, target: target, seq: ps.seq, options: ask.options);
    default:
      return const CardReply.none();
  }
}

/// Every command [text] may be: the box wraps between words and inside them, and that looks like a line of its own.
/// A text that can be allowed has at most 5 rows.
Iterable<String> _unwrapped(String text) {
  var out = [''];
  for (final (i, row) in text.split('\n').take(6).indexed) {
    out = [
      for (final o in out)
        for (final join in i == 0 ? const [''] : const ['\n', ' ', '']) '$o$join$row',
    ];
  }
  return out;
}

/// The keys of approve-tier (spec §3.6): not keys, the device lets the question through and keeps a rule.
const tierSessionKeys = ['Rapp-Allow-Session'];
const tierProjectKeys = ['Rapp-Allow-Project'];

/// 「这个会话都允许」 and, where the device names the project, 「在 `project` 里都允许」 (approve-tier spec §3.9): only where the
/// device says the question may be let through beyond once. What the card warns cannot be undone gets none here either.
List<ReplyButton> _tiers(TermTier? tier, PhoneL10n w, {required bool risky}) {
  if (tier == null || risky) return const [];
  return [
    ReplyButton(w.replyAllowSession, tierSessionKeys, w.replyAllowedSession),
    if (tier.project case final p?) ReplyButton(w.replyAllowProject(p), tierProjectKeys, w.replyAllowedProject(p)),
  ];
}

/// The card's warning: the label is always 撤不回, the reason comes from the table.
({String word, String why})? _risk(String command, PhoneL10n w) {
  final r = riskOf(command, words: w);
  return r == null ? null : (word: w.replyCantUndo, why: r.why);
}
