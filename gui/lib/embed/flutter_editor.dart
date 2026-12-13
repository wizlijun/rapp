// The Flutter implementation of the writing panel's editing area: a TextField that owns its
// controller and focus node and only reports to [EditorHandlers].
import 'dart:async';
import 'dart:math' as math;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/scheduler.dart';
import 'package:flutter/services.dart';

import 'composer_hotkey.dart';
import 'package:rapp_rime/rapp_rime.dart';

import '../platform_caps.dart';
import '../ui/tokens.dart';
import '../ui/controls.dart';
import '../user_input.dart';
import 'composer_editor.dart';
import 'linux_candidates.dart';

typedef _Change = TextEditingValue Function(TextEditingValue v);

class FlutterEditor implements ComposerEditor, HandoffEditor, SelectionEditor, LetterEditor, RewriteEditor {
  /// [rime] defaults to the built-in input method on iOS and Android and to none elsewhere. [takeComposing]
  /// (default: on Android) makes a send take a system input method's composition as typed instead of waiting
  /// for it to end.
  FlutterEditor({RimeLink? rime, bool? takeComposing})
    : _rime = rime ?? (_rimePlatform ? RappRime.instance : null),
      _takeComposing = takeComposing ?? _android {
    _controller.addListener(_controllerChanged);
    _focus.addListener(_focusChanged);
    final r = _rime;
    if (r != null) {
      _live = r.enabled && r.builtin;
      r.attach(this, _onRime);
      r.addListener(_rimeChanged);
      _sendActive(); // attaching leaves the native side's idea of "active" stale: say it once
    }
  }

  @override
  EditorHandlers? handlers;

  static final _letter = RegExp(r'^[a-zA-Z]$');
  static bool get _android => !kIsWeb && defaultTargetPlatform == TargetPlatform.android;
  static bool get _rimePlatform => !kIsWeb && (defaultTargetPlatform == TargetPlatform.iOS || _android);

  final _controller = _ChipController();
  final _focus = FocusNode(debugLabel: 'composer');
  String _seen = '';
  bool _disposed = false;
  bool _handoff = false;

  /// See the constructor: a send takes a system composition as typed (Android).
  final bool _takeComposing;

  /// What each undo gives back after [replaceAll] and [removeMark], the last one first, while the text is still the one the
  /// last one put in (`after`).
  final _undo = <({TextEditingValue before, String after})>[];

  /// What waits for the end of the input method's composition, in the order it was asked for: changes of the text (with
  /// `change`), and the reads and takes between them.
  final _pending = <({void Function() run, _Change? change})>[];

  /// The system input method's composing range, or Rime's composition (never part of the text).
  bool get _composing {
    final c = _controller.value.composing;
    return (c.isValid && !c.isCollapsed) || _controller.rimePreedit.isNotEmpty;
  }

  /// Holds [f] back until the composition is over. Rime's never ends on its own: it is committed as typed.
  void _queue(void Function() f, [_Change? change]) {
    _pending.add((run: f, change: change));
    if (_controller.rimePreedit.isNotEmpty) _flushRime();
  }

  // ---- Rime (iOS and Android, hardware keyboard). With no link, or the switch off, nothing here runs or shows.

  final RimeLink? _rime;
  bool _live = false; // switch on and 「内」
  bool? _active; // what setActive last said
  bool _flushing = false;
  final _menu = ValueNotifier<RimeMenu>(RimeMenu.empty);
  final _fieldKey = GlobalKey(debugLabel: 'composer-field');

  /// Android: the built-in input method has the hardware keys (switch on, 「内」, keyboard attached, engine ready).
  /// The field then tells the system input method there is nothing to type in ([TextInputType.none]), so 豆包,
  /// 微信输入法 and the rest show no bar, no candidates and no toolbar.
  bool get _ownsKeys {
    final r = _rime;
    return _android && r != null && r.enabled && r.builtin && r.status.keyboard && r.status.state == RimeState.ready;
  }

