import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../ui/secure_text_field.dart' show SecureInput;
import '../ui/tokens.dart';
import 'lock_keypad.dart';

const _ease = Cubic(.2, .8, .2, 1);

enum _Keys { digits, letters, none }

TextInputConfiguration _imeConfig(Brightness brightness) =>
    TextInputConfiguration(
      inputType: TextInputType.visiblePassword,
      obscureText: true,
      autocorrect: false,
      enableSuggestions: false,
      smartQuotesType: SmartQuotesType.disabled,
      smartDashesType: SmartDashesType.disabled,
      textCapitalization: TextCapitalization.none,
      inputAction: TextInputAction.done,
      keyboardAppearance: brightness,
    );

/// The most characters a password can have; a longer one is never typed in.
const _maxRunes = 20;

/// A phone or tablet: only there does the on-screen number pad come first. A computer types on its own keyboard,
/// touch screen or not (a Windows tablet, a touch laptop): letters and symbols at once, nothing to tap first.
bool get _handheld => switch (defaultTargetPlatform) {
  TargetPlatform.iOS || TargetPlatform.android => true,
  _ => false,
};

/// Windows: an input method in Chinese mode takes the letter keys before Flutter sees them (only digits got
/// through), and what it types is dropped unless a text input is attached. So the field listens there too while it
/// has focus; [SecureInput] turns the input method to English meanwhile.
bool get _imeAttached => defaultTargetPlatform == TargetPlatform.windows;

/// A password typed into the lock's framed field: dots as it is typed, Enter or 「✓」 hands it to [onSubmit].
/// Characters come from a real keyboard through its own [Focus] (no TextField: there is no Overlay up here), which
/// has the keys as soon as the field shows; on Windows also from the input method. On [touch] phones and tablets
/// also from the on-screen number pad, or from the system keyboard after 「ABC」. A real key folds the pad away; a
/// tap on the field brings it back. While it has the keys the input method is kept out ([SecureInput]).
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

  /// A touch device: the number pad first. Counts only on a phone or tablet; a computer never shows the pad.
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

