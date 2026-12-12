import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../hub_client.dart';
import '../ui/tokens.dart';
import 'app_lock.dart';
import 'first_run.dart';
import 'lock_keypad.dart';

/// How long the doors take to part when the lock opens: none when the system asks for less motion.
Duration unlockDuration(BuildContext context) =>
    MediaQuery.disableAnimationsOf(context) ? Duration.zero : const Duration(milliseconds: 800);

const _ease = Cubic(.2, .8, .2, 1);

/// Puts the lock screen over [child] while [lock] is blocked: [child] then takes no taps and no focus. Sits above the
/// Navigator, so nothing in it needs an Overlay.
class LockGate extends StatelessWidget {
  const LockGate({super.key, required this.lock, required this.child, this.onForgot, this.onWipe});

  final AppLock lock;
  final Widget child;

  /// 「忘了密码」 and 「清除并退出」 / 「清除本机数据」: the wipe flow is not here.
  final VoidCallback? onForgot, onWipe;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
        listenable: lock,
        child: child,
        builder: (context, child) {
          final blocked = lock.blocked;
          return Stack(
            fit: StackFit.expand,
            children: [
              ExcludeFocus(excluding: blocked, child: IgnorePointer(ignoring: blocked, child: child)),
              _Cover(lock: lock, blocked: blocked, onForgot: onForgot, onWipe: onWipe),
            ],
          );
        },
      );
}

/// The lock screen while blocked; the parting doors for a moment after.
class _Cover extends StatefulWidget {
  const _Cover({required this.lock, required this.blocked, this.onForgot, this.onWipe});

  final AppLock lock;
  final bool blocked;
  final VoidCallback? onForgot, onWipe;

  @override
  State<_Cover> createState() => _CoverState();
}

class _CoverState extends State<_Cover> with SingleTickerProviderStateMixin {
  late final AnimationController _doors;

  @override
  void initState() {
    super.initState();
    _doors = AnimationController(vsync: this);
  }

  @override
  void didUpdateWidget(_Cover old) {
    super.didUpdateWidget(old);
    if (widget.blocked) {
      _doors.value = 0;
    } else if (old.blocked) {
      final d = unlockDuration(context);
      if (d > Duration.zero) {
        _doors.duration = d;
        _doors.forward(from: 0);
      }
    }
  }

  @override
  void dispose() {
    _doors.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    if (widget.blocked) return LockScreen(lock: widget.lock, onForgot: widget.onForgot, onWipe: widget.onWipe);
    return AnimatedBuilder(
      animation: _doors,
      builder: (context, _) {
        if (!_doors.isAnimating) return const SizedBox.shrink();
        final t = RappTokens.of(context);
        final v = const Cubic(.7, 0, .2, 1).transform(_doors.value);
        Widget door(bool top) => FractionalTranslation(
              translation: Offset(0, top ? -1.01 * v : 1.01 * v),
              child: DecoratedBox(
                decoration: BoxDecoration(
                  color: t.bg,
                  border: top ? Border(bottom: BorderSide(color: t.on, width: 2)) : Border(top: BorderSide(color: t.on, width: 2)),
                ),
              ),
            );
        return IgnorePointer(
          key: const ValueKey('lock-doors'),
          child: Column(children: [Expanded(child: door(true)), Expanded(child: door(false))]),
        );
      },
    );
  }
}

/// The lock screen: the first-run question, the password, a wait, or an unreadable lock. Everything it shows comes
/// from [lock]; [onForgot] and [onWipe] hand over to the wipe flow.
class LockScreen extends StatefulWidget {
  const LockScreen({super.key, required this.lock, this.onForgot, this.onWipe});

  final AppLock lock;
  final VoidCallback? onForgot, onWipe;

  @override
  State<LockScreen> createState() => _LockScreenState();
}

class _LockScreenState extends State<LockScreen> {
  String? _note;
  Timer? _tick;
  bool _asking = false;

  AppLock get _lock => widget.lock;

  @override
  void initState() {
    super.initState();
    _lock.addListener(_changed);
    _syncTick();
  }