  /// What the last input connection was opened with; when it changes while the field has the caret, the field is
  /// read-only for one frame so the connection opens again with the new type (Android ignores a type change on a
  /// live connection).
  bool? _keysOwned;
  final _reconnecting = ValueNotifier<bool>(false);

  /// Type-to-compose letters waiting for the field to have the caret ([typeLetters]).
  String _typed = '';

  /// Synchronous to the end. While the engine is up every text edit of a key comes through here (commits,
  /// declined printable keys, a replayed ⌫ as [RimeUpdate.delete]), in the order typed; only edits made here are
  /// sent back to the iOS text input, so nothing native edits a stale copy behind them.
  void _onRime(RimeUpdate u) {
    if (_disposed) return;
    // A letter the engine declined (it was not composing): the same as one typed, so a latched ⌃ can take it.
    final declined = u.commit.length == 1 && _letter.hasMatch(u.commit) && u.preedit.isEmpty && _controller.rimePreedit.isEmpty;
    if (u.commit.isNotEmpty && !(declined && (handlers?.onLetter?.call(u.commit) ?? false))) _insertNow(u.commit);
    for (var i = 0; i < u.delete; i++) {
      _backspaceNow();
    }
    final r = _rime!;
    final live = r.enabled && r.builtin;
    _menu.value = live ? u.menu : RimeMenu.empty;
    _controller.rimePreedit = live ? u.preedit : ''; // an empty one lets the pending edits run
  }

  void _rimeChanged() {
    if (_disposed) return;
    final r = _rime!;
    final live = r.enabled && r.builtin;
    _followKeys();
    if (_live && !live) {
      // To 「系」 with the switch on: the app moving to a 「系」 session (configure flushes: the letters are
      // committed as typed), or the user's tap (toggleBuiltin cleared the engine's first: nothing comes). The
      // composition stays until the engine answers, so a read in between (the old panel's closing draft) waits
      // for the letters. Switched off: the engine stops and the composition goes.
      if (r.enabled && _controller.rimePreedit.isNotEmpty) {
        _menu.value = RimeMenu.empty;
        _flushRime();
      } else {
        _dropRime();
      }
    }
    _live = live;
    _sendActive();
  }

  void _sendActive() {
    final r = _rime!;
    final on = _focus.hasFocus && r.enabled;
    if (on && _typed.isNotEmpty) {
      _sendTyped();
      return;
    }
    if (on == _active) return;
    _active = on;
    r.setActive(this, on);
  }

  /// The held letters go to the engine with the activation; what it cannot take comes back as text.
  void _sendTyped() {
    final t = _typed;
    _typed = '';
    _active = true;
    _rime!.typeLetters(this, t).catchError((Object _) => t).then((left) {
      if (!_disposed && left.isNotEmpty) insert(left);
    });
  }

  /// The letters still held go in as text (the built-in input method is no longer there to take them).
  void _typedAsText() {
    if (_typed.isEmpty) return;
    final t = _typed;
    _typed = '';
    insert(t);
  }

  void _followKeys() {
    if (!_ownsKeys) _typedAsText();
    final owned = _ownsKeys;
    final was = _keysOwned;
    _keysOwned = owned;
    if (was == null || was == owned || !_focus.hasFocus) return;
    _reconnecting.value = true;
    SchedulerBinding.instance.addPostFrameCallback((_) {
      if (!_disposed) _reconnecting.value = false;
    });
    SchedulerBinding.instance.ensureVisualUpdate();
  }

  @override
  void typeLetters(String text) {
    if (text.isEmpty) return;
    if (!_ownsKeys) {
      insert(text);
      return;
    }
    _typed += text;
    if (_focus.hasFocus) _sendActive();
  }

  /// Commits the composition as typed; its update lands through [_onRime]. If that never comes (no plugin,
  /// no engine, a lost update), the composition is dropped here so the pending edits still run.
  void _flushRime() {
    final r = _rime;
    if (r == null || _flushing) return;
    _flushing = true;
    r.flush().catchError((Object _) => false).then((_) {
      _flushing = false;
      if (!_disposed && _controller.rimePreedit.isNotEmpty) _dropRime();
    });
  }

