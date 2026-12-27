/// The reply area of the phone's focus card (V1c Task 11): allow / deny, numbered options, review points, done.
/// Tokens only. Sends go through [PhoneReplies]; nothing here opens a view.
library;

import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/alert_marks.dart';
import '../ui/command_fold.dart';
import '../ui/tokens.dart';
import '../user_input.dart';
import 'home_model.dart';
import 'hold_button.dart';
import 'phone_voice.dart';
import 'replies.dart';
import 'reply_model.dart';
import 'widgets.dart';

class ReplyActions extends StatelessWidget {
  const ReplyActions({
    super.key,
    required this.item,
    required this.reply,
    required this.replies,
    this.voice,
    this.onGotIt,
    this.onGoLook,
    this.words,
  });

  /// The plain pair's words where the question is put as a chat (round-table spec §5.4, sketches 04, 06, 11): 「不要」
  /// 「好」 instead of the card's 「拒绝」「允许」. A tool's own words (「允许一次」, its own buttons) stay: they say more.
  final ({String no, String yes})? words;
  final HomeItem item;
  final CardReply reply;
  final PhoneReplies replies;

  /// The hold-to-talk button for [label]; null when there is no microphone or recogniser (V6).
  final Widget Function(String label, ReplyVoiceUse use)? voice;

  /// 「知道了」 of a done card; null disables it.
  final VoidCallback? onGotIt;

  /// 「进去看」 beside a failed outcome.
  final VoidCallback? onGoLook;

  /// The card under the finger: a swap voids a press.
  Object get _arm => (item.id, reply.seq);

  Future<void> _keys(List<String> keys, String word, {bool plan = false, String? text}) async {
    final t = reply.target;
    if (t == null) return;
    final sent = await replies.keys(item.id, t, reply.seq, keys, doneWord: word, text: text);
    final eid = item.pointsEid;
    if (plan && eid != null && sent) replies.markEid(eid);
  }

  @override
  Widget build(BuildContext context) {
    return ListenableBuilder(listenable: replies, builder: (context, _) => _build(context));
  }

  Widget _build(BuildContext context) {
    final t = RappTokens.of(context);
    final w = context.phoneWords, common = context.commonWords;
    final style = Theme.of(context).textTheme.bodyMedium!;
    final outcome = replies.outcomeOf(item.id);
    final mono = t.monoOf(style.copyWith(color: t.text));
    final children = <Widget>[];

    switch (reply.kind) {
      case ReplyKind.approve:
        if (reply.plain != null) {
          children.add(Text(reply.plain!, style: style.copyWith(color: t.text, fontWeight: FontWeight.w700)));
          children.add(const SizedBox(height: 8));
        }
        if (reply.quote != null) {
          children.add(Text(reply.quote!, style: mono.copyWith(fontSize: style.fontSize), maxLines: reply.quoteAll ? null : 6, overflow: reply.quoteAll ? null : TextOverflow.ellipsis));
          children.add(const SizedBox(height: 12));
        }
        if (reply.risk != null) {
          children.add(_Stripe(word: reply.risk!.word, why: reply.risk!.why));
          children.add(const SizedBox(height: 12));
        }
        if (reply.note != null) {
          children.add(Text(reply.note!, style: style.copyWith(color: t.muted)));
          children.add(const SizedBox(height: 12));
        }
        if (reply.fold case final f?) {
          children.add(CommandFold(
              key: ValueKey(('command-fold', item.id, reply.seq)),
              command: f.command,
              open: f.open,
              more: f.more,
              fontSize: style.fontSize));
          children.add(const SizedBox(height: 12));
        }
      case ReplyKind.review:
        final pts = item.points ?? const <String>[];
        for (var i = 0; i < pts.length; i++) {
          children.add(Padding(
            padding: const EdgeInsets.only(bottom: 8),
            child: Row(crossAxisAlignment: CrossAxisAlignment.start, children: [
              SizedBox(width: 24, child: Text('${i + 1}', style: mono.copyWith(fontSize: style.fontSize))),
              Expanded(child: Text(pts[i], maxLines: 2, overflow: TextOverflow.ellipsis, style: style.copyWith(color: t.text))),
            ]),
          ));
        }
        children.add(Padding(
          padding: const EdgeInsets.only(bottom: 12),
          child: Text(item.pointsBy == PointsBy.rule ? w.replySourceRule : w.replySourceAgent, style: style.copyWith(color: t.muted)),
        ));
      case ReplyKind.options:
      case ReplyKind.done:
      case ReplyKind.none:
        break;
    }

    if (outcome != null) {
      children.add(_outcome(context, outcome, style, t));
      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: children);
    }