class _PinInputState extends State<PinInput>
    with TextInputClient, TickerProviderStateMixin {
  final _focus = FocusNode(debugLabel: 'lock');
  String _typed = '';
  bool _busy = false;
  late _Keys _keys = _touch ? _Keys.digits : _Keys.none;
  _Keys _lastKeys = _Keys.digits;
  TextInputConnection? _ime;
  late final AnimationController _flow, _shake;
  late final AppLifecycleListener _life;

  /// True between our [SecureInput.begin] and its end.
  bool _secure = false;

  /// The on-screen keys are in play: a touch phone or tablet.
  bool get _touch => widget.touch && _handheld;

  @override
  void initState() {
    super.initState();
    _flow = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 3200),
    );
    _shake = AnimationController(
      vsync: this,
      duration: const Duration(milliseconds: 400),
    );
    _focus.addListener(_focusChanged);
    _life = AppLifecycleListener(onResume: _takeKeysLater);
    _takeKeysLater(always: true);
  }

  /// After this frame, the keys come here: nothing to tap first. Unless [always], only when nothing has them (parked
  /// at a scope as the window came back, or nowhere); a field elsewhere that has them keeps them.
  void _takeKeysLater({bool always = false}) {
    WidgetsBinding.instance.addPostFrameCallback((_) {
      if (!mounted || _focus.hasFocus) return;
      final now = FocusManager.instance.primaryFocus;
      if (always || now == null || now is FocusScopeNode) _focus.requestFocus();
    });
  }

  void _focusChanged() {
    final has = _focus.hasFocus;
    if (has != _secure) {
      _secure = has;
      has ? SecureInput.begin() : SecureInput.end();
    }
    if (_imeAttached && !_touch) has ? _openIme() : _closeIme();
  }

  /// Windows: what the input method types comes in through [updateEditingValue].
  void _openIme() {
    _ime ??= TextInput.attach(this, _imeConfig(Theme.of(context).brightness));
    _ime!
      ..setEditingState(_value)
      ..show();
  }

  void _closeIme() {
    _ime?.close();
    _ime = null;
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
    } else if (!old.enabled && widget.enabled) {
      _takeKeysLater(always: true); // the wait is over: type at once
    }
  }

  @override
  void dispose() {
    _life.dispose();
    _focus.removeListener(_focusChanged);
    // Taken away with the keys still here: no blur comes.
    if (_secure) SecureInput.end();
    _ime?.close();
    _ime = null;
    _flow.dispose();
    _shake.dispose();
    _focus.dispose();
    super.dispose();
  }

  bool get _canType => widget.enabled && !_busy;

  TextEditingValue get _value => TextEditingValue(
    text: _typed,
    selection: TextSelection.collapsed(offset: _typed.length),
  );

  void _setTyped(String s) {
    final runes = s.runes;
    final next = runes.length > _maxRunes
        ? String.fromCharCodes(runes.take(_maxRunes))
        : s;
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
    if (refused && !MediaQuery.disableAnimationsOf(context)) {
      _shake.forward(from: 0);
    }
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    if (e is KeyUpEvent) return KeyEventResult.handled;
    final hw = HardwareKeyboard.instance;
    // The app's own shortcuts pass: ⌘ anything, Ctrl without Alt. Ctrl+Alt is AltGr on Windows (@ € { on many
    // layouts), so its characters are typed.
    if (hw.isMetaPressed || (hw.isControlPressed && !hw.isAltPressed)) {
      return KeyEventResult.ignored;
    }
    if (_touch && _keys == _Keys.digits) {
      // a real keyboard: the pad steps aside
      setState(() => _keys = _Keys.none);
    }
    final k = e.logicalKey;
    if (k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.numpadEnter) {
      if (e is KeyDownEvent) _submit();
    } else if (k == LogicalKeyboardKey.backspace) {
      _delete();
    } else if (e.character case final ch?
        when ch.isNotEmpty && ch.runes.every((c) => c >= 0x20 && c != 0x7f)) {
      _append(ch);
    }
    return KeyEventResult.handled;
  }

  // ---- the system keyboard (after 「ABC」)

  void _letters() {
    setState(() => _keys = _lastKeys = _Keys.letters);
    _ime ??= TextInput.attach(this, _imeConfig(Theme.of(context).brightness));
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
    if (!_touch) {
      if (_imeAttached && _ime == null && _focus.hasFocus) _openIme();
      return;
    }
    if (_keys != _Keys.none) return;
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
    if (mounted && _touch) setState(() => _keys = _Keys.none);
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
            final w = math.max(
              0.0,
              math.min(phone ? 342.0 : 650.0, box.maxWidth - 48),
            );
            final pad = _touch && _keys == _Keys.digits;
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
                            ? Text(
                                widget.prompt,
                                style: t.monoOf(
                                  TextStyle(
                                    fontSize: phone ? 15 : 18,
                                    color: t.muted,
                                    shadows: t.textGlow,
                                  ),
                                ),
                              )
                            : null,
                      ),
                      GestureDetector(
                        onTap: _showKeys,
                        child: _field(t, phone, w),
                      ),
                      const SizedBox(height: 14),
                      Wrap(
                        alignment: WrapAlignment.center,
                        children: [
                          if (_touch && _keys == _Keys.letters)
                            LockLink('123', onTap: _digits, underline: false),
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
            style: t.monoOf(
              TextStyle(
                fontSize: phone ? 18 : 26,
                color: noted ? t.danger : t.muted,
                fontStyle: noted ? FontStyle.italic : null,
                shadows: noted ? null : t.textGlow,
              ),
            ),
          )
        : FittedBox(
            fit: BoxFit.scaleDown,
            child: Row(
              mainAxisSize: MainAxisSize.min,
              children: [
                for (var i = 0; i < _typed.runes.length; i++)
                  Padding(
                    padding: EdgeInsets.only(
                      left: i == 0 ? 0 : (phone ? 12 : 16),
                    ),
                    child: Container(
                      key: const ValueKey('lock-dot'),
                      width: phone ? 17 : 24,
                      height: phone ? 17 : 24,
                      decoration: BoxDecoration(
                        shape: BoxShape.circle,
                        color: _busy ? t.accent : t.text,
                      ),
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
        color: t.fade(t.bg, .8),
        border: Border.all(color: frame, width: edge),
        borderRadius: BorderRadius.circular(t.r),
        boxShadow: _busy
            ? t.shadows([
                BoxShadow(color: t.on.withValues(alpha: .6), blurRadius: 28),
              ])
            : null,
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
                child: CustomPaint(
                  painter: _Flow(
                    _flow,
                    color: t.accent,
                    r: t.r,
                    full: _busy,
                    still: !_flow.isAnimating,
                    glow: !t.eink,
                  ),
                ),
              ),
            ),
          if (drain != null)
            Positioned(
              left: 0,
              bottom: -14,
              height: 4,
              width: w * drain.clamp(0, 1),
              child: ColoredBox(color: t.danger),
            ),
        ],
      ),
    );
  }
}