  void _dropRime() {
    _menu.value = RimeMenu.empty;
    _controller.rimePreedit = '';
  }

  void _controllerChanged() {
    if (_disposed) return;
    if (!_composing && _pending.isNotEmpty) {
      final todo = List.of(_pending);
      _pending.clear();
      for (final p in todo) {
        p.run();
      }
    }
    if (_undo.isNotEmpty && _controller.text != _undo.last.after) _undo.clear();
    if (_controller.text != _seen) {
      _seen = _controller.text;
      // Typing on an on-screen keyboard is no key event Flutter sees: the app lock's idle count hears of it here.
      userInput();
      handlers?.onChanged();
    }
  }

  void _focusChanged() {
    if (_rime != null) {
      if (_focus.hasFocus) _keysOwned = _ownsKeys; // the connection opening now takes the type of this build
      _sendActive();
      // Tapping the picture, closing the panel, the handoff: the letters typed so far stay.
      if (!_focus.hasFocus && _controller.rimePreedit.isNotEmpty) _flushRime();
    }
    handlers?.onFocus(_focus.hasFocus);
  }

  // Enter and Esc belong to the input method while it composes (and never reach the window's
  // shortcuts, where Esc leaves fullscreen).
  KeyEventResult _onKey(FocusNode node, KeyEvent e) {
    if (e is! KeyDownEvent && e is! KeyRepeatEvent) return KeyEventResult.ignored;
    final k = e.logicalKey;
    final hw = HardwareKeyboard.instance;
    if (e is KeyDownEvent && !_composing && !hw.isControlPressed && !hw.isAltPressed && !hw.isMetaPressed) {
      final label = k.keyLabel;
      if (_letter.hasMatch(label) && (handlers?.onLetter?.call(hw.isShiftPressed ? label.toUpperCase() : label.toLowerCase()) ?? false)) {
        return KeyEventResult.handled;
      }
    }
    // The writing panel's shortcut is the window's (it moves the caret to the picture): not the editor's key.
    if (!_composing && composerHotkey.matches(e, hw)) return KeyEventResult.ignored;
    // ⌃C with nothing selected: the bar's (it folds, A gets the ⌃C); a selection is still copied.
    if (k == LogicalKeyboardKey.keyC &&
        e is KeyDownEvent &&
        !_composing &&
        hw.isControlPressed &&
        !hw.isShiftPressed &&
        !hw.isAltPressed &&
        !hw.isMetaPressed &&
        _controller.selection.isCollapsed &&
        (handlers?.onInterrupt?.call() ?? false)) {
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.enter || k == LogicalKeyboardKey.numpadEnter) {
      // Ctrl+Enter when it is not the shortcut: neither a send nor a newline, as before.
      if (!_composing && hw.isControlPressed && !hw.isShiftPressed && !hw.isAltPressed && !hw.isMetaPressed) {
        return KeyEventResult.ignored;
      }
      if (_composing) return KeyEventResult.skipRemainingHandlers;
      if (hw.isShiftPressed) {
        _insertNow('\n');
      } else if (e is KeyDownEvent) {
        handlers?.onEnter();
      }
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.escape) {
      if (_composing) return KeyEventResult.skipRemainingHandlers;
      handlers?.onEscape();
      return KeyEventResult.handled;
    }
    if (k == LogicalKeyboardKey.arrowUp || k == LogicalKeyboardKey.arrowDown) {
      // Arrows while composing are the input method's (its candidates); with a modifier they select or jump.
      if (_composing || hw.isShiftPressed || hw.isAltPressed || hw.isMetaPressed || hw.isControlPressed) {
        return KeyEventResult.ignored;
      }
      final up = k == LogicalKeyboardKey.arrowUp;
      final v = _controller.value;
      final s = v.selection;
      final at = !s.isValid ? v.text.length : (up ? s.start : s.end);
      final edge = up ? !v.text.substring(0, at).contains('\n') : !v.text.substring(at).contains('\n');
      return edge && (handlers?.onArrow(up) ?? false) ? KeyEventResult.handled : KeyEventResult.ignored;
    }
    final mac = defaultTargetPlatform == TargetPlatform.macOS;
    if ((mac ? hw.isMetaPressed && !hw.isControlPressed : hw.isControlPressed && !hw.isMetaPressed) &&
        !hw.isAltPressed &&
        handlers?.onZoom != null) {
      final zoom = switch (k) {
        LogicalKeyboardKey.equal || LogicalKeyboardKey.add || LogicalKeyboardKey.numpadAdd => ZoomKey.bigger,
        LogicalKeyboardKey.minus || LogicalKeyboardKey.numpadSubtract => ZoomKey.smaller,
        LogicalKeyboardKey.digit0 || LogicalKeyboardKey.numpad0 => ZoomKey.reset,
        _ => null,
      };
      if (zoom != null) {
        handlers!.onZoom!(zoom);
        return KeyEventResult.handled;
      }
    }
    if (mac &&
        k == LogicalKeyboardKey.keyV &&
        hw.isMetaPressed &&
        !hw.isAltPressed &&
        !hw.isControlPressed) {
      if (e is KeyDownEvent) handlers?.onPaste();
      return KeyEventResult.handled;
    }
    return KeyEventResult.ignored;
  }

