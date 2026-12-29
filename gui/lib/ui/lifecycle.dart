// The lifecycle of an embedded session: its record, the words for why it ended, its lamp.
import '../embed/remote_session.dart';
import '../embed/stream_choice.dart';
import '../history/record_id.dart';
import '../hub_client.dart';
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';
import '../term/term_id.dart' show isTermApp;
import '../term/term_wire.dart' show noSuchTextTerminal;
import 'lamp.dart';
import 'term_status.dart';

/// This file's words: made outside a widget, so in the language the app showed last.
UiAL10n get _w => lookupUiAL10n(currentLanguage.locale);

/// Hub messages the user can meet in the hint, in plain words.
Map<String, String> get hubWords {
  final w = _w;
  return {
    'rapp-hub exited': w.lifecycleHubExited,
    hubRestartFailed: w.lifecycleHubRestartFailed,
    'unknown sid': w.lifecycleSessionEnded,
  };
}

String hubWord(String message) => hubWords[message] ?? message;

enum Phase { connecting, live, disconnected }

class SessionRecord {
  SessionRecord(this.id, this.app, this.appName, this.path);
  final String id;
  final String app;
  String appName;
  String path;
  Phase phase = Phase.connecting;

  /// The hub sid connected (or connecting) now.
  Object? sid;

  /// While reconnecting, the old sid whose last frame stays on show (R10).
  Object? lastSid;
  String? reason;
  int seq = 0;
  bool userDisconnect = false;

  /// Down for a network reason: the stage keeps its picture, frozen, until the reconnect's new
  /// session swaps in (offline-freeze spec).
  bool frozen = false;

  /// The network reason [frozen] was set for: a 「停止」 of the try in flight goes back to it, so the
  /// stage stays frozen under the bar with 「重连」 (offline-freeze spec).
  String? frozeFor;

  /// Ended while reconnecting (R14).
  bool ending = false;
  StreamChoice choice = startChoice;

  /// The user picked the stream by hand: it stays pinned across reconnects.
  bool pinned = false;
  int? window;

  /// Reconnecting by itself: the failed tries so far, and when the next one is due. Null: not.
  (int attempt, DateTime at)? retry;

  /// 「停止」 was pressed while an automatic try was in flight: its result is not wanted.
  bool stopped = false;

  String get key => '$id/$app';

  /// The desktop of a device that follows its screen is opened as the owner's own, not as what is on the screen
  /// (spec 2026-12-08 login window §4); kept across reconnects.
  bool own = false;

  /// What was on the screen (`ScreenInfo.key`) when this record's session was opened; null when it was not asked.
  String? screenKey;

  /// This record's last open asked to follow the screen (`follow`). False for one sent before the device said it
  /// follows its screen: the device gave the owner's own desktop then, whoever is on the screen.
  bool askedFollow = false;

  /// This opening of the session (it stays across reconnects); in every input record.
  final String run = newRecordId();
}

const _takenOver = 'host says: taken over';
const _takenOverBy = 'host says: taken over by ';

String _stripClient(String raw) => raw.startsWith('rapp-client: ') ? raw.substring('rapp-client: '.length) : raw;

/// The host says another device took the session over (optional `rapp-client: ` prefix).
bool takenOver(String? raw) => raw != null && _stripClient(raw).startsWith(_takenOver);

/// 「拿回来」 for a taken-over session, else 「重连」.
String reconnectLabel(String? raw) => takenOver(raw) ? _w.lifecycleTakeBack : _w.lifecycleReconnect;

/// 「这个窗口在 X 上打开了」, X the name after `taken over by `; unnamed: 「这个窗口在另一台设备上打开了」.
String _takenWords(String raw) {
  final r = _stripClient(raw);
  final name = r.startsWith(_takenOverBy) ? r.substring(_takenOverBy.length).trim() : '';
  return name.isEmpty ? _w.lifecycleWindowElsewhere : _w.lifecycleWindowOn(name);
}

/// A taken-over session's card word: 「在 X 上开着」, unnamed 「在别的设备上开着」.
String takenOverWhere(String raw) {
  final r = _stripClient(raw);
  final name = r.startsWith(_takenOverBy) ? r.substring(_takenOverBy.length).trim() : '';
  return name.isEmpty ? _w.lifecycleOpenElsewhere : _w.lifecycleOpenOn(name);
}