  @override
  void didUpdateWidget(LockScreen old) {
    super.didUpdateWidget(old);
    if (!identical(old.lock, _lock)) {
      old.lock.removeListener(_changed);
      _lock.addListener(_changed);
      _syncTick();
    }
  }

  @override
  void dispose() {
    _tick?.cancel();
    _lock.removeListener(_changed);
    super.dispose();
  }

  void _changed() {
    _syncTick();
    if (mounted) setState(() {});
  }

  void _syncTick() {
    if (_lock.waitLeft > 0) {
      _tick ??= Timer.periodic(const Duration(seconds: 1), (_) => _onTick());
    } else {
      _tick?.cancel();
      _tick = null;
    }
  }

  /// One second of a wait gone; at 0 the hub says what comes next.
  void _onTick() {
    if (_lock.waitLeft == 0) {
      _tick?.cancel();
      _tick = null;
      _note = null;
      if (!_asking) {
        _asking = true;
        _lock.refresh().whenComplete(() => _asking = false);
      }
    }
    if (mounted) setState(() {});
  }

  Future<bool> _submit(String pin) async {
    final LockChecked r;
    try {
      r = await _lock.submit(pin);
    } on HubException {
      return false;
    }
    if (mounted) setState(() => _note = r.result == 'wrong' ? '密码不对，再试一次' : null);
    return r.result == 'wrong' || r.result == 'waiting';
  }

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final s = _lock.status;
    final Widget body;
    if (s == null) {
      body = const SizedBox.expand();
    } else if (_lock.firstRun) {
      body = FirstRun(lock: _lock);
    } else if (s.state == 'broken') {
      body = PinInput(
        key: const ValueKey('broken'),
        touch: false,
        enabled: false,
        prompt: '锁的记录读不出来了',
        note: '锁的记录读不出来了',
        links: [LockLink('清除本机数据', onTap: widget.onWipe)],
        onSubmit: (_) async => false,
      );
    } else {
      final left = _lock.waitLeft;
      final public = s.public || s.owner == 'public';
      body = PinInput(
        key: const ValueKey('pin'),
        touch: _lock.touch,
        enabled: left == 0 && _lock.wipe == null,
        prompt: '输入密码',
        note: left > 0 ? '输错太多次，$left 秒后再试' : _note,
        drain: left > 0 && _lock.waitTotal > 0 ? left / _lock.waitTotal : null,
        links: [
          LockLink('忘了密码', onTap: widget.onForgot),
          if (public) LockLink('清除并退出', onTap: widget.onWipe),
        ],
        onSubmit: _submit,
      );
    }
    return Material(
      color: t.bg,
      child: Stack(fit: StackFit.expand, children: [_Wall(tint: t.tint), body]),
    );
  }
}

/// The backdrop: a few faint patches of the theme's tint, nothing of the app.
class _Wall extends StatelessWidget {
  const _Wall({required this.tint});

  final Color tint;

  @override
  Widget build(BuildContext context) => IgnorePointer(
        child: Stack(
          fit: StackFit.expand,
          children: [
            for (final (x, y, r) in const [(-.52, -.44, .7), (.56, -.56, .7), (.16, .68, .8)])
              DecoratedBox(
                decoration: BoxDecoration(
                  gradient: RadialGradient(center: Alignment(x, y), radius: r, colors: [tint, tint.withValues(alpha: 0)]),
                ),
              ),
          ],
        ),
      );
}

enum _Keys { digits, letters, none }

const _imeConfig = TextInputConfiguration(
  inputType: TextInputType.visiblePassword,
  obscureText: true,
  autocorrect: false,
  enableSuggestions: false,
  smartQuotesType: SmartQuotesType.disabled,
  smartDashesType: SmartDashesType.disabled,
  textCapitalization: TextCapitalization.none,
  inputAction: TextInputAction.done,
  keyboardAppearance: Brightness.dark,
);

/// The most characters a password can have; a longer one is never typed in.
const _maxRunes = 20;