  @override
  Widget view(BuildContext context, {required EditorStyle style, required String hint, required double maxHeight}) {
    Widget field(double maxHeight) => ConstrainedBox(
      // Keeps the field's state when the candidate row comes and goes.
      key: _rime == null ? null : _fieldKey,
      constraints: BoxConstraints(maxHeight: maxHeight),
      child: Actions(
        actions: {UndoTextIntent: _UndoAll(this)},
        child: Focus(
          canRequestFocus: false,
          skipTraversal: true,
          onKeyEvent: _onKey,
          child: ValueListenableBuilder<bool>(
            valueListenable: _reconnecting,
            builder: (context, reconnecting, _) => ValueListenableBuilder<TextEditingValue>(
            valueListenable: _controller,
            builder: (context, value, _) {
              final rime = _controller.rimePreedit.isNotEmpty;
              final composing = (value.composing.isValid && !value.composing.isCollapsed) || rime;
              final soft = !hardwareKeyboard();
              final androidSend = soft && defaultTargetPlatform == TargetPlatform.android;
              final ownsKeys = _ownsKeys;
              // A tap during composition moves the caret, and the input method then commits its
              // preedit at the old spot and starts it again at the new one: every letter lands
              // twice. While composing, taps cannot reposition the caret.
              return AbsorbPointer(
                absorbing: composing,
                child: TextField(
                  key: const Key('composer-field'),
                  controller: _controller,
                  focusNode: _focus,
                  readOnly: reconnecting,
                  inputFormatters: [_LetterCatcher(this)],
                  contextMenuBuilder: _contextMenu,
                  minLines: 1,
                  maxLines: null,
                  // Android: the input method's Return key is 发送, for every input method. A floating keyboard on a
                  // tablet covers our 发送, and some (微信输入法) commit their Return as a newline; a multi-line field makes
                  // many show 换行 instead of the action, so the field tells them it is one line (it still wraps).
                  // With the built-in input method holding the hardware keys, none: the system one stays out.
                  keyboardType: ownsKeys ? TextInputType.none : (androidSend ? TextInputType.text : TextInputType.multiline),
                  // The iPad soft keyboard: its Return is a newline and 发送 sends (spec §8.4). With a hardware keyboard
                  // the key rules above hold, as on the desktop.
                  textInputAction: androidSend ? TextInputAction.send : (soft ? TextInputAction.newline : null),
                  // The send keeps the keyboard up for the next line (the default would close it).
                  onEditingComplete: androidSend ? () {} : null,
                  // An empty box's 发送 is no send: 微信输入法 and 豆包 keep unpicked pinyin in their own bar, and
                  // their 发送 then went out as a bare Return. The key bar's ⏎ still sends one.
                  onSubmitted: androidSend ? (_) => isEmpty ? null : handlers?.onEnter() : null,
                  style: (_controller.style = style).text.copyWith(color: style.color, shadows: const []),
                  cursorColor: style.cursor,
                  // Rime's composition is drawn at the caret, which would sit before it.
                  showCursor: rime ? false : null,
                  decoration: InputDecoration(
                    isCollapsed: true,
                    // 13 + 22 (one line) + 13 = 48
                    contentPadding: const EdgeInsets.symmetric(vertical: 13),
                    border: InputBorder.none,
                    enabledBorder: InputBorder.none,
                    focusedBorder: InputBorder.none,
                    hintText: rime ? null : hint,
                    hintStyle: style.text.copyWith(color: style.hintColor, shadows: const []),
                  ),
                ),
              );
            },
          ),
          ),
        ),
      ),
    );
    if (!kIsWeb && (defaultTargetPlatform == TargetPlatform.linux || defaultTargetPlatform == TargetPlatform.windows)) {
      return LinuxCandidatesSurface(
        key: ObjectKey(this),
        focus: _focus,
        controller: _controller,
        style: style.text.copyWith(color: style.color),
        maxHeight: maxHeight,
        // EditableText's overridable paste action also covers Shift+Insert. A
        // raw key handler outside TextField loses to its built-in shortcuts.
        child: Actions(
          actions: {
            PasteTextIntent: CallbackAction<PasteTextIntent>(onInvoke: (_) {
              handlers?.onPaste();
              return null;
            }),
          },
          child: field(maxHeight),
        ),
      );
    }
    final rime = _rime;
    if (rime == null) return field(maxHeight);
    return ListenableBuilder(
      listenable: rime,
      builder: (context, _) {
        if (!rime.enabled || !rime.status.keyboard) return field(maxHeight);
        // The row stays while the keyboard is there, empty or not: the panel does not jump as candidates come.
        final rowStyle = style.text.copyWith(color: style.color, shadows: const []);
        final row = RimeCandidateRow.heightFor(context, rowStyle);
        return Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            field(math.max(0.0, maxHeight - row)),
            // Part of the field for taps: on iOS a mouse, trackpad or Pencil tap outside the field unfocuses it,
            // which would commit the raw letters before the candidate's select arrives.
            TextFieldTapRegion(
              child: ValueListenableBuilder<RimeMenu>(
                valueListenable: _menu,
                builder: (context, menu, _) => RimeCandidateRow(link: rime, menu: menu, style: rowStyle),
              ),
            ),
          ],
        );
      },
    );
  }

  Widget _contextMenu(BuildContext context, EditableTextState editable) {
    final items = editable.contextMenuButtonItems;
    if (defaultTargetPlatform == TargetPlatform.linux || defaultTargetPlatform == TargetPlatform.windows) {
      final paste = ContextMenuButtonItem(
        type: ContextMenuButtonType.paste,
        onPressed: () {
          editable.hideToolbar();
          handlers?.onPaste();
        },
      );
      final at = items.indexWhere((item) => item.type == ContextMenuButtonType.paste);
      if (at >= 0) {
        items[at] = paste;
      } else {
        // Flutter only checks for text; the application can paste images/files too.
        final selectAll = items.indexWhere((item) => item.type == ContextMenuButtonType.selectAll);
        items.insert(selectAll < 0 ? items.length : selectAll, paste);
      }
    }
    return AdaptiveTextSelectionToolbar.buttonItems(anchors: editable.contextMenuAnchors, buttonItems: items);
  }

  @override
  void focus() => _focus.requestFocus();

  @override
  void chips(Map<int, String> labels) => _controller.labels = Map.of(labels);

  @override
  void unfocus() => _focus.unfocus();

  @override
  void setHandoff(bool active) {
    _handoff = active;
    _focus.canRequestFocus = !active;
    if (active) _focus.unfocus();
  }

  /// [change] on the text, now; with [undo] as one step that an undo takes back.
  void _write(_Change change, {bool undo = false}) {
    final before = _controller.value, now = change(before);
    if (identical(now, before)) return;
    if (undo) {
      _undo.add((before: before.copyWith(composing: TextRange.empty), after: now.text));
    } else {
      _undo.clear();
    }
    _controller.value = now;
  }

  /// [_write], after the commit while composing.
  void _edit(_Change change, {bool undo = false}) {
    if (_composing) {
      _queue(() => _write(change, undo: undo), change);
    } else {
      _write(change, undo: undo);
    }
  }

  /// The text with the changes that wait for the end of the composition, as if that ended now as typed.
  String get _coming {
    final changes = [for (final p in _pending) ?p.change];
    var v = _controller.value;
    if (changes.isEmpty) return v.text;
    final c = v.composing;
    if (c.isValid && !c.isCollapsed) v = TextEditingValue(text: v.text, selection: TextSelection.collapsed(offset: c.end));
    for (final change in changes) {
      v = change(v);
    }
    return v.text;
  }

  static _Change _inserted(String text) => (v) {
    final s = v.selection;
    final start = s.isValid ? s.start : v.text.length;
    final end = s.isValid ? s.end : v.text.length;
    return TextEditingValue(
      text: v.text.replaceRange(start, end, text),
      selection: TextSelection.collapsed(offset: start + text.length),
    );
  };

  static _Change _without(int mark) => (v) {
    final s = v.selection, at = v.text.indexOf(String.fromCharCode(mark));
    if (at < 0) return v;
    int moved(int offset) => offset > at ? offset - 1 : offset;
    return TextEditingValue(
      text: v.text.replaceRange(at, at + 1, ''),
      selection: s.copyWith(baseOffset: moved(s.baseOffset), extentOffset: moved(s.extentOffset)),
    );
  };

  /// The undo after [replaceAll] or [removeMark], if it is still due: false leaves the key to the field's own history.
  bool _undoAll() {
    if (!_canUndoAll) return false;
    _controller.value = _undo.removeLast().before;
    return true;
  }

  bool get _canUndoAll => _undo.isNotEmpty && !_composing && _controller.text == _undo.last.after;

  /// One ⌫ at the caret: a selection goes as a whole, else the grapheme before the caret; nothing at the start.
  void _backspaceNow() {
    final v = _controller.value;
    final s = v.selection.isValid ? v.selection : TextSelection.collapsed(offset: v.text.length);
    var start = s.start, end = s.end;
    if (s.isCollapsed) {
      if (end <= 0) return;
      start = end - v.text.substring(0, end).characters.last.length;
    }
    _controller.value = TextEditingValue(
      text: v.text.replaceRange(start, end, ''),
      selection: TextSelection.collapsed(offset: start),
    );
  }

  void _insertNow(String text) => _write(_inserted(text));

  @override
  String get text => _controller.text;

  @override
  TextSelection get selection => _controller.selection;

  @override
  set selection(TextSelection value) {
    if (_disposed) return;
    final n = _controller.text.length;
    _controller.selection = TextSelection(
      baseOffset: value.baseOffset.clamp(0, n),
      extentOffset: value.extentOffset.clamp(0, n),
    );
  }

  @override
  void rewrite(String Function(String text) change, {bool undo = false}) => _edit((v) {
    final text = change(v.text);
    return TextEditingValue(text: text, selection: TextSelection.collapsed(offset: text.length));
  }, undo: undo);

  @override
  void setText(String text) => rewrite((_) => text);

  @override
  void replaceAll(String text) => rewrite((_) => text, undo: true);

  @override
  void insert(String text) => _edit(_inserted(text));

  @override
  void removeMark(int mark) => _edit(_without(mark), undo: true);

  @override
  Future<String> read() {
    // Rime's composition never ends on its own. Once the field is gone (the panel closing reads the draft
    // with no blur first) or for the handoff, it is committed as typed before the read. While the field is
    // there, a read (the model's 1 s draft copy) leaves it alone: committing it would cut a word in half.
    // Letters never handed to the engine (the field never had the caret) are text by then.
    if (_typed.isNotEmpty && (_handoff || _fieldKey.currentContext == null)) _typedAsText();
    final rime = _controller.rimePreedit.isNotEmpty && (_handoff || _fieldKey.currentContext == null);
    if (!rime && (!_handoff || !_composing)) return SynchronousFuture(_coming);
    // Unfocus commits the local preedit. Read after that commit and any queued
    // insertions, before the native window becomes the draft's editor.
    final done = Completer<String>();
    _readers.add(done);
    _queue(() {
      _readers.remove(done);
      done.complete(_controller.text);
    });
    return done.future;
  }

  final _readers = <Completer<String>>[];

  @override
  bool get isEmpty => _controller.text.isEmpty && _pending.isEmpty && _typed.isEmpty;

  @override
  Future<String> take() {
    // Letters still waiting for the caret (sent before the field took it) go with this send, not the next.
    _typedAsText();
    if (!_composing) return SynchronousFuture(_takeNow());
    // Android keyboards keep the word being typed composing (underlined for suggestions) until a space or a
    // pick: that never ends on its own, so the send takes it as typed. The text is cleared below, and the
    // keyboard restarts on the new value, dropping its composition. Ending the composition first runs the
    // edits queued behind it (a 常用语 tap, an attachment mark) right here, in order, so they go with the send.
    // 同文输入法 (Trime) marks its caret inside the pinyin with U+2038 ‸: that mark is no text, so it is dropped from
    // the composition (only there).
    if (_takeComposing && _controller.rimePreedit.isEmpty) {
      final v = _controller.value, c = v.composing;
      final typed = c.textInside(v.text).replaceAll('‸', '');
      _controller.value = TextEditingValue(
        text: c.textBefore(v.text) + typed + c.textAfter(v.text),
        selection: TextSelection.collapsed(offset: c.start + typed.length),
      );
      return SynchronousFuture(_takeNow());
    }
    // Dart writes only after the commit: the take waits in line behind earlier edits.
    final done = Completer<String>();
    _takers.add(done);
    _queue(() {
      _takers.remove(done);
      done.complete(_takeNow());
    });
    return done.future;
  }

  String _takeNow() {
    final t = _controller.text;
    _controller.value = TextEditingValue.empty;
    return t;
  }

  final _takers = <Completer<String>>[];

  @override
  void dispose() {
    if (_disposed) return;
    _disposed = true;
    final text = _coming;
    _pending.clear();
    for (final c in _takers) {
      c.complete(text);
    }
    _takers.clear();
    for (final c in _readers) {
      c.complete(text);
    }
    _readers.clear();
    _controller.removeListener(_controllerChanged);
    _focus.removeListener(_focusChanged);
    _rime?.removeListener(_rimeChanged);
    _rime?.detach(this);
    _menu.dispose();
    _reconnecting.dispose();
    _controller.dispose();
    _focus.dispose();
  }
}

