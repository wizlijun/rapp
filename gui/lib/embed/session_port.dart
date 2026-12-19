// The Dart side of the `rapp/session` method channel (macOS only): calls into the runner's
// SessionPlugin, and the events it sends back. Arguments are maps; `sid` is the hub's sid.
import 'dart:async';
import 'dart:convert';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';

import '../l10n/embed/embed_words.dart';
import '../user_input.dart';
import 'state_rules.dart' show stateRulesLimit;
import 'clip_sync.dart' show ClipKeys;
import 'composer_hotkey.dart';
import 'voice_key_gate.dart';

/// A window's kind on A, with the same names as RappCore's `WindowKind`.
enum WindowKind {
  normal,
  dialog,
  floating,
  sheet,
  popover,
  menu,
  tooltip;

  /// Normal, dialog and floating windows have a title bar and get a tab; the rest are popups.
  bool get decorated => this == normal || this == dialog || this == floating;
}

/// One A window as the runner reports it.
class RemoteWindow {
  const RemoteWindow({
    required this.id,
    required this.parent,
    required this.kind,
    required this.title,
    required this.rect,
    required this.titleBar,
    required this.resizable,
    required this.focused,
    required this.texture,
    required this.visible,
    this.baseTexture,
    ui.Image? image,
    Rect? source,
    this.frames,
  // Keep public named arguments while the backing fields remain private.
  // ignore: prefer_initializing_formals
  }) : _image = image, _source = source;

  final int id;

  /// The window a popup belongs to; 0 for none.
  final int parent;
  final WindowKind kind;
  final String title;

  /// On A's canvas, in points, title bar included.
  final Rect rect;
  final double titleBar;
  final bool resizable;
  final bool focused;

  /// The Flutter texture showing this window; null if the runner has none for it.
  final int? texture;

  /// The low-resolution texture of the whole window under a zoomed view (iOS); null without one.
  final int? baseTexture;

  /// Linux frames share a decoded canvas image, cropped to this window.
  final ui.Image? _image;
  final Rect? _source;
  final ValueNotifier<WindowFrame?>? frames;
  ui.Image? get image => frames?.value?.image ?? _image;
  Rect? get source => frames?.value?.source ?? _source;
  bool get hasPicture => texture != null || image != null;

  /// The part of the window's content the texture shows, 0–1 from the top-left.
  final Rect visible;

  bool get decorated => kind.decorated;
}

/// Pixel updates are separate from window/session metadata and never rebuild the shell.
class WindowFrame {
  const WindowFrame(this.image, this.source);
  final ui.Image image;
  final Rect source;
}

/// One entry of A's clipboard history.
class ClipRow {
  const ClipRow(this.id, this.title, this.pickable, [ClipKind? kind])
      : kind = kind ?? (pickable ? ClipKind.text : ClipKind.unsupported);
  final int id;
  final String title;
  final bool pickable;
  final ClipKind kind;
}

/// What a clipboard entry holds.
enum ClipKind { text, image, files, data, unsupported }

/// One item of A's mirrored menu bar; `shortcut` is ready-made text like "⇧⌘S".
class MenuEntry {
  const MenuEntry({
    required this.title,
    this.enabled = true,
    this.checked = false,
    this.separator = false,
    this.shortcut,
    this.children = const [],
  });
  final String title;
  final bool enabled;
  final bool checked;
  final bool separator;
  final String? shortcut;
  final List<MenuEntry> children;
}

/// A composer block held by the runner (pasted image, long text, file…), shown as a chip.
class BlockChip {
  const BlockChip(this.n, this.label, {this.kind, this.bytes, this.text, this.name, this.mark, this.path});
  final int n;
  final String label;
  /// A composer's local UTF-16 marker, used only for native editor handoff.
  final int? mark;

  /// `text`, `image`, `data` or `file`; null from an older runner.
  final String? kind;
  final int? bytes;

  /// Full pasted text; only for `kind == 'text'`.
  final String? text;

  /// File name; only for `kind == 'file'`, and an image of a text terminal.
  final String? name;

  /// The copy here that is sent; only for an image or a file of a text terminal.
  final String? path;
}

/// What a composer paste or attach produced: text to insert, blocks to add, a status to show,
/// or nothing.
class PasteResult {
  const PasteResult({this.text, this.blocks = const [], this.status, this.of});
  final String? text;
  final List<BlockChip> blocks;
  final String? status;

  /// The paste, pick or drop it is the result of, as [AttachComingEvent.of] names it; null: it has no name.
  final Object? of;
}

