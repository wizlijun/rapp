/// The phone home's reply button (V1c Task 9): fires on release, not on press. Tokens only.
library;

import 'dart:async';

import 'package:flutter/material.dart';

import '../ui/tokens.dart';
import 'widgets.dart';
import '../l10n/words.dart';
import '../l10n/phone/phone_l10n.dart';

/// The armed button's words in Chinese, as a widget test without the delegates shows them. The button itself reads
/// its words from the context.
String get holdConfirmLabel => lookupPhoneL10n(const Locale('zh')).holdConfirm;
const holdSettleFor = Duration(milliseconds: 600);

/// Press shows the pressed look; sending happens on release over the button. Sliding off before release cancels,
/// a different [armKey] under the finger voids the press (C6), and a [risky] reply needs a second release within
/// [confirmFor] (C10).
class PhoneHoldButton extends StatefulWidget {
  const PhoneHoldButton({
    super.key,
    required this.label,
    required this.armKey,
    required this.onSend,
    this.primary = false,
    this.risky = false,
    this.leading,
    this.dense = false,
    this.settles = false,
    this.confirmFor = const Duration(seconds: 3),
  });
  final String label;

  /// What the card under the finger is. A change while pressed voids the press and any pending confirm.
  final Object armKey;
  final VoidCallback? onSend;
  final bool primary;
  final bool risky;
  final Widget? leading;

  /// Less room beside the label, for three in a row.
  final bool dense;

  /// No press counts for [holdSettleFor] after the button or its [armKey] is new: the tap was meant for what was there.
  final bool settles;
  final Duration confirmFor;

  @override
  State<PhoneHoldButton> createState() => _PhoneHoldButtonState();
}

class _PhoneHoldButtonState extends State<PhoneHoldButton> {
  /// The pointer of the live press; null when none (or voided). [_pressed] is only the look.
  int? _pointer;
  bool _pressed = false;
  bool _armed = false;
  Timer? _timer;

  /// Runs while a button that [PhoneHoldButton.settles] is new.
  Timer? _new;

  @override
  void initState() {
    super.initState();
    _settle();
  }

  void _settle() {
    _new?.cancel();
    _new = widget.settles ? Timer(holdSettleFor, () {}) : null;
  }

  @override
  void didUpdateWidget(PhoneHoldButton old) {
    super.didUpdateWidget(old);
    if (old.armKey != widget.armKey) _settle();
    if (old.armKey != widget.armKey || (old.onSend == null) != (widget.onSend == null)) {
      _endPress();
      _disarm();
    }
    if (widget.onSend == null || !widget.risky) _disarm();
  }

  @override
  void dispose() {
    _timer?.cancel();
    _new?.cancel();
    super.dispose();
  }

  void _disarm() {
    _timer?.cancel();
    _timer = null;
    _armed = false;
  }

  bool _inside(Offset local) {
    final size = context.size;
    return size != null && (Offset.zero & size).contains(local);
  }

  void _fire() {
    final send = widget.onSend;
    if (send == null) return;
    if (widget.risky && !_armed) {
      setState(() => _armed = true);
      _timer?.cancel();
      _timer = Timer(widget.confirmFor, () {
        if (mounted) setState(_disarm);
      });
      return;
    }
    if (_armed) setState(_disarm);
    send();
  }

  void _down(PointerDownEvent e) {
    if (!mounted || _pointer != null || widget.onSend == null || (_new?.isActive ?? false)) return;
    setState(() {
      _pointer = e.pointer;
      _pressed = true;
    });
  }

  void _move(PointerMoveEvent e) {
    if (!mounted || e.pointer != _pointer) return;
    final inside = _inside(e.localPosition);
    if (inside != _pressed) setState(() => _pressed = inside);
  }

  void _up(PointerUpEvent e) {
    if (!mounted || e.pointer != _pointer) return;
    final inside = _pressed && _inside(e.localPosition);
    setState(_endPress);
    if (inside) {
      _fire();
    } else if (_armed) {
      setState(_disarm);
    }
  }

  void _cancel(PointerCancelEvent e) {
    if (!mounted || e.pointer != _pointer) return;
    setState(() {
      _endPress();
      _disarm();
    });
  }

  void _endPress() {
    _pointer = null;
    _pressed = false;
  }

  void _semanticTap() => _fire();

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final style = Theme.of(context).textTheme.bodyMedium;
    final enabled = widget.onSend != null;
    final text = _armed ? context.phoneWords.holdConfirm : widget.label;
    Color bg;
    Color fg;
    Color border;
    if (_pressed) {
      bg = t.accent;
      fg = t.accentInk;
      border = t.accent;
    } else if (_armed) {
      // Paper: white with a 3 px red frame and red words (no pale fill).
      bg = t.eink ? t.bg : t.tint;
      fg = t.accent;
      border = t.accent;
    } else if (widget.primary) {
      bg = t.text;
      fg = t.bg;
      border = t.text;
    } else {
      bg = t.raise.first;
      fg = t.text;
      border = t.line;
    }
    // Paper draws nothing faded: an off button is grey words in a grey frame.
    final off = t.eink && !enabled;
    if (off) {
      bg = t.bg;
      fg = t.muted;
      border = t.muted;
    }
    return Opacity(
      opacity: enabled || t.eink ? 1 : 0.4,
      child: Semantics(
        button: true,
        enabled: enabled,
        label: text,
        excludeSemantics: true,
        onTap: enabled ? _semanticTap : null,
        child: Listener(
          behavior: HitTestBehavior.opaque,
          onPointerDown: _down,
          onPointerMove: _move,
          onPointerUp: _up,
          onPointerCancel: _cancel,
          child: Container(
            key: const Key('hold-box'),
            constraints: const BoxConstraints(minHeight: phonePrimaryTap),
            padding: EdgeInsets.symmetric(horizontal: widget.dense ? 4 : 16, vertical: 8),
            decoration: BoxDecoration(color: bg, borderRadius: BorderRadius.circular(t.r), border: t.eink && _armed && !off ? Border.all(color: border, width: 3) : t.frame(border)),
            child: Row(
              mainAxisAlignment: MainAxisAlignment.center,
              children: [
                if (widget.leading != null) ...[widget.leading!, const SizedBox(width: 8)],
                Flexible(
                  child: Text(text, textAlign: TextAlign.center, softWrap: true, style: style?.copyWith(color: fg, fontWeight: FontWeight.w600)),
                ),
              ],
            ),
          ),
        ),
      ),
    );
  }
}