/// Shows each labelled block mark as a chip: a [WidgetSpan] is one character, like the mark it stands
/// for, so carets, selections and Backspace keep counting right. A copy out of the field carries the
/// mark itself; pasted back here it is dropped (the composer sends a block once).
class _ChipController extends TextEditingController {
  Map<int, String> _labels = const {};
  set labels(Map<int, String> v) {
    _labels = v;
    notifyListeners(); // the same text may now draw differently
  }

  EditorStyle? style;

  /// Rime's composition: drawn at the caret, underlined, never part of [text].
  String get rimePreedit => _rimePreedit;
  String _rimePreedit = '';
  set rimePreedit(String v) {
    if (v == _rimePreedit) return;
    _rimePreedit = v;
    notifyListeners();
  }

  @override
  TextSpan buildTextSpan({required BuildContext context, TextStyle? style, required bool withComposing}) {
    final t = text, look = this.style, pre = _rimePreedit;
    final chips = look != null && _labels.isNotEmpty && t.codeUnits.any(_labels.containsKey);
    if (!chips && pre.isEmpty) {
      return super.buildTextSpan(context: context, style: style, withComposing: withComposing);
    }
    final c = value.composing;
    final composing = withComposing && value.isComposingRangeValid;
    final under = style?.merge(const TextStyle(decoration: TextDecoration.underline)) ??
        const TextStyle(decoration: TextDecoration.underline);
    final out = <InlineSpan>[];
    // Text [a, b), the input method's part underlined as the plain field does.
    void run(int a, int b) {
      if (a >= b) return;
      final cs = composing ? c.start.clamp(a, b) : b, ce = composing ? c.end.clamp(a, b) : b;
      if (cs > a) out.add(TextSpan(text: t.substring(a, cs)));
      if (ce > cs) out.add(TextSpan(text: t.substring(cs, ce), style: under));
      if (b > ce) out.add(TextSpan(text: t.substring(ce, b)));
    }

    // Rime's composition goes in once, at the caret (the end when there is none).
    final s = value.selection;
    var at = pre.isEmpty ? -1 : (s.isValid ? s.start.clamp(0, t.length) : t.length);
    void segment(int a, int b) {
      if (a <= at && at <= b) {
        final p = at;
        at = -1;
        run(a, p);
        out.add(TextSpan(text: pre, style: under));
        run(p, b);
      } else {
        run(a, b);
      }
    }

    var start = 0;
    for (var i = 0; chips && i < t.length; i++) {
      final label = _labels[t.codeUnitAt(i)];
      if (label == null) continue;
      segment(start, i);
      start = i + 1;
      out.add(WidgetSpan(alignment: PlaceholderAlignment.middle, child: _Chip(label, look)));
    }
    segment(start, t.length);
    return TextSpan(style: style, children: out);
  }
}