/// A composer send finished: `sent` pieces went out, then `failure` if one failed.
class ComposerDone {
  const ComposerDone(this.sent, this.failure);
  final int sent;
  final String? failure;
}

/// `start`'s arguments: the hub's sid, port and token, and the starting stream choice.
class StartArgs {
  const StartArgs(this.sid, this.port, this.token, this.mode, this.fps, this.density);
  final Object sid;
  final int port;
  final String token;

  /// `duogray|duocolor|color16|gray4|color8`.
  final String mode;
  final int fps;

  /// `saver1x|adaptive|original`.
  final String density;
}

sealed class SessionEvent {
  const SessionEvent(this.sid);
  final Object sid;
}

class StreamChoiceEvent extends SessionEvent {
  const StreamChoiceEvent(super.sid, this.mode, this.density, this.fps, {this.smart = false});
  final bool smart;
  final String mode, density;
  final int fps;
}

class ReadyEvent extends SessionEvent {
  const ReadyEvent(super.sid, this.appName);
  final String appName;
}

class WindowsEvent extends SessionEvent {
  const WindowsEvent(super.sid, this.windows);

  /// Front to back, as A gives them.
  final List<RemoteWindow> windows;
}

/// A's focus region for window [window] (only asked for under 「智能」): [rects] in A window points,
/// at most 3; empty means the whole window.
class FocusRegionEvent extends SessionEvent {
  const FocusRegionEvent(super.sid, this.window, this.rects);
  final int window;
  final List<Rect> rects;
}

/// A says how far it lowered the stream below the choice: [level] 0 (not), 1 or 2 (§6.4).
class WeakEvent extends SessionEvent {
  const WeakEvent(super.sid, this.on, [int? level]) : level = level ?? (on ? 2 : 0);
  final bool on;
  final int level;
}

/// The session's own ping round trip over the whole path to A (protocol v9).
class RttEvent extends SessionEvent {
  const RttEvent(super.sid, this.ms);
  final int ms;
}

/// The whole path looks broken (pings unanswered), or answers again.
class StalledEvent extends SessionEvent {
  const StalledEvent(super.sid, this.on);
  final bool on;
}

class TrafficEvent extends SessionEvent {
  const TrafficEvent(super.sid, this.bytes, [this.frames = 0]);

  /// Bytes received in the last second.
  final int bytes;

  /// Picture frames received in the last second.
  final int frames;
}

class DisconnectedEvent extends SessionEvent {
  const DisconnectedEvent(super.sid, this.reason);

  /// The raw reason the link ended; `''` if none was given.
  final String reason;
}

class ClipsEvent extends SessionEvent {
  const ClipsEvent(super.sid, this.clips);

  /// Newest first.
  final List<ClipRow> clips;
}

class MenuEvent extends SessionEvent {
  const MenuEvent(super.sid, this.items);
  final List<MenuEntry> items;
}

/// The composer started or stopped sending (`sending`), or finished a send (`done`).
class ComposerStateEvent extends SessionEvent {
  const ComposerStateEvent(super.sid, {this.sending, this.done});
  final bool? sending;
  final ComposerDone? done;
}

/// Something to put into the composer (a clipboard entry's "insert").
class ComposerInsertEvent extends SessionEvent {
  const ComposerInsertEvent(super.sid, this.insert, {this.letter = false});
  final PasteResult insert;

  /// A type-to-compose letter typed in as text (the Linux client has no key replay): the panel taking the
  /// caret for it keeps the local input method as it is, so the letter is not split from the rest.
  final bool letter;
}

/// A compose letter on [sid]'s picture (type-to-compose): the runner held the key; open the writing panel,
/// take the caret, then ask for it back with [SessionPort.composeReplay].
class ComposeKeyEvent extends SessionEvent {
  const ComposeKeyEvent(super.sid, {this.ime = false});

  /// The key was typed with a Chinese (not ASCII) local input method, on a picture or text terminal that takes it
  /// (inline-ime §4.3 rule 6): the bar, or the panel when the app says so, opens for it.
  final bool ime;
}

/// The voice hotkey on [sid]'s picture moved: [phase] is what the native gate decided (hold started, released,
/// cancelled, or the held key was used as an edit key).
class VoiceKeyEvent extends SessionEvent {
  const VoiceKeyEvent(super.sid, this.phase);
  final VoiceKeyPhase phase;
}

/// Edits made in a native detached composer's draft, shared with the stage.
class ComposerDraftEvent extends SessionEvent {
  const ComposerDraftEvent(super.sid, {this.text, this.drop, this.send = false, this.retry = false, this.action,
    this.inline = false});
  final bool inline;
  final String? action;
  final bool retry;
  final String? text;
  final int? drop;
  final bool send;
}

