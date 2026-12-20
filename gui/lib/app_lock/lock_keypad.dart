import 'package:flutter/material.dart';

import '../l10n/words.dart';
import '../ui/tokens.dart';

/// The on-screen number pad of the lock screen (phones and tablets only): 1–9, then ⌫ 0 ✓, and 「ABC」 under it for
/// the system's full keyboard. [enabled] false (a wait, a check out) dims every key and takes no taps.
class LockKeypad extends StatelessWidget {
  const LockKeypad({
    super.key,
    required this.phone,
    required this.onDigit,
    required this.onDelete,
    required this.onDone,
    required this.onLetters,
    this.enabled = true,
  });

  /// The narrow layout (a phone held upright).
  final bool phone;
  final ValueChanged<String> onDigit;
  final VoidCallback onDelete, onDone, onLetters;
  final bool enabled;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final words = context.pagesWords;
    final (w, h, gap) = phone ? (106.0, 76.0, 12.0) : (100.0, 86.0, 10.0);
    Widget row(List<Widget> keys) => Row(
      mainAxisSize: MainAxisSize.min,
      children: [
        for (var i = 0; i < keys.length; i++) ...[
          if (i > 0) SizedBox(width: gap),
          SizedBox(width: w, height: h, child: keys[i]),
        ],
      ],
    );
    // Paper draws nothing see-through: an off pad is grey keys in grey frames instead of faded.
    final off = t.eink && !enabled;
    Widget digit(String d) => _Key(onTap: () => onDigit(d), off: off, child: Text(d));
    final rows = [
      for (final r in const [
        ['1', '2', '3'],
        ['4', '5', '6'],
        ['7', '8', '9'],
      ])
        row([for (final d in r) digit(d)]),
      row([
        _Key(
          fn: true,
          onTap: onDelete,
          off: off,
          label: words.keypadDelete,
          child: const Icon(Icons.backspace_outlined, size: 30),
        ),
        digit('0'),
        _Key(
          fn: true,
          onTap: onDone,
          off: off,
          label: words.keypadDone,
          child: Text('✓', style: TextStyle(color: off ? t.muted : t.on, fontSize: 36)),
        ),
      ]),
    ];
    return Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        Opacity(
          opacity: enabled || t.eink ? 1 : .22,
          child: IgnorePointer(
            ignoring: !enabled,
            child: Column(
              mainAxisSize: MainAxisSize.min,
              children: [
                for (var i = 0; i < rows.length; i++) ...[
                  if (i > 0) SizedBox(height: gap),
                  rows[i],
                ],
              ],
            ),
          ),
        ),
        SizedBox(height: phone ? 6 : 2),
        LockLink('ABC', onTap: onLetters, underline: false),
      ],
    );
  }
}

/// One key: a framed box that lights up while pressed; [fn] keys (⌫ ✓) have no frame.
class _Key extends StatefulWidget {
  const _Key({
    required this.onTap,
    required this.child,
    this.fn = false,
    this.off = false,
    this.label,
  });

  final VoidCallback onTap;
  final Widget child;
  final bool fn;

  /// Paper's off pad: grey words in a grey frame.
  final bool off;
  final String? label;

  @override
  State<_Key> createState() => _KeyState();
}

class _KeyState extends State<_Key> {
  bool _down = false;

  void _press(bool down) {
    if (_down != down) setState(() => _down = down);
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final hit = _down && !widget.fn;
    return Semantics(
      button: true,
      label: widget.label,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTapDown: (_) => _press(true),
        onTapUp: (_) => _press(false),
        onTapCancel: () => _press(false),
        onTap: widget.onTap,
        child: DecoratedBox(
          decoration: widget.fn
              ? const BoxDecoration()
              : BoxDecoration(
                  color: hit ? t.pickFill : t.fade(t.bg, .8),
                  border: Border.all(color: t.eink ? (widget.off ? t.muted : t.text) : (hit ? t.on : t.line), width: 2),
                  borderRadius: BorderRadius.circular(t.r),
                  boxShadow: hit
                      ? t.shadows([
                          BoxShadow(
                            color: t.on.withValues(alpha: .6),
                            blurRadius: 22,
                          ),
                        ])
                      : null,
                ),
          child: Center(
            child: IconTheme.merge(
              data: IconThemeData(color: t.eink && hit ? t.pickInk : t.muted),
              child: DefaultTextStyle.merge(
                style: t.monoOf(
                  TextStyle(fontSize: 34, color: widget.off ? t.muted : (hit ? t.pickInk : t.text), shadows: t.textGlow),
                ),
                child: widget.child,
              ),
            ),
          ),
        ),
      ),
    );
  }
}

/// A text button under the field or the pad (「忘了密码」「清除并退出」「ABC」「123」).
class LockLink extends StatelessWidget {
  const LockLink(
    this.text, {
    super.key,
    required this.onTap,
    this.underline = true,
  });

  final String text;
  final VoidCallback? onTap;
  final bool underline;

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    return MouseRegion(
      cursor: SystemMouseCursors.click,
      child: GestureDetector(
        behavior: HitTestBehavior.opaque,
        onTap: onTap,
        child: SizedBox(
          height: 48,
          child: Padding(
            padding: const EdgeInsets.symmetric(horizontal: 18),
            child: Center(
              widthFactor: 1,
              child: Text(
                text,
                style: t.monoOf(
                  TextStyle(
                    fontSize: 16,
                    color: t.muted,
                    shadows: t.textGlow,
                    decoration: underline ? TextDecoration.underline : null,
                    decorationColor: t.muted,
                  ),
                ),
              ),
            ),
          ),
        ),
      ),
    );
  }
}