/// A block in the text: its label in a dashed outline, as the chips above the text used to be.
class _Chip extends StatelessWidget {
  const _Chip(this.label, this.look);
  final String label;
  final EditorStyle look;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.symmetric(horizontal: 2),
    child: CustomPaint(
      foregroundPainter: DashedOutline(look.hintColor, 4, width: Theme.of(context).extension<RappTokens>()?.stroke ?? 1),
      child: ConstrainedBox(
        constraints: const BoxConstraints(maxWidth: 240),
        child: Padding(
          padding: const EdgeInsets.symmetric(horizontal: 6),
          child: Text(
            label,
            maxLines: 1,
            overflow: TextOverflow.ellipsis,
            style: look.text.copyWith(color: look.color, shadows: const []),
          ),
        ),
      ),
    ),
  );
}

/// ⌘Z (Ctrl+Z off macOS) right after [FlutterEditor.replaceAll] or [FlutterEditor.removeMark] gives back the text
/// before it; otherwise the field's own undo.
class _UndoAll extends Action<UndoTextIntent> {
  _UndoAll(this.editor);

  final FlutterEditor editor;

  @override
  bool isEnabled(UndoTextIntent intent) => editor._canUndoAll || (callingAction?.isEnabled(intent) ?? true);

  @override
  Object? invoke(UndoTextIntent intent) => editor._undoAll() ? null : callingAction?.invoke(intent);
}

/// A latched modifier catches a letter typed at the caret: the new value is the old one with exactly one ASCII letter
/// added there, inserted or as a fresh one-letter composing range. [EditorHandlers.onLetter] true: the old value stays.
/// A single-letter paste or autocorrect insert cannot be told apart from typing.
class _LetterCatcher extends TextInputFormatter {
  _LetterCatcher(this.editor);

  final FlutterEditor editor;

  @override
  TextEditingValue formatEditUpdate(TextEditingValue old, TextEditingValue now) {
    final on = editor.handlers?.onLetter;
    final c = now.selection.baseOffset;
    if (on == null || !now.selection.isCollapsed || c < 1 || c > now.text.length) return now;
    if (now.text.length != old.text.length + 1) return now;
    final ch = now.text[c - 1];
    if (!FlutterEditor._letter.hasMatch(ch) || now.text.replaceRange(c - 1, c, '') != old.text) return now;
    final fresh = !old.composing.isValid || old.composing.isCollapsed;
    final comp = now.composing;
    if (!(comp.isCollapsed || (fresh && comp.start == c - 1 && comp.end == c))) return now;
    return on(ch) ? old.copyWith(composing: TextRange.empty) : now;
  }
}