/// File transfer status text; null when idle.
class TransferStatusEvent extends SessionEvent {
  const TransferStatusEvent(super.sid, this.status);
  final String? status;
}

/// Files for a terminal's writing panel are being got or copied; the picker, if there was one, is gone.
class AttachComingEvent extends SessionEvent {
  const AttachComingEvent(super.sid, [this.of]);

  /// Which paste, pick or drop: its result has the same ([PasteResult.of]).
  final Object? of;
}

enum TransferState { running, done, failed, cancelled }

/// One numbered transfer's progress; `down` is A to B.
class TransferProgressEvent extends SessionEvent {
  const TransferProgressEvent(
      super.sid, this.id, this.down, this.name, this.done, this.total, this.state, this.path, this.error,
      {this.kind});
  final int id;
  final bool down;

  /// The file name; empty for an upload that is not a file.
  final String name;
  final int done;
  final int total;
  final TransferState state;
  final String? path;
  final String? error;

  /// Only on uploads: what is sent. Only [ClipKind.files] lands in A's <data root>/files/transfers.
  final ClipKind? kind;
}

/// The session moved into its own windows, or back; `current` is the window to show on return.
/// Whether any of a detached session's native windows can be seen (not minimized, covered, or on
/// another Space).
class WindowVisibleEvent extends SessionEvent {
  const WindowVisibleEvent(super.sid, this.visible);
  final bool visible;
}

class DetachedEvent extends SessionEvent {
  const DetachedEvent(super.sid, this.detached, {this.current});
  final bool detached;
  final int? current;
}

/// The runner ended the session (its textures are already gone).
/// Input was refused because another device runs the session; [by] is '' for an unnamed one.
class InputBlockedEvent extends SessionEvent {
  const InputBlockedEvent(super.sid, this.by);
  final String by;
}

/// A's keyboard input source now (v8 hosts only). [ascii]: a plain keyboard layout, typing goes
/// straight through; false for an input method (Pinyin…), which may compose what A gets.
class InputSourceEvent extends SessionEvent {
  const InputSourceEvent(super.sid, this.id, this.name, this.ascii);
  final String id;
  final String name;
  final bool ascii;
}

/// A's screen is locked (or no longer); sent at ready and on every change (v10 hosts).
class ScreenLockedEvent extends SessionEvent {
  const ScreenLockedEvent(super.sid, this.locked);
  final bool locked;
}

/// A press on the picture was dropped because another app's window covers that point on A (v13):
/// [id] names the cover for [SessionPort.dismissCover], offered only when [dismissable].
class CoveredEvent extends SessionEvent {
  const CoveredEvent(super.sid, this.id, this.name, this.bundle, this.dismissable);
  final int id;
  final String name;
  final String bundle;
  final bool dismissable;
}

/// Another app came to the front on A just after input to this session (a click opened it, v13).
class AppOpenedEvent extends SessionEvent {
  const AppOpenedEvent(super.sid, this.bundle, this.name);
  final String bundle;
  final String name;
}

/// A's keyboard focus is (or no longer is) in a password field (v13; role only, never its text).
class SecureFocusEvent extends SessionEvent {
  const SecureFocusEvent(super.sid, this.on);
  final bool on;
}

/// A button in a detached native window's current host notice.
class HostNoticeActionEvent extends SessionEvent {
  const HostNoticeActionEvent(super.sid, this.action, this.epoch);
  final String action;
  final int epoch;
}

/// A hardware key took the latched modifiers (iOS: the runner's key router): the once ones are used up.
class LatchUsedEvent extends SessionEvent {
  const LatchUsedEvent(super.sid);
}

/// macOS: a hardware key typed into the picture went to A (not a repeat, no ⌘, not a modifier); the key bar folds.
class KeyTypedEvent extends SessionEvent {
  const KeyTypedEvent(super.sid);
}

/// The host's report of the app's state, read off its screen by the state rules (v16): the JSON as sent.
class AppStateEvent extends SessionEvent {
  const AppStateEvent(super.sid, this.json);
  final String json;
}

class ClosedEvent extends SessionEvent {
  const ClosedEvent(super.sid, this.reason);
  final String reason;
}

class _Bad implements Exception {
  const _Bad();
}

T _as<T>(Object? v) => v is T ? v : throw const _Bad();

Map<Object?, Object?> _map(Object? v) => _as<Map<Object?, Object?>>(v);

List<Object?> _list(Object? v) => _as<List<Object?>>(v);