/// A password typed into the lock's framed field: dots as it is typed, Enter or 「✓」 hands it to [onSubmit].
/// Characters come from a real keyboard through its own [Focus] (no TextField: there is no Overlay up here); on
/// [touch] devices also from the on-screen number pad, or from the system keyboard after 「ABC」. A real key folds
/// the pad away; a tap on the field brings it back.
class PinInput extends StatefulWidget {
  const PinInput({
    super.key,
    required this.touch,
    required this.prompt,
    required this.onSubmit,
    this.note,
    this.keepPrompt = false,
    this.enabled = true,
    this.drain,
    this.links = const [],
  });

  final bool touch;

  /// What the empty field says.
  final String prompt;

  /// Said instead of [prompt], in the warning colour, while the field is empty (a wrong password, a wait).
  final String? note;

  /// Shows [prompt] above the field while typing, where the dots took its place.
  final bool keepPrompt;

  /// False: nothing can be typed or sent (a wait, an unreadable lock).
  final bool enabled;

  /// How much of the wait is left, 0–1: a red bar under the field. Null: no bar.
  final double? drain;

  /// Text buttons under the field.
  final List<Widget> links;

  /// Gets the typed password and answers whether it was refused (the field shakes). Must not throw. The field is
  /// emptied once it answers; nothing more is sent until then.
  final Future<bool> Function(String pin) onSubmit;

  @override
  State<PinInput> createState() => _PinInputState();
}

class _PinInputState extends State<PinInput> with TextInputClient, TickerProviderStateMixin {
  final _focus = FocusNode(debugLabel: 'lock');
  String _typed = '';
  bool _busy = false;
  late _Keys _keys = widget.touch ? _Keys.digits : _Keys.none;
  _Keys _lastKeys = _Keys.digits;
  TextInputConnection? _ime;
  late final AnimationController _flow, _shake;

