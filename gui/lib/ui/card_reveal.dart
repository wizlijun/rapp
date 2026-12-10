// 跳到一张卡 (host-card spec §5): the card asked for scrolls into view and its edge lights up for about a second.
import 'dart:async';

import 'package:flutter/scheduler.dart';
import 'package:flutter/widgets.dart';

import 'tokens.dart';

/// Wraps the card known as [cardKey]. When [revealing] (MainState.revealing) names it, the next frame scrolls it into
/// view and lights its edge for [flashFor], then clears [revealing]. With reduced motion it only jumps there.
class CardReveal extends StatefulWidget {
  const CardReveal({super.key, required this.cardKey, required this.revealing, required this.child});
  final String cardKey;
  final ValueNotifier<String?> revealing;
  final Widget child;

  static const flashFor = Duration(seconds: 1);
  static const scrollFor = Duration(milliseconds: 250);

  @override
  State<CardReveal> createState() => _CardRevealState();
}

class _CardRevealState extends State<CardReveal> {
  bool _lit = false;
  bool _pending = false;
  Timer? _out;

  @override
  void initState() {
    super.initState();
    widget.revealing.addListener(_check);
    _check();
  }

  @override
  void didUpdateWidget(CardReveal old) {
    super.didUpdateWidget(old);
    if (old.revealing != widget.revealing) {
      old.revealing.removeListener(_check);
      widget.revealing.addListener(_check);
    }
    _check();
  }

  @override
  void dispose() {
    widget.revealing.removeListener(_check);
    _out?.cancel();
    super.dispose();
  }

  void _check() {
    if (_pending || widget.revealing.value != widget.cardKey) return;
    _pending = true;
    // After the frame that lays it out (a column that was folded opens in it).
    SchedulerBinding.instance.addPostFrameCallback((_) => _reveal());
    SchedulerBinding.instance.ensureVisualUpdate();
  }

  void _reveal() {
    _pending = false;
    if (!mounted || widget.revealing.value != widget.cardKey) return;
    widget.revealing.value = null;
    final still = MediaQuery.disableAnimationsOf(context);
    Scrollable.ensureVisible(context, alignment: .2, duration: still ? Duration.zero : CardReveal.scrollFor);
    if (still) return;
    setState(() => _lit = true);
    _out?.cancel();
    _out = Timer(CardReveal.flashFor, () {
      if (mounted) setState(() => _lit = false);
    });
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final still = MediaQuery.disableAnimationsOf(context);
    return AnimatedContainer(
      duration: still ? Duration.zero : const Duration(milliseconds: 200),
      foregroundDecoration: BoxDecoration(
        borderRadius: BorderRadius.circular(t.r),
        border: Border.all(color: _lit ? t.on : t.on.withValues(alpha: 0), width: 2),
      ),
      child: widget.child,
    );
  }
}