double _double(Object? v) {
  final d = _as<num>(v).toDouble();
  return d.isFinite ? d : throw const _Bad();
}

WindowKind _kind(Object? v) {
  final name = _as<String>(v);
  return WindowKind.values.firstWhere((k) => k.name == name, orElse: () => throw const _Bad());
}

RemoteWindow _window(Object? v) {
  final m = _map(v);
  final visible = _list(m['visible']).map(_double).toList();
  if (visible.length != 4) throw const _Bad();
  return RemoteWindow(
    id: _as<int>(m['id']),
    parent: _as<int>(m['parent']),
    kind: _kind(m['kind']),
    title: _as<String>(m['title']),
    rect: Rect.fromLTWH(_double(m['x']), _double(m['y']), _double(m['w']), _double(m['h'])),
    titleBar: _double(m['titleBar']),
    resizable: _as<bool>(m['resizable']),
    focused: _as<bool>(m['focused']),
    texture: _as<int?>(m['texture']),
    baseTexture: _as<int?>(m['base']),
    visible: Rect.fromLTWH(visible[0], visible[1], visible[2], visible[3]),
  );
}

MenuEntry _menuEntry(Object? v) {
  final m = _map(v);
  final shortcut = _as<String?>(m['shortcut']);
  return MenuEntry(
    title: _as<String>(m['title']),
    enabled: _as<bool>(m['enabled']),
    checked: _as<bool>(m['checked']),
    separator: _as<bool>(m['separator']),
    shortcut: shortcut == null || shortcut.isEmpty ? null : shortcut,
    children: _list(m['children']).map(_menuEntry).toList(),
  );
}

PasteResult _paste(Map<Object?, Object?> m) => PasteResult(
      text: _as<String?>(m['text']),
      blocks: m['blocks'] == null
          ? const []
          : _list(m['blocks']).map((b) {
              final bm = _map(b);
              return BlockChip(
                _as<int>(bm['n']),
                _as<String>(bm['label']),
                kind: _as<String?>(bm['kind']),
                bytes: _as<int?>(bm['bytes']),
                text: _as<String?>(bm['text']),
                name: _as<String?>(bm['name']),
              );
            }).toList(),
      status: _as<String?>(m['status']),
    );