/// The device wants its password (again): none was sent, it was wrong, or the device changed it and closed
/// the link. The way back is 「输入密码」; nothing retries by itself.
bool needsPassword(String? raw) =>
    raw != null && (raw.contains('password required') || raw.contains('bad password') || raw.contains('password changed'));

/// Why the sessions of a device were closed when the user folded it on 全景 (SF-261212-11). Opening the device again
/// (「重连」) brings them back.
const deviceFoldedReason = 'device folded';

/// Why a session ended, as a kind: what the reconnect rules decide on (i18n spec §1.4 D3); [disconnectWord] says it in
/// words. [dropOf] reads the raw reasons the hub, the device and the relay send (those stay English, B class).
enum Drop {
  none,
  takenOver,
  user,
  background,
  folded,
  remoteQuit,
  passwordChanged,
  passwordRequired,
  badPassword,
  relayNotSet,
  relayUnreachable,
  relayIdentity,
  keyChanged,
  badKey,
  hostKeyMismatch,
  notTrusted,
  unknownId,
  idGone,
  badAddress,
  locked,
  relayLimit,
  relayClosed,
  peerOffline,
  noAddress,
  timeout,
  networkDown,
  guiNotConnected,
  sessionEnded,
  other,
}

/// The kind of a raw reason; matched in order.
Drop dropOf(String? raw) {
  if (raw == null || raw.isEmpty) return Drop.none;
  if (takenOver(raw)) return Drop.takenOver;
  if (raw == 'user') return Drop.user;
  // The iPad app went to the background (iPad spec §9.1): the picture stays frozen, coming back reconnects.
  if (raw == 'background') return Drop.background;
  if (raw == deviceFoldedReason) return Drop.folded;
  if (raw.startsWith('host says: ') && raw.endsWith('quit')) return Drop.remoteQuit;
  // Before 「密码不对」 and the network words: a link closed for a new password is not a wrong one.
  if (raw.contains('password changed')) return Drop.passwordChanged;
  if (raw.contains('password required')) return Drop.passwordRequired;
  if (raw.contains('bad password')) return Drop.badPassword;
  if (raw.contains('relay not set')) return Drop.relayNotSet;
  if (raw.contains('relay unreachable')) return Drop.relayUnreachable;
  if (raw.contains('relay identity mismatch')) return Drop.relayIdentity;
  if (raw.contains('key changed')) return Drop.keyChanged;
  if (raw.contains('bad key')) return Drop.badKey;
  if (raw.contains('host key mismatch')) return Drop.hostKeyMismatch;
  if (raw.contains('not trusted')) return Drop.notTrusted;
  // Gone for sure only when the hub says so: the relay knew the ID earlier in this run (rust/hub/src/link.rs ID_GONE).
  // Any other `unknown id` may as well be a device that is off.
  if (raw.contains('this ID is gone')) return Drop.idGone;
  if (raw.contains('unknown id')) return Drop.unknownId;
  if (raw.contains('bad address')) return Drop.badAddress;
  if (raw.contains('locked, retry in')) return Drop.locked;
  // The relay's one-word replies; `closed` (入网已关闭) is not `connection closed`.
  if (raw == 'limit' || raw.endsWith(': limit')) return Drop.relayLimit;
  if (raw == 'closed' || raw.endsWith(': closed')) return Drop.relayClosed;
  if (raw.contains('offline') || raw.contains('no path to')) return Drop.peerOffline;
  if (raw.contains('no address')) return Drop.noAddress;
  if (raw.contains('timed out') || raw.contains('no reply')) return Drop.timeout;
  if (raw == 'connection closed' ||
      raw == 'the host closed the connection' ||
      raw.startsWith('connection error:') ||
      raw.startsWith('connection failed:') ||
      raw.startsWith('send failed:') ||
      raw.startsWith('cannot reach ')) {
    return Drop.networkDown;
  }
  if (raw == 'GUI did not connect') return Drop.guiNotConnected;
  // A terminal's device says its session is gone.
  if (raw == 'session ended') return Drop.sessionEnded;
  return Drop.other;
}

