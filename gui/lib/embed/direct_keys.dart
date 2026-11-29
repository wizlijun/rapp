// 直打's catcher (direct keyboard spec §4.2): a hidden, zero-size text input client that holds the soft keyboard once
// the writing panel folds, and sends what is typed on it to the remote as keys. It ends 直打 when the keyboard goes
// away by itself, a hardware keyboard comes, the picture freezes, the app leaves the foreground, or it is unmounted.
import 'dart:async';

import 'package:flutter/foundation.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../keyboard_attached.dart';
import '../ui/main_state.dart';
import 'direct_input.dart';
import 'direct_send.dart';
import 'remote_session.dart';
import 'session_port.dart';

/// The keyboard at 0 this long is gone; a shorter dip (Android restarting the input for the new config) is not.
const directDipGrace = Duration(milliseconds: 300);

const directHint = '键盘直接打到远端';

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
  Timer? _dip;

  // ⌫ and ⏎ sent this frame from a key event (or Android's newline action): an edit of the same press that follows
  // is swallowed, so a keyboard that sends both types it once (spec §6 risk 1).
  int _backs = 0, _enters = 0;
  bool _clearing = false;

  @override
  void initState() {
    super.initState();
    _seenKeyboard = widget.keyboard > 0;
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
  void didUpdateWidget(DirectKeys old) {
    super.didUpdateWidget(old);
    if (!identical(old.state, widget.state)) {
      old.state.removeListener(_onState);
      widget.state.addListener(_onState);
    }
    if (widget.keyboard > 0) {
      _seenKeyboard = true;
      _dip?.cancel();
      _dip = null;
    } else if (_seenKeyboard && _dip == null) {
      _dip = Timer(directDipGrace, _end);
    }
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
    } else if (_hadFocus) {
      _end();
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
    if (s == null) return KeyEventResult.ignored;
    _send(s);
    if (s is DirectBack) {
      _backs++;
    } else {
      _enters++;
    }
    _clearAfterFrame();
    // Taken: Android then does not hand the key to the input connection as an edit as well.
    return KeyEventResult.handled;
  }

  @override
  TextEditingValue? get currentTextEditingValue => _value;

  @override
  AutofillScope? get currentAutofillScope => null;

  @override
  void updateEditingValue(TextEditingValue value) {
    final c = value.composing;
    if (c.isValid && !c.isCollapsed) {
      _value = value; // composing (pinyin): sent once it is committed
      return;
    }
    if (value == directRest) return;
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
