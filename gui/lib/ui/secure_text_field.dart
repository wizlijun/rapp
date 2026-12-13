import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../embed/local_ime.dart';

/// macOS: while a password field has focus, secure event input is on and an ASCII keyboard layout
/// is selected (Flutter's `obscureText` leaves the input method on, so pinyin candidates would pop
/// up over a password). Linux uses the toolkit's per-context password purpose and suppresses
/// the candidate bridge while focused. Windows has no such channel: the input method is turned to
/// English through `rapp/local-ime` (the switch ImeIntent uses), and back to Chinese after the
/// last `end` if it was Chinese before. Calls pair: one `end` per `begin`.
abstract final class SecureInput {
  static const channel = MethodChannel('rapp/secure-input');

  /// Open `begin`s not yet ended.
  static int _depth = 0;

  /// A password field holds the keyboard: the input method is not switched meanwhile (ImeIntent).
  static bool get active => _depth > 0;

  static void begin() {
    _depth++;
    _call('begin');
    if (_depth == 1 && _windows) _queue(_toEnglish);
  }

  static void end() {
    final was = _depth;
    if (_depth > 0) _depth--;
    _call('end');
    if (was == 1 && _windows) _queue(_restore);
  }

  static bool get _windows => defaultTargetPlatform == TargetPlatform.windows;

  /// Windows' input method switch; a fake in tests.
  @visibleForTesting
  static LocalIme? windowsIme;

  /// The input method before the first `begin` ([_held]: read and not put back yet); put back after the last `end`.
  static ({String id, bool ascii})? _before;
  static bool _held = false;

  /// The switches run one after another and never throw. Started where the first one is asked for (a future made
  /// ahead would belong to another zone).
  static Future<void>? _chain;

  static void _queue(Future<void> Function() step) {
    _chain = (_chain ?? Future<void>.value()).then((_) => step()).catchError((Object _) {});
  }

  static Future<void> _toEnglish() async {
    final ime = windowsIme ??= ChannelLocalIme();
    if (!_held) {
      // Held first: a failed read still lets the last `end` know there is nothing to put back.
      _held = true;
      _before = await ime.current();
    }
    final before = _before;
    if (before == null || !before.ascii) await ime.toEnglish();
  }

  static Future<void> _restore() async {
    // Another field took the keys again meanwhile: it stays English, and the last `end` puts it back.
    if (_depth > 0 || !_held) return;
    final before = _before;
    _held = false;
    _before = null;
    if (before == null || before.ascii) return;
    await (windowsIme ??= ChannelLocalIme()).toChinese(before.id);
  }

  /// Waits for the queued Windows switches.
  @visibleForTesting
  static Future<void> settled() => _chain ?? Future<void>.value();

  /// Forgets everything between tests (a switch queued in another test's clock would never end).
  @visibleForTesting
  static void reset() {
    _depth = 0;
    _held = false;
    _before = null;
    _chain = null;
  }

  static void _call(String method) {
    channel.invokeMethod<void>(method).catchError((Object _) {}, test: (e) => e is MissingPluginException);
  }
}

/// A password TextField that keeps the input method out while it has focus (see [SecureInput]).
class SecureTextField extends StatefulWidget {
  const SecureTextField({
    super.key,
    this.controller,
    this.focusNode,
    this.autofocus = false,
    this.enabled,
    this.decoration = const InputDecoration(),
    this.onSubmitted,
    this.onChanged,
    this.onTap,
  });

  final TextEditingController? controller;
  final FocusNode? focusNode;
  final bool autofocus;
  final bool? enabled;
  final InputDecoration decoration;
  final ValueChanged<String>? onSubmitted;
  final ValueChanged<String>? onChanged;
  /// After the tap has placed the caret.
  final GestureTapCallback? onTap;

  @override
  State<SecureTextField> createState() => _SecureTextFieldState();
}

class _SecureTextFieldState extends State<SecureTextField> {
  FocusNode? _own;
  /// True between our `begin` and its `end`.
  bool _engaged = false;

  FocusNode get _node => widget.focusNode ?? (_own ??= FocusNode());

  @override
  void initState() {
    super.initState();
    _node.addListener(_sync);
  }

  @override
  void didUpdateWidget(SecureTextField old) {
    super.didUpdateWidget(old);
    final before = old.focusNode ?? _own;
    if (before != _node) {
      before?.removeListener(_sync);
      _node.addListener(_sync);
      _sync();
    }
  }

  void _sync() {
    final focused = _node.hasFocus;
    if (focused == _engaged) return;
    _engaged = focused;
    focused ? SecureInput.begin() : SecureInput.end();
  }

  @override
  void dispose() {
    _node.removeListener(_sync);
    // A dialog closed with the field still focused never sees a blur.
    if (_engaged) SecureInput.end();
    _own?.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => TextField(
    controller: widget.controller,
    focusNode: _node,
    autofocus: widget.autofocus,
    enabled: widget.enabled,
    obscureText: true,
    // Flutter's Linux engine maps this type to GTK_INPUT_PURPOSE_PASSWORD;
    // obscureText alone only masks glyphs and does not set the IM context purpose.
    keyboardType: TextInputType.visiblePassword,
    enableSuggestions: false,
    autocorrect: false,
    enableIMEPersonalizedLearning: false,
    decoration: widget.decoration,
    onSubmitted: widget.onSubmitted,
    onChanged: widget.onChanged,
    onTap: widget.onTap,
  );
}