/// Plain words for why a session ended (R8), by [dropOf].
String disconnectWord(String? raw) {
  final w = _w;
  return switch (dropOf(raw)) {
    Drop.none => hubWord(''),
    Drop.takenOver => _takenWords(raw!),
    Drop.user => w.lifecycleDropUser,
    Drop.background => w.lifecycleDropBackground,
    Drop.folded => w.lifecycleDropFolded,
    Drop.remoteQuit => w.lifecycleDropRemoteQuit,
    Drop.passwordChanged => w.lifecycleDropPasswordChanged,
    Drop.passwordRequired => w.lifecycleDropPasswordRequired,
    Drop.badPassword => w.lifecycleDropBadPassword,
    Drop.relayNotSet => w.lifecycleDropRelayNotSet,
    Drop.relayUnreachable => w.lifecycleDropRelayUnreachable,
    Drop.relayIdentity => w.lifecycleDropRelayIdentity,
    Drop.keyChanged => w.lifecycleDropKeyChanged,
    Drop.badKey => w.lifecycleDropBadKey,
    Drop.hostKeyMismatch => w.lifecycleDropHostKeyMismatch,
    Drop.notTrusted => w.lifecycleDropNotTrusted,
    Drop.unknownId => w.lifecycleDropUnknownId,
    Drop.idGone => w.lifecycleDropIdGone,
    Drop.badAddress => w.lifecycleDropBadAddress,
    Drop.locked => switch (int.tryParse(RegExp(r'locked, retry in (\d+)s').firstMatch(raw!)?.group(1) ?? '')) {
        null => w.lifecycleDropLocked,
        final secs => w.lifecycleDropLockedFor(secs),
      },
    Drop.relayLimit => w.lifecycleDropRelayLimit,
    Drop.relayClosed => w.lifecycleDropRelayClosed,
    Drop.peerOffline => w.lifecycleDropPeerOffline,
    Drop.noAddress => w.lifecycleDropNoAddress,
    Drop.timeout => w.lifecycleDropTimeout,
    Drop.networkDown => w.lifecycleDropNetworkDown,
    Drop.guiNotConnected => w.lifecycleDropGuiNotConnected,
    Drop.sessionEnded => hubWord('unknown sid'),
    Drop.other => hubWord(_withoutPrefix(raw!)),
  };
}

/// [disconnectWord] of [raw] is a whole sentence of its own (its words end with a full stop), so 「正在重连…」 goes after
/// it as a sentence too, not after a comma. Ours are known by kind; a device's own message, shown as it came, by how
/// it ends.
bool _wholeSentence(String? raw) => switch (dropOf(raw)) {
      Drop.notTrusted => true,
      Drop.idGone => true,
      Drop.other => !hubWords.containsKey(_withoutPrefix(raw!)) && RegExp(r'[。．.！!？?]$').hasMatch(_withoutPrefix(raw).trim()),
      _ => false,
    };

/// [raw] without the client's and the host's prefix.
String _withoutPrefix(String raw) {
  var rest = raw;
  const client = 'rapp-client: ';
  const host = 'host says: ';
  if (rest.startsWith(client)) rest = rest.substring(client.length);
  if (rest.startsWith(host)) rest = rest.substring(host.length);
  return rest;
}

/// Actionable advice only for connection failures, not every operation containing "timeout".
/// Keep [disconnectWord] short: reconnect policy also uses its classifications.
String connectionFailureHint(String raw, {int? peerPort, bool relayed = false}) =>
    _failureHint(raw, peerPort: peerPort, relayed: relayed).words;