/// The event for one runner call; null for unknown methods and bad data (never throws).
SessionEvent? parseSessionEvent(String method, Object? args) {
  try {
    final m = _map(args);
    final Object sid = _as<Object>(m['sid']);
    switch (method) {
      case 'ready':
        return ReadyEvent(sid, _as<String>(m['appName']));
      case 'windows':
        return WindowsEvent(sid, _list(m['windows']).map(_window).toList());
      case 'focus':
        final raw = _list(m['rects']);
        if (raw.length > 3) return null;
        final rects = raw.map((r) {
          final q = _list(r).map(_double).toList();
          if (q.length != 4) throw const _Bad();
          return Rect.fromLTWH(q[0], q[1], q[2], q[3]);
        }).toList();
        return FocusRegionEvent(sid, _as<int>(m['window']), rects);
      case 'traffic':
        return TrafficEvent(sid, _as<int>(m['bytes']), _as<int?>(m['frames']) ?? 0);
      case 'weak':
        final on = _as<bool?>(m['on']) ?? false;
        final level = _as<int?>(m['level']);
        return WeakEvent(sid, on, level?.clamp(0, 2));
      case 'rtt':
        return RttEvent(sid, _as<int>(m['ms']));
      case 'stalled':
        return StalledEvent(sid, _as<bool>(m['on']));
      case 'disconnected':
        return DisconnectedEvent(sid, _as<String?>(m['reason']) ?? '');
      case 'clipboard':
        return ClipsEvent(sid, _list(m['clips']).map((c) {
          final cm = _map(c);
          final pickable = _as<bool>(cm['pickable']);
          final k = cm['kind'];
          final kind = ClipKind.values.where((v) => v.name == k).firstOrNull;
          return ClipRow(_as<int>(cm['id']), _as<String>(cm['title']), pickable, kind);
        }).toList());
      case 'menu':
        return MenuEvent(sid, _list(m['items']).map(_menuEntry).toList());
      case 'composer':
        final sending = _as<bool?>(m['sending']);
        final done = m['done'] == null ? null : _map(m['done']);
        if (sending == null && done == null) return null;
        return ComposerStateEvent(sid,
            sending: sending,
            done: done == null ? null : ComposerDone(_as<int>(done['sent']), _as<String?>(done['failure'])));
      case 'composer_insert':
        if (m['text'] == null && m['blocks'] == null && m['status'] == null) return null;
        return ComposerInsertEvent(sid, _paste(m));
      case 'compose_key':
        return ComposeKeyEvent(sid, ime: m['ime'] == true);
      case 'voice_key':
        final phase = VoiceKeyPhase.values.asNameMap()[m['phase']];
        return phase == null ? null : VoiceKeyEvent(sid, phase);
      case 'transfer_status':
        return TransferStatusEvent(sid, _as<String?>(m['status']));
      case 'transfer':
        final dir = _as<String>(m['dir']);
        if (dir != 'down' && dir != 'up') return null;
        final state = TransferState.values.where((v) => v.name == m['state']).firstOrNull;
        if (state == null) return null;
        return TransferProgressEvent(sid, _as<int>(m['id']), dir == 'down', _as<String>(m['name']),
            _as<int>(m['done']), _as<int>(m['total']), state, _as<String?>(m['path']), _as<String?>(m['error']),
            kind: ClipKind.values.where((v) => v.name == m['kind']).firstOrNull);
      case 'detached':
        return DetachedEvent(sid, _as<bool>(m['detached']), current: _as<int?>(m['current']));
      case 'window_visible':
        return WindowVisibleEvent(sid, _as<bool>(m['visible']));
      case 'input_blocked':
        return InputBlockedEvent(sid, _as<String?>(m['by']) ?? '');
      case 'input_source':
        return InputSourceEvent(sid, _as<String>(m['id']), _as<String>(m['name']), _as<bool>(m['ascii']));
      case 'screen_locked':
        return ScreenLockedEvent(sid, _as<bool>(m['locked']));
      case 'covered':
        return CoveredEvent(sid, _as<int>(m['id']), _as<String>(m['name']), _as<String>(m['bundle']),
            _as<bool>(m['dismissable']));
      case 'app_opened':
        return AppOpenedEvent(sid, _as<String>(m['bundle']), _as<String>(m['name']));
      case 'secure_focus':
        return SecureFocusEvent(sid, _as<bool>(m['on']));
      case 'latch_used':
        return LatchUsedEvent(sid);
      case 'key_typed':
        return KeyTypedEvent(sid);
      case 'app_state':
        return AppStateEvent(sid, _as<String>(m['json']));
      case 'closed':
        return ClosedEvent(sid, _as<String>(m['reason']));
    }
  } on _Bad {
    return null;
  }
  return null;
}

/// What still goes to A while the app is locked (app lock): everything but the user's input. A press of a key or a
/// button, a wheel, a drop, the writing panel's words, a clipboard or menu pick, a system password, closing a cover or a
/// window are held back; a release still goes, so nothing stays held on A.
bool goesWhileLocked(String method, Map<String, Object?> args) => switch (method) {
      'key' || 'key_event' => args['down'] == false,
      'mouse' => args['kind'] == 'up',
      'scroll' || 'latch' || 'composer_send' || 'clip_pick' || 'menu_pick' || 'unlock' || 'dismiss_cover' ||
      'select_input' || 'close_window' || 'move_top_left' || 'drop_files' => false,
      _ => true,
    };

/// The calls that carry the user's own input to A (the app lock's idle count hears of them, [userInput]).
const sentByUser = {'mouse', 'scroll', 'key', 'key_event', 'composer_send', 'clip_pick', 'menu_pick', 'drop_files'};

/// The runner's embedded sessions. Every method is one channel call with the same name in
/// snake case; [invoke] carries it (the real channel, or a fake that records it).
abstract class SessionPort {
  bool get supportsDetach => true;
  bool handleKeyEvent(Object sid, KeyEvent event) => false;
  void dropTarget(Object? sid) {}
  void dispose() {}
  Stream<SessionEvent> get events;

  @protected
  Future<Object?> invoke(String method, Map<String, Object?> args);

  void _send(String method, Map<String, Object?> args) {
    if (_locked && !goesWhileLocked(method, args)) return;
    if (sentByUser.contains(method)) userInput();
    // Fire and forget: the runner ignores calls for sessions it no longer has.
    unawaited(invoke(method, args).then<void>((_) {}, onError: (Object _) {}));
  }

  bool _locked = false;

  /// The app is behind its lock screen ([setLocked]).
  @protected
  bool get locked => _locked;

  /// The app locked (app lock) or opened again. Locked, A first gets the releases of the keys it holds; then no key
  /// and no voice hotkey goes to any session, and the calls [goesWhileLocked] refuses are dropped here, until it opens.
  void setLocked(bool locked) {
    _locked = locked;
    unawaited(invoke('set_locked', {'locked': locked}).then<void>((_) {}, onError: (Object _) {}));
  }

