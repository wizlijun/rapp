import 'dart:async';

import 'package:clock/clock.dart';
import 'package:flutter/material.dart';

import 'tokens.dart';
import 'waits.dart';

/// How long it has waited: 「12 秒」; in minutes (「不到 1 分钟」「3 分钟」) when [minutes] (Paper).
String waitedFor(Duration d, {bool minutes = false}) {
  if (!minutes) return '${d.inSeconds} 秒';
  return d.inMinutes < 1 ? '不到 1 分钟' : '${d.inMinutes} 分钟';
}

/// The card over the stage while something slow is waited for (a new text terminal, a restore): a spinner, what it
/// is, on what, how many seconds so far and what else waits; then a failure's words for a few seconds. It takes no
/// taps and no keys: everything under it goes on working.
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
    _keepTicking();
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
    return IgnorePointer(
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
                    Text(waitedFor(clock.now().difference(first.started), minutes: t.eink), style: small),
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
              ],
            ),
          ),
        ),
      ),
    );
  }
}