/// [connectionFailureHint], and whether its words are a whole sentence ([_wholeSentence]).
({String words, bool sentence}) _failureHint(String raw, {int? peerPort, bool relayed = false}) {
  final w = _w;
  final lower = raw.toLowerCase().trim().replaceFirst(RegExp(r'^(?:rapp-client|rapp-hub|host says): '), '');
  final timeout = lower.contains('timed out') || lower.contains('timeout') || lower.contains('no reply');
  final connection = lower == 'timed out' || lower == 'timeout' || lower == 'no reply' ||
      lower.startsWith('connect ') || lower.startsWith('connection ') || lower.startsWith('relay unreachable:') || lower.startsWith('relay:');
  if (lower.contains('password required')) return (words: w.lifecyclePasswordHint, sentence: false);
  if (!timeout || !connection) return (words: disconnectWord(raw), sentence: _wholeSentence(raw));
  if (relayed || lower.startsWith('relay unreachable:') || lower.startsWith('relay:')) {
    return (words: w.lifecycleTimeoutRelayHint, sentence: true);
  }
  // An explicit peer endpoint in a connect error is authoritative, including a custom port.
  final match = RegExp(r'^connect (?:\[[^\]]+\]|[^:\s]+):([0-9]+):').firstMatch(lower);
  final reportedPort = int.tryParse(match?.group(1) ?? '');
  final port = reportedPort ?? peerPort;
  final udp = port != null && port > 0 && port <= 65535
      ? 'UDP $port'
      : w.lifecycleUdpListenPort;
  return (words: w.lifecycleTimeoutDirectHint(udp), sentence: true);
}

/// The bar's words for a record that is down or coming back; [waiting] replaces the plain
/// "network down" line (e.g. the peer is offline).
String offlineWords(SessionRecord r, {String? waiting}) {
  final words = _w;
  if (r.phase != Phase.disconnected) return words.lifecycleReconnecting;
  if (waiting != null) return waiting;
  final h = r.reason == null ? (words: '', sentence: false) : _failureHint(r.reason!, relayed: r.path == 'relay');
  if (r.retry == null) return h.words;
  return h.sentence ? words.lifecycleSentenceThenReconnecting(h.words) : words.lifecycleReasonThenReconnecting(h.words);
}

/// The link dropped for a reason the network explains: worth trying again by itself.
bool autoReconnects(String? raw) => const {
      Drop.networkDown,
      Drop.timeout,
      Drop.relayUnreachable,
      Drop.peerOffline,
      Drop.background,
      Drop.folded,
    }.contains(dropOf(raw));

/// What an automatic retry of [r] waits for, in place of the reason and 「正在重连…」 on the
/// disconnected stage (spec 2026-11-14-rapp-network-status §5.4); null: the usual words.
/// [relayed]: [r] goes through the relay; [net]: the link to the relay (`HubClient.net`).
String? waitWord(SessionRecord r, {required bool relayed, NetLevel? net}) {
  if (r.retry == null) return null;
  if (relayed && net == NetLevel.down) return _w.lifecycleWaitRelay;
  final d = dropOf(r.reason);
  if (d == Drop.peerOffline) return _w.lifecycleWaitPeer;
  if (relayed && net != null && (d == Drop.networkDown || d == Drop.timeout)) return _w.lifecycleWaitPeerNetwork;
  return null;
}

/// A device's words for a text terminal that is over: it ended, or it went while the link was down.
bool termEnded(String? raw) => raw == 'session ended' || raw == noSuchTextTerminal;

/// A reason that ends automatic tries: the person, the app, the host or the password said no.
bool stopsAutoReconnect(String? raw) {
  if (raw != null && (raw.contains('bad token') || termEnded(raw))) return true;
  final d = dropOf(raw);
  return d == Drop.user || d == Drop.remoteQuit || needsPassword(raw) || takenOver(raw);
}

/// [r]'s lamp. [termRow]: for a text terminal, the lamp its device's list row gives ([termLamp]); null when the
/// row is not known.
Lamp recordLamp(SessionRecord r, RemoteSession? rs, {Lamp? termRow}) {
  switch (r.phase) {
    case Phase.disconnected:
      return Lamp.disconnected;
    case Phase.connecting:
      return Lamp.connecting;
    case Phase.live:
      if (rs == null) return Lamp.connecting;
      // What the host read off the app's screen drives the lamp like a program's own status does: it is connected
      // once that comes, even before a picture (a session in no cell runs paused).
      final ps = rs.inferredPs;
      if (ps != null && (rs.sawFrame || rs.ready)) return programLamp(ps) == Lamp.disconnected ? Lamp.idle : programLamp(ps);
      if (!rs.sawFrame) {
        // A text terminal sends its screen only to a view that asks for it: one in no cell never does. Connected
        // (its panes came) is enough, and its list row says what it is doing.
        if (rs.ready && isTermApp(r.app)) return termRow ?? Lamp.idle;
        return Lamp.connecting;
      }
      return rs.idle ? Lamp.idle : Lamp.active;
  }
}