  /// Must come first (textures register only after it); returns the double-click interval in ms.
  Future<int> init() async {
    final r = await invoke('init', const {});
    final ms = r is Map ? r['doubleClickMs'] : null;
    return ms is int ? ms : 500;
  }

  /// Connects to the hub's local port for this session; throws if the runner refuses.
  Future<void> start(StartArgs a) async {
    await invoke('start', {
      'sid': a.sid, 'port': a.port, 'token': a.token, 'mode': a.mode, 'fps': a.fps, 'density': a.density,
    });
  }

  /// Stop a local worker when the hub loses the link before the worker notices.
  void freeze(Object sid, String reason) {}

  /// The system is short of memory (iOS): the disconnected [sid] off the stage lets go of its window
  /// pictures. The runner ignores it elsewhere.
  void dropTextures(Object sid) => _send('drop_textures', {'sid': sid});

  /// Native Linux windows mirror the shared writing-panel preferences.
  bool get supportsInlineNativeComposer => false;
  void nativeComposerOptions(Object sid, {required bool allowed, required bool compose, required double scale,
    Map<String, Object> style = const {}}) {}
  void nativeComposerDraft(Object sid, String text) {}
  void nativeComposerInsert(Object sid, String? text, List<BlockChip> blocks) {}
  void nativeHostNotice(Object sid, {required int epoch, required String text,
    required List<Map<String, String>> actions}) {}

  void close(Object sid) => _send('close', {'sid': sid});

  /// `kind`: `down|up|drag|move`; `button`: `left|right`; A points from the window's top-left.
  void mouse(Object sid, int window, String kind, String button, double x, double y, int clicks) =>
      _send('mouse', {'sid': sid, 'window': window, 'kind': kind, 'button': button, 'x': x, 'y': y, 'clicks': clicks});

  void scroll(Object sid, int window, double x, double y, double dx, double dy) =>
      _send('scroll', {'sid': sid, 'window': window, 'x': x, 'y': y, 'dx': dx, 'dy': dy});

  /// A press and a release of one key (macOS key code, CGEventFlags modifiers).
  void key(Object sid, int keyCode, int modifiers) =>
      _send('key', {'sid': sid, 'keyCode': keyCode, 'modifiers': modifiers});

  /// Only the press ([down]) or only the release of one key; the runner does not track it, so every down sent needs
  /// its up (a sticky modifier of the app key row).
  void keyEvent(Object sid, int keyCode, int modifiers, {required bool down}) =>
      _send('key_event', {'sid': sid, 'keyCode': keyCode, 'modifiers': modifiers, 'down': down});

  /// The modifiers the hardware keyboard's next key carries (iOS/Linux; a no-op on macOS).
  void latch(Object sid, int modifiers) => _send('latch', {'sid': sid, 'modifiers': modifiers});

  /// The session whose picture has keyboard focus; null for none.
  /// [compose]: a letter on this picture opens the writing panel (sent only when true).
  /// [bar]: a printable key typed with a Chinese local input method opens the inline bar (inline-ime §4.3).
  void pictureFocus(Object? sid, {bool compose = false, bool voice = false, bool bar = false}) => _send(
      'picture_focus', {'sid': sid, if (compose) 'compose': true, if (voice) 'voice': true, if (bar) 'bar': true});

  /// The text terminal [sid]'s stage has the keys and its inline bar may open (null: none). The macOS runner holds
  /// a printable key typed with a Chinese local input method there and asks for the bar (`compose_key`, `ime`).
  void termFocus(Object? sid) => _send('term_focus', {'sid': sid});

  /// The inline bar of [sid] has the caret (null: none): the voice hotkey held there starts voice input (macOS), as
  /// on the picture. [voice]: voice input is set up.
  void barFocus(Object? sid, {bool voice = false}) => _send('bar_focus', {'sid': sid, if (voice) 'voice': true});

  /// Tells native which key starts hold-to-talk on the picture (macOS).
  void setVoiceHotkey(VoiceHotkey h) => _send('set_voice_hotkey', {'hotkey': h.toJson()});

  /// The writing panel's shortcut, which the picture keeps from A (macOS's runner routes keys itself).
  void setComposerHotkey(ComposerHotkey h) => _send('set_composer_hotkey', {'hotkey': h.toJson()});

  /// The voice input for [sid]'s picture is over: native may go back to passing keys through.
  void voiceEnd(Object sid) => _send('voice_end', {'sid': sid});

