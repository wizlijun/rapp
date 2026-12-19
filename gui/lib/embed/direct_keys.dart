// 直打's catcher (direct keyboard spec §4.2): a hidden, zero-size text input client that holds the soft keyboard once
// the writing panel folds, and sends what is typed on it to the remote as keys. It ends 直打 when the keyboard goes
// away by itself, a hardware keyboard comes, the picture freezes, the app leaves the foreground, or it is unmounted.
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../keyboard_attached.dart';
import '../l10n/embed/embed_words.dart';
import '../user_input.dart';
import '../ui/main_state.dart';
import 'direct_input.dart';
import 'direct_send.dart';
import 'remote_session.dart';
import 'session_port.dart';

/// The keyboard at 0 this long is gone; a shorter dip (Android restarting the input for the new config) is not.
const directDipGrace = Duration(milliseconds: 300);

String get directHint => embedNow.directKeysHint;

// Once per app launch (spec §4.5): later entries would only pile up in the ▾ queue.
bool _directHinted = false;

@visibleForTesting
void debugResetDirectHint() => _directHinted = false;

// Plain ASCII, nothing rewritten: what is typed is what the remote gets (spec §2 G3).
const _config = TextInputConfiguration(
  inputType: TextInputType.visiblePassword,
  autocorrect: false,
  enableSuggestions: false,
  smartQuotesType: SmartQuotesType.disabled,
  smartDashesType: SmartDashesType.disabled,
  textCapitalization: TextCapitalization.none,
  inputAction: TextInputAction.newline,
);

/// Mounted by the input dock while [session] is in 直打 (`composer.direct`, the panel folded). [keyboard] is how far
/// the soft keyboard reaches over the stage, as the dock has it.
class DirectKeys extends StatefulWidget {
  const DirectKeys({super.key, required this.state, required this.session, required this.port, required this.keyboard});

  final MainState state;
  final RemoteSession session;
  final SessionPort port;
  final double keyboard;

  @override
  State<DirectKeys> createState() => _DirectKeysState();
}

class _DirectKeysState extends State<DirectKeys> with TextInputClient, WidgetsBindingObserver {
  final _focus = FocusNode(debugLabel: 'direct keys');
  TextInputConnection? _conn;
  TextEditingValue _value = directRest;
  bool _hadFocus = false;
  bool _seenKeyboard = false;
  bool _covered = false; // a route above ours has the focus: not a loss
  Timer? _dip;

  // ⌫ and ⏎ sent this frame from a key event (or Android's newline action): an edit of the same press that follows
  // is swallowed, so a keyboard that sends both types it once (spec §6 risk 1).
  int _backs = 0, _enters = 0;
  bool _clearing = false;

  @override
  void initState() {
    super.initState();
    _focus.addListener(_onFocus);
    keyboardAttached.addListener(_onAttached);
    widget.state.addListener(_onState);
    WidgetsBinding.instance.addObserver(this);
    // In this frame, not after it: the editor's connection is replaced before the hide its unfocus schedules runs,
    // which then finds a client and does nothing, so the keyboard never drops.
    _conn = TextInput.attach(this, _config)
      ..show()
      ..setEditingState(directRest);
    _focus.requestFocus(); // taken once the Focus below is in the tree
    if (keyboardAttached.value || widget.state.sendBlocked(widget.session.sid)) _end();
    if (!_directHinted) {
      SchedulerBinding.instance.addPostFrameCallback((_) {
        if (!mounted || _directHinted || !widget.session.composer.direct) return;
        _directHinted = true;
        widget.state.say(directHint);
      });
    }
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    // The raw inset, not the lift (inset less padding), which can be 0 while the keyboard is up.
    _inset = MediaQuery.maybeViewInsetsOf(context)?.bottom ?? 0;
    _syncKeyboard();
  }

  double _inset = 0;

  void _syncKeyboard() {
    if (widget.keyboard > 0 || _inset > 0) {
      _seenKeyboard = true;
      _dip?.cancel();
      _dip = null;
    } else if (_seenKeyboard && _dip == null) {
      _dip = Timer(directDipGrace, _end);
    }
  }

  @override
  void didUpdateWidget(DirectKeys old) {
    super.didUpdateWidget(old);
    if (!identical(old.state, widget.state)) {
      old.state.removeListener(_onState);
      widget.state.addListener(_onState);
    }
    _syncKeyboard();
  }

  @override
  void dispose() {
    _dip?.cancel();
    _focus.removeListener(_onFocus);
    keyboardAttached.removeListener(_onAttached);
    widget.state.removeListener(_onState);
    WidgetsBinding.instance.removeObserver(this);
    _conn?.close();
    _conn = null;
    _focus.dispose();
    // Never during the unmount: the dock listening to the composer would rebuild a locked tree.
    _endAfterFrame(widget.session);
    super.dispose();
  }