/// A short bright dash running round the field's frame; the whole frame while a check is out.
class _Flow extends CustomPainter {
  _Flow(
    this.run, {
    required this.color,
    required this.r,
    required this.full,
    required this.still,
    this.glow = true,
  }) : super(repaint: run);

  final Animation<double> run;
  final Color color;
  final double r;
  final bool full, still;

  /// The soft see-through halo under the line; off in Paper.
  final bool glow;

  /// The halo as wider see-through strokes under the line: CSS's drop-shadow(0 0 7px) in the mock. Not a blur
  /// mask: on macOS the blurred dash drew sharp copies and boxes tens of pixels off the frame round the corners
  /// (flow-corner, 2026-12-23).
  /// Ten strokes 6–24 wide, 2 % each: about 20 % next to the line, fading evenly to nothing 10 px out.
  static final _halo = [for (var w = 24.0; w >= 6; w -= 2) w];

  @override
  void paint(Canvas canvas, Size size) {
    if (still && !full) return;
    final path = full ? flowOutline(size, r) : flowDash(size, r, run.value);
    // Square ends and corners, as the mock (stroke-linecap: square).
    Paint stroke(double width, Color c) => Paint()
      ..style = PaintingStyle.stroke
      ..strokeWidth = width
      ..strokeCap = StrokeCap.square
      ..strokeJoin = StrokeJoin.miter
      ..color = c;
    if (glow) {
      final faint = color.withValues(alpha: .02);
      for (final width in _halo) {
        canvas.drawPath(path, stroke(width, faint));
      }
    }
    canvas.drawPath(path, stroke(4, color));
  }

  @override
  bool shouldRepaint(_Flow old) =>
      old.color != color ||
      old.r != r ||
      old.full != full ||
      old.still != still ||
      old.glow != glow;
}

/// The field's outline, clockwise from the top-left corner. A square frame is a plain rectangle.
@visibleForTesting
Path flowOutline(Size size, double r) {
  final box = Offset.zero & size;
  return r <= 0
      ? (Path()..addRect(box))
      : (Path()..addRRect(RRect.fromRectAndRadius(box, Radius.circular(r))));
}

/// The dash at [at] (0–1 of the lap): 14 % of the outline. Always one piece: a square frame's is a line through
/// the corners it passes, also the start corner; a round frame's is cut from the outline.
@visibleForTesting
Path flowDash(Size size, double r, double at) {
  final w = size.width, h = size.height;
  if (r <= 0) {
    final len = 2 * (w + h);
    // Where [s] along the outline is; the corners are at 0, w, w + h, 2w + h.
    Offset point(double s) {
      s %= len;
      if (s <= w) return Offset(s, 0);
      if (s <= w + h) return Offset(w, s - w);
      if (s <= 2 * w + h) return Offset(w - (s - w - h), h);
      return Offset(0, h - (s - 2 * w - h));
    }

    final from = ((at + .38) % 1) * len, to = from + .14 * len;
    final dash = Path()..moveTo(point(from).dx, point(from).dy);
    for (final corner in [w, w + h, 2 * w + h, len, len + w, len + w + h]) {
      if (corner > from && corner < to) {
        dash.lineTo(point(corner).dx, point(corner).dy);
      }
    }
    return dash..lineTo(point(to).dx, point(to).dy);
  }
  final m = flowOutline(size, r).computeMetrics().first;
  final len = m.length;
  final from = ((at + .38) % 1) * len, to = from + .14 * len;
  final dash = m.extractPath(from, math.min(to, len));
  if (to > len) dash.addPath(m.extractPath(0, to - len), Offset.zero);
  return dash;
}