  /// The held compose letter goes back into rApp's window, now that the editor has the caret.
  void composeReplay(Object sid) => _send('compose_replay', {'sid': sid});

  void resize(Object sid, int window, int w, int h) =>
      _send('resize', {'sid': sid, 'window': window, 'w': w, 'h': h});

  /// Which part of [window] is seen ([rect] in content points, [zoom] the factor); window 0 = the whole of it.
  void setView(Object sid, int window, Rect rect, double zoom) => _send(
      'set_view', {'sid': sid, 'window': window, 'x': rect.left, 'y': rect.top, 'w': rect.width, 'h': rect.height, 'zoom': zoom});

  void selectWindow(Object sid, int window) => _send('select_window', {'sid': sid, 'window': window});

  void setStream(Object sid, String mode, int fps, String density, {bool pinned = false, bool focus = false}) =>
      _send('set_stream', {
        'sid': sid, 'mode': mode, 'fps': fps, 'density': density,
        if (pinned) 'pinned': true,
        if (focus) 'focus': true,
      });

  void moveTopLeft(Object sid, int window) => _send('move_top_left', {'sid': sid, 'window': window});

  /// Presses A window [window]'s close button (a child window; not the session's end).
  void closeWindow(Object sid, int window) => _send('close_window', {'sid': sid, 'window': window});

  /// Switches A's input source to [id]; '' is the plain English (ASCII) keyboard layout.
  void selectInput(Object sid, String id) => _send('select_input', {'sid': sid, 'id': id});

  /// Pauses (false) or resumes (true) the English-first switch before a key-down.
  void autoEnglish(Object sid, bool on) => _send('auto_english', {'sid': sid, 'on': on});

  /// Types A's system password into its lock screen (a desktop session; A drops it when unlocked).
  void unlock(Object sid, String password) => _send('unlock', {'sid': sid, 'password': password});

  /// Asks A to close the cover [id] of a [CoveredEvent] (A refuses system prompts itself).
  void dismissCover(Object sid, int id) => _send('dismiss_cover', {'sid': sid, 'id': id});

  /// Gives the host the state rules for this session's app: a resolved pack's JSON, at most [stateRulesLimit] bytes
  /// (a bigger one is not sent: the Linux session process drops the link on a bad command). '' means none.
  void stateRules(Object sid, String json) {
    if (utf8.encode(json).length > stateRulesLimit) return;
    _send('state_rules', {'sid': sid, 'json': json});
  }

  /// A line over the top of the session's own windows; '' for none (no-op without detach).
  void setBanner(Object sid, String text) => _send('set_banner', {'sid': sid, 'text': text});

  void menuPick(Object sid, List<int> path) => _send('menu_pick', {'sid': sid, 'path': path});

  /// The session in use on this device: its window in front and this app in front; null for none (SF-261212-04).
  /// Only a copy made there comes to this device's clipboard. [carrier] has the machine's clipboard when [sid] is
  /// another of its screens. [keys]: how that machine reads keys; [clipSet]: it takes `clip_set`; [clipMenu]: it
  /// takes `clip_hold` for its right-click menu's 「粘贴」 (SF-261212-06).
  void clipboardActive(Object? sid, {Object? carrier, ClipKeys keys = ClipKeys.mac, bool clipSet = false, bool clipMenu = false}) =>
      _send('clipboard_active', {'sid': sid, 'carrier': carrier ?? sid, 'keys': keys.name, 'clip_set': clipSet, 'clip_menu': clipMenu});

  void clipPick(Object sid, int clip, bool insert) =>
      _send('clip_pick', {'sid': sid, 'clip': clip, 'insert': insert});

  Future<PasteResult> composerPaste(Object sid) => _pasteCall('composer_paste', sid);

  Future<PasteResult> composerAttach(Object sid) => _pasteCall('composer_attach', sid);

  Future<PasteResult> _pasteCall(String method, Object sid) async {
    try {
      final r = await invoke(method, {'sid': sid});
      return r is Map ? _paste(_map(r)) : const PasteResult();
    } on _Bad {
      return const PasteResult();
    } on PlatformException {
      return const PasteResult();
    } on MissingPluginException {
      return const PasteResult();
    }
  }

  /// `pieces`: `{'text': …}` or `{'block': n}`, in send order.
  void composerSend(Object sid, List<Map<String, Object>> pieces) =>
      _send('composer_send', {'sid': sid, 'pieces': pieces});

  void nativeComposerSubmitted(Object sid, {bool taken = true, bool retry = false}) =>
      _send('composer_submitted', {'sid': sid, 'taken': taken, 'retry': retry});