  @override
  void initState() {
    super.initState();
    _flow = AnimationController(vsync: this, duration: const Duration(milliseconds: 3200));
    _shake = AnimationController(vsync: this, duration: const Duration(milliseconds: 400));
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (mounted) _focus.requestFocus();
    });
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    if (MediaQuery.disableAnimationsOf(context)) {
      _flow.stop();
    } else if (!_flow.isAnimating) {
      _flow.repeat();
    }
  }

  @override
  void didUpdateWidget(PinInput old) {
    super.didUpdateWidget(old);
    if (old.enabled && !widget.enabled) {
      _typed = ''; // rebuilt right after this
      _ime?.setEditingState(_value);
    }
  }

  @override
  void dispose() {
    _ime?.close();
    _ime = null;
    _flow.dispose();
    _shake.dispose();
    _focus.dispose();
    super.dispose();
  }

  bool get _canType => widget.enabled && !_busy;

  TextEditingValue get _value => TextEditingValue(text: _typed, selection: TextSelection.collapsed(offset: _typed.length));

  void _setTyped(String s) {
    final runes = s.runes;
    final next = runes.length > _maxRunes ? String.fromCharCodes(runes.take(_maxRunes)) : s;
    if (mounted) setState(() => _typed = next);
    _ime?.setEditingState(_value);
  }

  void _append(String s) {
    if (_canType) _setTyped(_typed + s);
  }

  void _delete() {
    if (!_canType || _typed.isEmpty) return;
    final runes = _typed.runes.toList();
    _setTyped(String.fromCharCodes(runes.take(runes.length - 1)));
  }

  Future<void> _submit() async {
    if (!_canType || _typed.isEmpty) return;
    final pin = _typed;
    setState(() => _busy = true);
    final refused = await widget.onSubmit(pin);
    if (!mounted) return;
    setState(() => _busy = false);
    _setTyped('');
    if (refused && !MediaQuery.disableAnimationsOf(context)) _shake.forward(from: 0);
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    if (e is KeyUpEvent) return KeyEventResult.handled;
    final hw = HardwareKeyboard.instance;
    if (hw.isMetaPressed || hw.isControlPressed) return KeyEventResult.ignored; // the app's own shortcuts
    if (widget.touch && _keys == _Keys.digits) setState(() => _keys = _Keys.none); // a real keyboard: the pad steps aside
    final k = e.logicalKey;
    if (k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.numpadEnter) {
      if (e is KeyDownEvent) _submit();
    } else if (k == LogicalKeyboardKey.backspace) {
      _delete();
    } else if (e.character case final ch? when ch.isNotEmpty && ch.runes.every((c) => c >= 0x20 && c != 0x7f)) {
      _append(ch);
    }
    return KeyEventResult.handled;
  }

  // ---- the system keyboard (after 「ABC」)

  void _letters() {
    setState(() => _keys = _lastKeys = _Keys.letters);
    _ime ??= TextInput.attach(this, _imeConfig);
    _ime!
      ..show()
      ..setEditingState(_value);
  }

  void _digits() {
    _ime?.close();
    _ime = null;
    setState(() => _keys = _lastKeys = _Keys.digits);
  }

  /// A tap on the field: the keys put away come back.
  void _showKeys() {
    _focus.requestFocus();
    if (!widget.touch || _keys != _Keys.none) return;
    if (_lastKeys == _Keys.letters) {
      _letters();
    } else {
      setState(() => _keys = _Keys.digits);
    }
  }

  @override
  TextEditingValue? get currentTextEditingValue => _value;

  @override
  AutofillScope? get currentAutofillScope => null;

  @override
  void updateEditingValue(TextEditingValue value) {
    final c = value.composing;
    if (c.isValid && !c.isCollapsed) return; // still composing
    if (_canType) {
      _setTyped(value.text);
    } else {
      _ime?.setEditingState(_value);
    }
  }

  @override
  void performAction(TextInputAction action) => _submit();

  @override
  void performPrivateCommand(String action, Map<String, dynamic> data) {}

  @override
  void updateFloatingCursor(RawFloatingCursorPoint point) {}

  @override
  void showAutocorrectionPromptRect(int start, int end) {}

  @override
  void connectionClosed() {
    // The system put its keyboard away: a tap on the field brings it back.
    _ime?.connectionClosedReceived();
    _ime = null;
    if (mounted) setState(() => _keys = _Keys.none);
  }

  // ---- the look

  @override
  Widget build(BuildContext context) {
    final t = RappTokens.of(context);
    final still = MediaQuery.disableAnimationsOf(context);
    final move = still ? Duration.zero : const Duration(milliseconds: 350);
    return Listener(
      behavior: HitTestBehavior.translucent,
      onPointerDown: (_) => _focus.requestFocus(),
      child: Focus(
        focusNode: _focus,
        autofocus: true,
        onKeyEvent: _onKey,
        child: LayoutBuilder(
          builder: (context, box) {
            final phone = box.maxWidth < 600;
            final w = math.max(0.0, math.min(phone ? 342.0 : 650.0, box.maxWidth - 48));
            final pad = widget.touch && _keys == _Keys.digits;
            final showPrompt = widget.keepPrompt && _typed.isNotEmpty;
            return Stack(
              children: [
                AnimatedAlign(
                  duration: move,
                  curve: _ease,
                  alignment: Alignment(0, phone && pad ? -.5 : 0),
                  child: Column(
                    mainAxisSize: MainAxisSize.min,
                    children: [
                      SizedBox(
                        height: 40,
                        child: showPrompt
                            ? Text(widget.prompt, style: t.monoOf(TextStyle(fontSize: phone ? 15 : 18, color: t.muted, shadows: t.textGlow)))
                            : null,
                      ),
                      GestureDetector(onTap: _showKeys, child: _field(t, phone, w)),
                      const SizedBox(height: 14),
                      Wrap(
                        alignment: WrapAlignment.center,
                        children: [
                          if (widget.touch && _keys == _Keys.letters) LockLink('123', onTap: _digits, underline: false),
                          ...widget.links,
                        ],
                      ),
                    ],
                  ),
                ),
                if (pad)
                  Positioned(
                    right: phone ? null : 28,
                    left: phone ? 0 : null,
                    width: phone ? box.maxWidth : null,
                    bottom: phone ? 26 : 20,
                    child: Center(
                      child: LockKeypad(
                        phone: phone,
                        enabled: _canType,
                        onDigit: _append,
                        onDelete: _delete,
                        onDone: _submit,
                        onLetters: _letters,
                      ),
                    ),
                  ),
              ],
            );
          },
        ),
      ),
    );
  }

  Widget _field(RappTokens t, bool phone, double w) {
    final noted = widget.note != null && _typed.isEmpty;
    final (h, edge) = phone ? (68.0, 3.0) : (100.0, 4.0);
    final Color frame = noted ? t.danger : (_busy ? t.accent : t.text);
    final Widget inside = _typed.isEmpty
        ? Text(
            noted ? widget.note! : widget.prompt,
            maxLines: 1,
            overflow: TextOverflow.fade,
            softWrap: false,
            style: t.monoOf(TextStyle(
              fontSize: phone ? 18 : 26,
              color: noted ? t.danger : t.muted,
              fontStyle: noted ? FontStyle.italic : null,
              shadows: noted ? null : t.textGlow,
            )),
          )
        : FittedBox(
            fit: BoxFit.scaleDown,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                for (var i = 0; i < _typed.runes.length; i++)
                  Padding(
                    padding: EdgeInsets.only(left: i == 0 ? 0 : (phone ? 12 : 16)),
                    child: Container(
                      key: const ValueKey('lock-dot'),
                      width: phone ? 17 : 24,
                      height: phone ? 17 : 24,
                      decoration: BoxDecoration(shape: BoxShape.circle, color: _busy ? t.accent : t.text),
                    ),
                  ),
              ],
            ),
          );
    final field = Container(
      key: const ValueKey('lock-field'),
      width: w,
      height: h,
      padding: const EdgeInsets.symmetric(horizontal: 16),
      alignment: Alignment.center,
      decoration: BoxDecoration(
        color: t.bg.withValues(alpha: .8),
        border: Border.all(color: frame, width: edge),
        borderRadius: BorderRadius.circular(t.r),
        boxShadow: _busy ? [BoxShadow(color: t.on.withValues(alpha: .6), blurRadius: 28)] : null,
      ),
      child: inside,
    );
    final drain = widget.drain;
    return AnimatedBuilder(
      animation: _shake,
      builder: (context, child) => Transform.translate(
        offset: Offset(-14 * math.sin(_shake.value * 4 * math.pi), 0),
        child: child,
      ),
      child: Stack(
        clipBehavior: Clip.none,
        children: [
          field,
          if (!noted)
            Positioned.fill(
              child: IgnorePointer(
                child: CustomPaint(painter: _Flow(_flow, color: t.accent, r: t.r, full: _busy, still: !_flow.isAnimating)),
              ),
            ),
          if (drain != null)
            Positioned(left: 0, bottom: -14, height: 4, width: w * drain.clamp(0, 1), child: ColoredBox(color: t.danger)),
        ],
      ),
    );
  }
}