    switch (reply.kind) {
      case ReplyKind.approve:
        if (reply.buttons.isNotEmpty) {
          children.add(_own(context, reply.buttons));
          break;
        }
        if (reply.denySays && reply.allow != null && reply.deny != null) {
          final (allow, deny) = (reply.allow!, reply.deny!);
          children.add(_SaysNo(
            armKey: _arm,
            denyWord: words?.no,
            allowWord: reply.allowWord ?? common.allowOnce,
            risky: reply.risk != null,
            onDeny: (said) => _keys(deny, w.replyDenied, text: said.trim().isEmpty ? null : said.trim()),
            onAllow: () => _keys(allow, w.replyAllowed),
          ));
          break;
        }
        final deny = reply.deny;
        final allow = reply.allow;
        if (allow == null && deny != null) {
          final refuse = PhoneHoldButton(label: words?.no ?? common.deny, armKey: _arm, onSend: () => _keys(deny, w.replyDenied));
          children.add(onGoLook == null ? refuse : _pair(refuse, PhoneButton(label: w.replyGoIn, primary: true, tall: true, onPressed: onGoLook)));
          break;
        }
        children.add(_pair(
          deny == null
              ? null
              : PhoneHoldButton(label: words?.no ?? common.deny, armKey: _arm, onSend: () => _keys(deny, w.replyDenied)),
          PhoneHoldButton(
            label: words?.yes ?? w.replyAllow,
            armKey: _arm,
            primary: true,
            risky: reply.risk != null,
            onSend: allow == null ? null : () => _keys(allow, w.replyAllowed),
          ),
        ));
      case ReplyKind.options:
        for (var i = 0; i < reply.options.length; i++) {
          if (i > 0) children.add(const SizedBox(height: 12));
          final keys = reply.optionKeys(i);
          children.add(PhoneHoldButton(
            label: reply.options[i],
            armKey: _arm,
            leading: Text('${i + 1}', style: mono.copyWith(fontWeight: FontWeight.w600)),
            onSend: () => _keys(keys, w.replyAnswered('${i + 1}')),
          ));
        }
        // No 「说一句」 here: Enter on the question picks its first item, and a free answer is not probed yet.
      case ReplyKind.review:
        final ok = reply.planOk;
        children.add(_pair(
          voice?.call(w.replyRevise, ReplyVoiceUse.revise),
          PhoneHoldButton(
            label: w.replyApprove,
            armKey: _arm,
            primary: true,
            onSend: ok == null ? null : () => _keys(ok, w.replyApproved, plan: true),
          ),
        ));
      case ReplyKind.done:
        children.add(_pair(
          voice?.call(w.replySay, ReplyVoiceUse.say),
          PhoneButton(label: w.replyGotIt, primary: true, tall: true, onPressed: onGotIt),
        ));
      case ReplyKind.none:
        break;
    }
    // Under the yes: the same, and this kind from then on, for the session or the project (approve-tier spec §3.9).
    if (reply.kind == ReplyKind.approve) {
      for (final b in reply.tiers) {
        children.add(const SizedBox(height: 12));
        children.add(PhoneHoldButton(key: ValueKey(('tier', b.keys.first)), label: b.label, armKey: _arm, onSend: () => _keys(b.keys, b.word)));
      }
    }
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: children);
  }

  /// The program's own buttons: in a row as long as they fit, else with the last (the first of the program) on top.
  Widget _own(BuildContext context, List<ReplyButton> buttons) {
    final row = buttons.length <= 3 && buttons.every((b) => b.label.length <= 6);
    final all = <Widget>[
      for (final b in buttons)
        PhoneHoldButton(
          key: ValueKey(b.label),
          label: b.label,
          armKey: _arm,
          primary: b.primary,
          risky: b.risky,
          settles: b.settles,
          dense: buttons.length > 2,
          onSend: () => _keys(b.keys, b.word),
        ),
      if (buttons.length == 1 && onGoLook != null)
        PhoneButton(label: context.phoneWords.replyGoIn, primary: true, tall: true, onPressed: onGoLook),
    ];
    if (!row) {
      return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
        for (final (i, b) in all.reversed.indexed) ...[if (i > 0) const SizedBox(height: 12), b],
      ]);
    }
    return IntrinsicHeight(
      child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
        for (final (i, b) in all.indexed) ...[if (i > 0) const SizedBox(width: 12), Expanded(child: b)],
      ]),
    );
  }

  Widget _pair(Widget? left, Widget right) => left == null
      ? right
      : IntrinsicHeight(
          child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
            Expanded(child: left),
            const SizedBox(width: 12),
            Expanded(child: right),
          ]),
        );

  Widget _outcome(BuildContext context, ReplyOutcome o, TextStyle style, RappTokens t) {
    final word = Container(
      constraints: const BoxConstraints(minHeight: phonePrimaryTap),
      alignment: Alignment.centerLeft,
      child: o.failed
          ? alertText(context, o.word, key: const Key('reply-failed'), style: style.copyWith(fontWeight: FontWeight.w600))
          : Text(o.word, style: style.copyWith(color: t.text, fontWeight: FontWeight.w600)),
    );
    if (!o.failed || onGoLook == null) return word;
    return Row(children: [
      Expanded(child: word),
      const SizedBox(width: 12),
      PhoneButton(label: context.phoneWords.replyGoIn, tall: true, onPressed: onGoLook),
    ]);
  }
}

