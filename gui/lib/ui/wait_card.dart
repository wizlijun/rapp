import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../l10n/ui_m/ui_m_l10n.dart';
import '../l10n/ui_m/ui_m_words.dart';
import '../l10n/words.dart';
import 'tokens.dart';
import 'waits.dart';

/// How long it has waited: 「12 秒」; in minutes (「不到 1 分钟」「3 分钟」) when [minutes] (Paper).
String waitedFor(Duration d, {bool minutes = false, UiML10n? words}) {
  final w = words ?? uiMNow;
  if (!minutes) return w.waitCardSeconds(d.inSeconds);
  return d.inMinutes < 1 ? w.waitCardUnderMinute : w.waitCardMinutes(d.inMinutes);
}

/// The card over the stage while something slow is waited for (a new text terminal, a restore): a spinner, what it
/// is, on what, how many seconds so far and what else waits; then a failure's words for a few seconds. Its only taps
/// are its buttons: 「取消」 (「取消 N 个」 for queued ones) while a wait can be given up, which Esc presses too, and a
/// failure's next steps (SF-261213-33). Without buttons it takes no taps: everything under it goes on working.
class WaitCard extends StatefulWidget {
  const WaitCard({super.key, required this.waits});
  final Waits waits;

  @override
  State<WaitCard> createState() => _WaitCardState();
}

class _WaitCardState extends State<WaitCard> {
  Timer? _tick;

  /// Paper: the time so far is in minutes and ticks once a minute (an e-ink screen redraws slowly).
  bool _eink = false;

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final eink = RappTokens.of(context).eink;
    if (eink != _eink) {
      _eink = eink;
      _tick?.cancel();
      _tick = null;
      _keepTicking();
    }
  }

  @override
  void initState() {
    super.initState();
    widget.waits.addListener(_changed);
    HardwareKeyboard.instance.addHandler(_key);
    _keepTicking();
  }

  /// Esc is 取消 while a wait that can be given up is on the card; any other key, or Esc then, goes on as ever.
  bool _key(KeyEvent e) {
    if (e is! KeyDownEvent || e.logicalKey != LogicalKeyboardKey.escape) return false;
    final w = widget.waits;
    if (w.shown.isEmpty || w.cancellable == 0) return false;
    w.cancelAll();
    return true;
  }

  @override
  void didUpdateWidget(WaitCard old) {
    super.didUpdateWidget(old);
    if (old.waits != widget.waits) {
      old.waits.removeListener(_changed);
      widget.waits.addListener(_changed);
      _keepTicking();
    }
  }

  @override
  void dispose() {
    widget.waits.removeListener(_changed);
    HardwareKeyboard.instance.removeHandler(_key);
    _tick?.cancel();
    super.dispose();
  }

  void _changed() {
    _keepTicking();
    setState(() {});
  }

  /// The seconds tick only while something is shown, including on a card built anew mid-wait.
  void _keepTicking() {
    if (widget.waits.shown.isEmpty) {
      _tick?.cancel();
      _tick = null;
    } else {
      _tick ??= Timer.periodic(Duration(seconds: _eink ? 60 : 1), (_) => setState(() {}));
    }
  }

  @override
  Widget build(BuildContext context) {
    final w = widget.waits;
    final shown = w.shown;
    final outcome = w.outcome;
    if (shown.isEmpty && outcome == null) return const SizedBox.shrink();
    final t = RappTokens.of(context);
    final first = shown.firstOrNull;
    final more = w.moreLine;
    final small = TextStyle(color: t.muted, fontSize: 14);
    final cancels = first == null ? 0 : w.cancellable;
    final actions = outcome?.actions ?? const <WaitAction>[];
    final buttons = cancels > 0 || actions.isNotEmpty;
    return IgnorePointer(
      ignoring: !buttons,
      child: Align(
        alignment: const Alignment(0, -0.5),
        child: ConstrainedBox(
          constraints: const BoxConstraints(minWidth: 360, maxWidth: 560),
          child: Container(
            key: const Key('wait-card'),
            padding: const EdgeInsets.symmetric(horizontal: 20, vertical: 16),
            decoration: t.floatBox(),
            child: Column(
              mainAxisSize: MainAxisSize.min,
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                if (outcome != null)
                  Text(
                    outcome.text,
                    maxLines: 3,
                    overflow: TextOverflow.ellipsis,
                    style: TextStyle(color: outcome.asks ? t.warn : t.text, fontSize: 16, height: 1.4),
                  ),
                if (outcome != null && first != null) const SizedBox(height: 12),
                if (first != null)
                  Row(mainAxisSize: MainAxisSize.min, children: [
                    BusyMark(spinner: SizedBox.square(dimension: 22, child: CircularProgressIndicator(strokeWidth: 2.5, color: t.on))),
                    const SizedBox(width: 12),
                    Flexible(
                      child: Text(first.what, maxLines: 1, overflow: TextOverflow.ellipsis, style: TextStyle(color: t.text, fontSize: 18)),
                    ),
                    const SizedBox(width: 16),
                    Text(waitedFor(clock.now().difference(first.started), minutes: t.eink, words: context.uiMWords), style: small),
                  ]),
                if (first?.detail case final d?)
                  Padding(
                    padding: const EdgeInsets.only(left: 34, top: 4),
                    child: Text(d, maxLines: 1, overflow: TextOverflow.ellipsis, style: small),
                  ),
                if (more != null)
                  Padding(
                    padding: EdgeInsets.only(left: first == null ? 0 : 34, top: 4),
                    child: Text(more, maxLines: 1, overflow: TextOverflow.ellipsis, style: small),
                  ),
                if (cancels > 0)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: Align(
                      alignment: Alignment.centerRight,
                      child: TextButton(
                        key: const Key('wait-cancel'),
                        onPressed: () => w.cancelAll(),
                        child: Text(cancels > 1 ? context.uiMWords.waitCardCancelCount(cancels) : context.commonWords.cancel),
                      ),
                    ),
                  ),
                if (actions.isNotEmpty)
                  Padding(
                    padding: const EdgeInsets.only(top: 8),
                    child: Wrap(spacing: 8, children: [
                      for (final a in actions)
                        TextButton(
                          key: Key('wait-action-${a.label}'),
                          onPressed: () {
                            w.dismissOutcome();
                            a.run(context);
                          },
                          child: Text(a.label),
                        ),
                    ]),
                  ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