/// A short bright dash running round the field's frame; the whole frame while a check is out.
class _Flow extends CustomPainter {
  _Flow(this.run, {required this.color, required this.r, required this.full, required this.still}) : super(repaint: run);

  final Animation<double> run;
  final Color color;
  final double r;
  final bool full, still;

  @override
  void paint(Canvas canvas, Size size) {
    if (still && !full) return;
    final path = Path()..addRRect(RRect.fromRectAndRadius(Offset.zero & size, Radius.circular(r)));
    final glow = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 4
      ..color = color.withValues(alpha: .6)
      ..maskFilter = const MaskFilter.blur(BlurStyle.normal, 5);
    final line = Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = 4
      ..color = color;
    if (full) {
      canvas
        ..drawPath(path, glow)
        ..drawPath(path, line);
      return;
    }
    final m = path.computeMetrics().first;
    final len = m.length;
    final from = ((run.value + .38) % 1) * len, to = from + .14 * len;
    final dash = m.extractPath(from, math.min(to, len));
    if (to > len) dash.addPath(m.extractPath(0, to - len), Offset.zero);
    canvas
      ..drawPath(dash, glow)
      ..drawPath(dash, line);
  }

  @override
  bool shouldRepaint(_Flow old) => old.color != color || old.r != r || old.full != full || old.still != still;
}