  void composerDropBlock(Object sid, int block) => _send('composer_drop_block', {'sid': sid, 'block': block});

  /// One transfer (`id`), or all of the session's when null.
  void cancelTransfer(Object sid, {int? id}) =>
      _send('cancel_transfer', {'sid': sid, 'id': ?id});

  /// Fetches A's clip `clip` into a copy held by the runner; the copy's number, or why not.
  Future<({int? copy, String? error})> fetchClip(Object sid, int clip) async {
    final ({int? copy, String? error}) down = (copy: null, error: embedNow.sessionPortNoRunner);
    try {
      final r = await invoke('fetch_clip', {'sid': sid, 'clip': clip});
      if (r is! Map) return down;
      final copy = r['copy'];
      if (copy is int) return (copy: copy, error: null);
      final error = r['error'];
      return error is String ? (copy: null, error: error) : down;
    } on PlatformException {
      return down;
    } on MissingPluginException {
      return down;
    }
  }

  /// Puts the copy on this Mac's clipboard; false if it is gone.
  Future<bool> copyLocal(int copy) => _boolCall('copy_local', {'copy': copy});

  /// Writes copy `copy` into the data dir (text under [textDir], everything else under [fileDir]);
  /// the path written, or null if it could not be.
  Future<String?> savePin(int copy, {required String textDir, required String fileDir, required String stem}) async {
    try {
      final r = await invoke('pin_save', {'copy': copy, 'text_dir': textDir, 'file_dir': fileDir, 'stem': stem});
      final path = r is Map ? r['path'] : null;
      return path is String ? path : null;
    } on PlatformException {
      return null;
    } on MissingPluginException {
      return null;
    }
  }

  /// Reads a saved copy at [path] back into a new copy held by the runner; null if it cannot be read.
  Future<({int copy, ClipKind kind})?> loadPin(String path) async {
    try {
      final r = await invoke('pin_load', {'path': path});
      if (r is! Map) return null;
      final copy = r['copy'];
      final kind = const {
        'text': ClipKind.text,
        'image': ClipKind.image,
        'files': ClipKind.files,
        'data': ClipKind.data,
      }[r['kind']];
      return copy is int && kind != null ? (copy: copy, kind: kind) : null;
    } on PlatformException {
      return null;
    } on MissingPluginException {
      return null;
    }
  }

  void dropCopy(int copy) => _send('drop_copy', {'copy': copy});

  /// Shows the file in Finder; false if it is gone.
  Future<bool> reveal(String path) => _boolCall('reveal', {'path': path});

  Future<bool> _boolCall(String method, Map<String, Object?> args) async {
    try {
      return await invoke(method, args) == true;
    } on PlatformException {
      return false;
    } on MissingPluginException {
      return false;
    }
  }

  Future<void> detach(Object sid, {String text = '', List<BlockChip> blocks = const []}) async {
    await invoke('detach', {
      'sid': sid, 'text': text,
      'blocks': [for (final b in blocks) {'n': b.n, 'label': b.label, if (b.mark != null) 'mark': b.mark}],
    });
  }

  void attach(Object sid) => _send('attach', {'sid': sid});

  void raiseDetached(Object sid) => _send('raise_detached', {'sid': sid});

  /// Hides a detached session's windows (out of the scope, scope spec §4.4) or shows them again where they were,
  /// without taking the focus; the session goes on either way. Its [WindowVisibleEvent] follows.
  void setDetachedHidden(Object sid, bool hidden) => _send('set_detached_hidden', {'sid': sid, 'hidden': hidden});

  void setHidden(Object sid, List<int> windows) => _send('set_hidden', {'sid': sid, 'windows': windows});
}

/// The real port: the `rapp/session` channel to the macOS runner's SessionPlugin.
class ChannelSessionPort extends SessionPort {
  ChannelSessionPort([MethodChannel channel = const MethodChannel('rapp/session')]) : _channel = channel {
    _channel.setMethodCallHandler((call) async {
      // The runner saw input that never reached Flutter (a detached window, keys it routes itself), at most every 5 s.
      if (call.method == 'activity') return userInput();
      final e = parseSessionEvent(call.method, call.arguments);
      if (e != null) _events.add(e);
    });
  }

  final MethodChannel _channel;
  final _events = StreamController<SessionEvent>.broadcast();

  @override
  Stream<SessionEvent> get events => _events.stream;

  @override
  Future<Object?> invoke(String method, Map<String, Object?> args) => _channel.invokeMethod<Object?>(method, args);
}