  static void _endAfterFrame(RemoteSession session) {
    SchedulerBinding.instance.addPostFrameCallback((_) => session.composer.endDirect());
    SchedulerBinding.instance.ensureVisualUpdate();
  }

  /// Out of 直打; the dock then takes this down. Mid-build (the first frame), after it.
  void _end() {
    if (SchedulerBinding.instance.schedulerPhase == SchedulerPhase.persistentCallbacks) {
      _endAfterFrame(widget.session);
    } else {
      widget.session.composer.endDirect();
    }
  }

  void _onFocus() {
    if (_focus.hasFocus) {
      _hadFocus = true;
      if (_covered) {
        // The route above is gone: the keyboard goes back to us (a field up there may have taken the connection).
        _covered = false;
        if (_conn?.attached != true) {
          _conn = TextInput.attach(this, _config)
            ..show()
            ..setEditingState(directRest);
          _value = directRest;
        } else {
          _conn!.show();
        }
      }
    } else if (_hadFocus) {
      // A menu or sheet (a popup route) pushed over us takes the focus with its route; that is not the keyboard going
      // away. A frame later, when the route holds the focus. A full page, or a loss on our own route, is the end
      // (the session left the stage, spec §4.1).
      SchedulerBinding.instance.addPostFrameCallback((_) {
        if (!mounted || _focus.hasFocus || _covered) return;
        final fc = FocusManager.instance.primaryFocus?.context;
        final above = fc != null && fc.mounted ? ModalRoute.of(fc) : null;
        final mine = ModalRoute.of(context);
        if (above is PopupRoute && mine != null && !mine.isCurrent) {
          _covered = true;
        } else {
          _end();
        }
      });
      SchedulerBinding.instance.ensureVisualUpdate();
    }
  }

  void _onAttached() {
    if (keyboardAttached.value) _end();
  }

  void _onState() {
    if (widget.state.sendBlocked(widget.session.sid)) _end();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    // The system puts the keyboard away in the background: as its own 收键盘 (spec §4.1).
    if (state != AppLifecycleState.resumed) _end();
  }

  void _send(DirectStroke s) {
    if (!widget.session.composer.direct) return;
    sendDirect(widget.state, widget.session, widget.port, s);
  }

  void _clearAfterFrame() {
    if (_clearing) return;
    _clearing = true;
    SchedulerBinding.instance.addPostFrameCallback((_) {
      _clearing = false;
      _backs = 0;
      _enters = 0;
    });
    SchedulerBinding.instance.ensureVisualUpdate();
  }

  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    final s = directStrokeOfKey(e);
    // Never bubbled: the default Shortcuts would move the focus (an arrow, Tab) and that ends 直打.
    if (s == null) return KeyEventResult.skipRemainingHandlers;
    _send(s);
    if (s is DirectBack) {
      _backs++;
      _clearAfterFrame();
    } else if (s is DirectEnter) {
      _enters++;
      _clearAfterFrame();
    }
    // Taken: Android then does not hand the key to the input connection as an edit as well.
    return KeyEventResult.handled;
  }

  @override
  TextEditingValue? get currentTextEditingValue => _value;

  @override
  AutofillScope? get currentAutofillScope => null;

  @override
  void updateEditingValue(TextEditingValue value) {
    // The soft keyboard gives no key events, and pinyin being composed sends nothing yet: the app lock hears of it here.
    userInput();
    final c = value.composing;
    if (c.isValid && !c.isCollapsed) {
      _value = value; // composing (pinyin): sent once it is committed
      return;
    }
    if (value == directRest) {
      _value = directRest;
      return;
    }
    for (final s in directStrokesOf(value)) {
      if (s is DirectBack && _backs > 0) {
        _backs--;
      } else if (s is DirectEnter && _enters > 0) {
        _enters--;
      } else {
        _send(s);
      }
    }
    _value = directRest;
    _conn?.setEditingState(directRest);
  }

  @override
  void performAction(TextInputAction action) {
    userInput();
    // iOS's return types a newline into the field as well, which the edit sends; Android's comes only as the action.
    if (defaultTargetPlatform != TargetPlatform.android) return;
    if (_enters > 0) {
      _enters--;
      return;
    }
    _send(const DirectEnter());
    _enters++;
    _clearAfterFrame();
  }

  @override
  void performPrivateCommand(String action, Map<String, dynamic> data) {}

  @override
  void updateFloatingCursor(RawFloatingCursorPoint point) {}

  @override
  void showAutocorrectionPromptRect(int start, int end) {}

  @override
  void connectionClosed() {
    // The system closed it (iPad's hide-keyboard key): 直打 ends as with 收键盘.
    _conn?.connectionClosedReceived();
    _conn = null;
    _end();
  }

  @override
  Widget build(BuildContext context) => Focus(focusNode: _focus, onKeyEvent: _onKey, child: const SizedBox.shrink());
}
