// 提示条: the line at the foot of a page. Every one in the app goes through [sayBar], so they all keep the same rules:
// - words only: up for [sayPlainFor] (Flutter's own 4 seconds), as before;
// - with a button (分享, 撤销…): a × after it, and down on its own after [sayButtonFor] nobody touched it. A mouse
//   over it, keyboard focus on its button or ×, or a finger on it holds the clock; once let go it starts over;
// - [keep]: something to read through or copy (a link): stays until its × is pressed.
import 'dart:async';

import 'package:flutter/material.dart';

import '../l10n/words.dart';

/// How long a line with words only stays: Flutter's own default, as it always was.
const sayPlainFor = Duration(seconds: 4);

/// How long a line with a button stays when nobody touches it (Material's upper bound for one with an action).
const sayButtonFor = Duration(seconds: 10);

/// Shows [words] at the foot of [messenger]'s page; nothing when there is no [messenger]. [action] puts a button
/// (and a ×) on it; [keep] keeps it up until its × is pressed, for words the person has to read through or copy.
/// [duration] is for a words-only line, [buttonFor] for one with a button ([sayButtonFor] when null); [replace] takes
/// the line on show off at once instead of after it.
ScaffoldFeatureController<SnackBar, SnackBarClosedReason>? sayBar(
  ScaffoldMessengerState? messenger,
  String words, {
  SnackBarAction? action,
  bool keep = false,
  Duration duration = sayPlainFor,
  Duration? buttonFor,
  bool replace = false,
}) {
  if (messenger == null) return null;
  if (replace) messenger.hideCurrentSnackBar();
  final closable = action != null || keep;
  return messenger.showSnackBar(closable
      ? SnackBar(
          content: SayBarBody(words: words, action: action, keep: keep, upFor: buttonFor ?? sayButtonFor),
          padding: EdgeInsets.zero,
          // The body keeps its own clock (held while in use); the messenger's would run on regardless.
          persist: true,
        )
      : SnackBar(content: Text(words), duration: duration));
}

/// The inside of a line with a button or [keep]: the words, the button, a ×, and the clock that takes it down.
class SayBarBody extends StatefulWidget {
  const SayBarBody({super.key, required this.words, this.action, this.keep = false, this.upFor = sayButtonFor});
  final String words;
  final SnackBarAction? action;
  final bool keep;

  /// How long it stays when nobody touches it.
  final Duration upFor;

  @override
  State<SayBarBody> createState() => _SayBarBodyState();
}

class _SayBarBodyState extends State<SayBarBody> {
  Timer? _clock;
  bool _hover = false, _focus = false;
  int _pressed = 0;

  @override
  void initState() {
    super.initState();
    _arm();
  }

  @override
  void dispose() {
    _clock?.cancel();
    super.dispose();
  }

  /// Starts the clock over, unless the line is in use or is kept.
  void _arm() {
    _clock?.cancel();
    _clock = null;
    if (widget.keep || _hover || _focus || _pressed > 0) return;
    _clock = Timer(widget.upFor, _timeUp);
  }

  void _timeUp() {
    if (!mounted) return;
    // With a screen reader on, Flutter keeps a line with a button up; so does this one (its × still closes it).
    if (MediaQuery.accessibleNavigationOf(context)) return;
    ScaffoldMessenger.maybeOf(context)?.hideCurrentSnackBar(reason: SnackBarClosedReason.timeout);
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final bar = SnackBarTheme.of(context);
    final floating = (bar.behavior ?? SnackBarBehavior.fixed) == SnackBarBehavior.floating;
    final side = floating ? 16.0 : 24.0;
    final action = widget.action;
    return Listener(
      onPointerDown: (_) {
        _pressed++;
        _arm();
      },
      onPointerUp: (_) => _let(),
      onPointerCancel: (_) => _let(),
      child: MouseRegion(
        onEnter: (_) {
          _hover = true;
          _arm();
        },
        onExit: (_) {
          _hover = false;
          _arm();
        },
        child: Focus(
          canRequestFocus: false,
          skipTraversal: true,
          onFocusChange: (f) {
            _focus = f;
            _arm();
          },
          child: Padding(
            padding: EdgeInsetsDirectional.only(start: side),
            child: Row(children: [
              Expanded(
                child: Padding(padding: const EdgeInsets.symmetric(vertical: 14), child: Text(widget.words)),
              ),
              if (action != null)
                Padding(
                  padding: EdgeInsets.symmetric(horizontal: side / 4),
                  child: TextButtonTheme(
                    data: TextButtonThemeData(
                      style: TextButton.styleFrom(padding: EdgeInsets.symmetric(horizontal: side / 2)),
                    ),
                    child: action,
                  ),
                ),
              IconButton(
                key: const Key('say-close'),
                tooltip: context.commonWords.close,
                icon: const Icon(Icons.close),
                color: bar.closeIconColor ?? bar.actionTextColor ?? theme.colorScheme.onInverseSurface,
                onPressed: () => ScaffoldMessenger.maybeOf(context)?.hideCurrentSnackBar(reason: SnackBarClosedReason.dismiss),
              ),
              SizedBox(width: side / 4),
            ]),
          ),
        ),
      ),
    );
  }

  void _let() {
    if (_pressed > 0) _pressed--;
    _arm();
  }
}