/// 「拒绝」 with a sentence for the one who asked, and 「允许这一次」 (or the card's own word): a card of rapp
/// (exec-permission spec §4.7).
class _SaysNo extends StatefulWidget {
  const _SaysNo(
      {required this.armKey, required this.allowWord, required this.risky, required this.onDeny, required this.onAllow, this.denyWord});
  final Object armKey;
  final String? denyWord;
  final String allowWord;
  final bool risky;
  final void Function(String said) onDeny;
  final VoidCallback onAllow;

  @override
  State<_SaysNo> createState() => _SaysNoState();
}

class _SaysNoState extends State<_SaysNo> {
  final _said = TextEditingController();

  @override
  void dispose() {
    _said.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    return Column(crossAxisAlignment: CrossAxisAlignment.stretch, mainAxisSize: MainAxisSize.min, children: [
      TextField(
        key: const Key('rapp-said'),
        controller: _said,
        maxLength: 200,
        decoration: InputDecoration(hintText: context.phoneWords.replyDenyHint, counterText: ''),
        // On-screen keyboard typing: no key event, so the app lock's idle count hears of it here.
        onChanged: (_) => userInput(),
      ),
      const SizedBox(height: 12),
      IntrinsicHeight(
        child: Row(crossAxisAlignment: CrossAxisAlignment.stretch, children: [
          Expanded(child: PhoneHoldButton(label: widget.denyWord ?? context.commonWords.deny, armKey: widget.armKey, onSend: () => widget.onDeny(_said.text))),
          const SizedBox(width: 12),
          Expanded(
            child: PhoneHoldButton(label: widget.allowWord, armKey: widget.armKey, primary: true, risky: widget.risky, onSend: widget.onAllow),
          ),
        ]),
      ),
    ]);
  }
}

/// The 撤不回 line: a stripe of `warn` at two opacities, a `warn` border, the triangle, the word and the reason.
class _Stripe extends StatelessWidget {
  const _Stripe({required this.word, required this.why});
  final String word, why;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium!;
    return CustomPaint(
      // Paper: no see-through stripes (the painter draws nothing); the warn frame is 3 px instead.
      painter: _StripePainter(t.warn, bare: t.eink),
      child: Container(
        constraints: const BoxConstraints(minHeight: phoneTap),
        padding: const EdgeInsets.symmetric(horizontal: 12, vertical: 8),
        decoration: BoxDecoration(
            border: t.eink ? Border.all(color: t.warn, width: 3) : Border.all(color: t.warn), borderRadius: BorderRadius.circular(t.r)),
        child: Row(children: [
          Text('△', style: style.copyWith(color: t.warn, fontWeight: FontWeight.w700)),
          const SizedBox(width: 8),
          Text(word, style: style.copyWith(color: t.text, fontWeight: FontWeight.w700)),
          const SizedBox(width: 8),
          Expanded(child: Text(why, style: style.copyWith(color: t.text))),
        ]),
      ),
    );
  }
}

class _StripePainter extends CustomPainter {
  const _StripePainter(this.color, {this.bare = false});
  final Color color;

  /// Paper: nothing see-through, so nothing at all.
  final bool bare;

  @override
  void paint(Canvas canvas, Size size) {
    if (bare) return;
    canvas.save();
    canvas.clipRect(Offset.zero & size);
    canvas.drawRect(Offset.zero & size, Paint()..color = color.withValues(alpha: 0.10));
    final p = Paint()..color = color.withValues(alpha: 0.22);
    const w = 8.0, gap = 16.0;
    for (var x = -size.height; x < size.width; x += w + gap) {
      canvas.drawPath(
        Path()
          ..moveTo(x, size.height)
          ..lineTo(x + w, size.height)
          ..lineTo(x + w + size.height, 0)
          ..lineTo(x + size.height, 0)
          ..close(),
        p,
      );
    }
    canvas.restore();
  }

  @override
  bool shouldRepaint(_StripePainter old) => old.color != color || old.bare != bare;
}
