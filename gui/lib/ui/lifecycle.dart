// The lifecycle of an embedded session: its record, the words for why it ended, its lamp.
import '../embed/remote_session.dart';
import '../embed/stream_choice.dart';
import '../history/record_id.dart';
import '../hub_client.dart';
import '../term/term_id.dart' show isTermApp;
import '../term/term_wire.dart' show noSuchTextTerminal;
import 'lamp.dart';
import 'term_status.dart';

/// Hub messages the user can meet in the hint, in plain words.
const hubWords = {
  'rapp-hub exited': 'rapp-hub 已退出',
  hubRestartFailed: 'rapp-hub 没能重启，重新打开 app 试试',
  'unknown sid': '这个会话已经结束了',
};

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
String reconnectLabel(String? raw) => takenOver(raw) ? '拿回来' : '重连';

/// 「这个窗口在 X 上打开了」, X the name after `taken over by `; unnamed: 「这个窗口在另一台设备上打开了」.
String _takenWords(String raw) {
  final r = _stripClient(raw);
  final name = r.startsWith(_takenOverBy) ? r.substring(_takenOverBy.length).trim() : '';
  return name.isEmpty ? '这个窗口在另一台设备上打开了' : '这个窗口在 $name 上打开了';
}

/// A taken-over session's card word: 「在 X 上开着」, unnamed 「在别的设备上开着」.
String takenOverWhere(String raw) {
  final r = _stripClient(raw);
  final name = r.startsWith(_takenOverBy) ? r.substring(_takenOverBy.length).trim() : '';
  return name.isEmpty ? '在别的设备上开着' : '在 $name 上开着';
}

/// The device wants its password (again): none was sent, it was wrong, or the device changed it and closed
/// the link. The way back is 「输入密码」; nothing retries by itself.
bool needsPassword(String? raw) =>
    raw != null && (raw.contains('password required') || raw.contains('bad password') || raw.contains('password changed'));

/// Why the sessions of a device were closed when the user folded it on 全景 (SF-261212-11). Opening the device again
/// (「重连」) brings them back.
const deviceFoldedReason = 'device folded';

/// Plain words for why a session ended (R8); matched in order.
String disconnectWord(String? raw) {
  if (raw == null || raw.isEmpty) return hubWord('');
  if (takenOver(raw)) return _takenWords(raw);
  if (raw == 'user') return '你断开了';
  // The iPad app went to the background (iPad spec §9.1): the picture stays frozen, coming back reconnects.
  if (raw == 'background') return '切到后台';
  if (raw == deviceFoldedReason) return '在总览里折叠了';
  if (raw.startsWith('host says: ') && raw.endsWith('quit')) return '远端关闭了 app';
  // Before 「密码不对」 and the network words: a link closed for a new password is not a wrong one.
  if (raw.contains('password changed')) return '对方改了密码，请重新输入';
  if (raw.contains('password required')) return '需要密码';
  if (raw.contains('bad password')) return '密码不对';
  if (raw.contains('relay not set')) return '没设中继，请用 ID@IP 添加';
  if (raw.contains('relay unreachable')) return '中继连不上';
  if (raw.contains('relay identity mismatch')) return '中继的身份对不上，检查接入点和 key';
  if (raw.contains('key changed')) return '中继换了 key，请到 本机 → 输入新 key';
  if (raw.contains('bad key')) return 'key 不对';
  if (raw.contains('host key mismatch')) return '对方的设备密钥变了';
  if (raw.contains('not trusted')) return '对方还不认这台设备。重新扫它的二维码，或者用它的设备密码再加一次。';
  if (raw.contains('unknown id')) return '没有这个 ID';
  if (raw.contains('bad address')) return '接入点地址不对';
  if (raw.contains('locked, retry in')) {
    final secs = RegExp(r'locked, retry in (\d+)s').firstMatch(raw)?.group(1);
    return secs == null ? '试错太多次，稍后再试' : '试错太多次，$secs 秒后再试';
  }
  // The relay's one-word replies; `closed` (入网已关闭) is not `connection closed`.
  if (raw == 'limit' || raw.endsWith(': limit')) return '超出中继的限制，稍后再试';
  if (raw == 'closed' || raw.endsWith(': closed')) return '中继不接受新设备入网';
  if (raw.contains('offline') || raw.contains('no path to')) {
    return '对方离线';
  }
  if (raw.contains('no address')) return '没有地址，请用 ID@IP 重新添加';
  if (raw.contains('timed out') || raw.contains('no reply')) return '连接超时';
  if (raw == 'connection closed' ||
      raw == 'the host closed the connection' ||
      raw.startsWith('connection error:') ||
      raw.startsWith('connection failed:') ||
      raw.startsWith('send failed:') ||
      raw.startsWith('cannot reach ')) {
    return '网络断了';
  }
  if (raw == 'GUI did not connect') return '本机没有接上会话';
  // A terminal's device says its session is gone.
  if (raw == 'session ended') return hubWord('unknown sid');
  var rest = raw;
  const client = 'rapp-client: ';
  const host = 'host says: ';
  if (rest.startsWith(client)) rest = rest.substring(client.length);
  if (rest.startsWith(host)) rest = rest.substring(host.length);
  return hubWord(rest);
}

/// Actionable advice only for connection failures, not every operation containing "timeout".
/// Keep [disconnectWord] short: reconnect policy also uses its classifications.
String connectionFailureHint(String raw, {int? peerPort, bool relayed = false}) {
  final lower = raw.toLowerCase().trim().replaceFirst(RegExp(r'^(?:rapp-client|rapp-hub|host says): '), '');
  final timeout = lower.contains('timed out') || lower.contains('timeout') || lower.contains('no reply');
  final connection = lower == 'timed out' || lower == 'timeout' || lower == 'no reply' ||
      lower.startsWith('connect ') || lower.startsWith('connection ') || lower.startsWith('relay unreachable:') || lower.startsWith('relay:');
  if (lower.contains('password required')) return '要输入对方电脑的设备密码（在那台电脑的「本机」页，不是开机密码）';
  if (!timeout || !connection) return disconnectWord(raw);
  if (relayed || lower.startsWith('relay unreachable:') || lower.startsWith('relay:')) {
    return '连接超时，原因尚未确定。请确认对方在线、ID 正确，并检查中继接入点、网络隔离及防火墙是否允许访问中继配置的端口。';
  }
  // An explicit peer endpoint in a connect error is authoritative, including a custom port.
  final match = RegExp(r'^connect (?:\[[^\]]+\]|[^:\s]+):([0-9]+):').firstMatch(lower);
  final reportedPort = int.tryParse(match?.group(1) ?? '');
  final port = reportedPort ?? peerPort;
  final udp = port != null && port > 0 && port <= 65535
      ? 'UDP $port'
      : 'UDP 监听端口（以对方配置为准）';
  return '连接超时，原因尚未确定。请确认对方在线、ID/IP 正确，检查网络隔离，并在对方及网络防火墙中允许 rApp 的 $udp。';
}

/// The bar's words for a record that is down or coming back; [waiting] replaces the plain
/// "network down" line (e.g. the peer is offline).
String offlineWords(SessionRecord r, {String? waiting}) {
  if (r.phase != Phase.disconnected) return '正在重连…';
  if (waiting != null) return waiting;
  final w = r.reason == null ? '' : connectionFailureHint(r.reason!, relayed: r.path == 'relay');
  return r.retry != null ? '$w${w.endsWith('。') ? '' : '，'}正在重连…' : w;
}

/// The link dropped for a reason the network explains: worth trying again by itself.
bool autoReconnects(String? raw) {
  final w = disconnectWord(raw);
  return w == '网络断了' || w == '连接超时' || w == '中继连不上' || w == '对方离线' || w == '切到后台' || w == '在总览里折叠了';
}

/// What an automatic retry of [r] waits for, in place of the reason and 「正在重连…」 on the
/// disconnected stage (spec 2026-11-14-rapp-network-status §5.4); null: the usual words.
/// [relayed]: [r] goes through the relay; [net]: the link to the relay (`HubClient.net`).
String? waitWord(SessionRecord r, {required bool relayed, NetLevel? net}) {
  if (r.retry == null) return null;
  if (relayed && net == NetLevel.down) return '连不上中继，通了自动重连';
  final w = disconnectWord(r.reason);
  if (w == '对方离线') return '对方离线，上线后自动连';
  if (relayed && net != null && (w == '网络断了' || w == '连接超时')) return '对方网络不通，正在重试…';
  return null;
}

/// A device's words for a text terminal that is over: it ended, or it went while the link was down.
bool termEnded(String? raw) => raw == 'session ended' || raw == noSuchTextTerminal;

/// A reason that ends automatic tries: the person, the app, the host or the password said no.
bool stopsAutoReconnect(String? raw) {
  if (raw != null && (raw.contains('bad token') || termEnded(raw))) return true;
  final w = disconnectWord(raw);
  return w == '你断开了' || w == '远端关闭了 app' || needsPassword(raw) || takenOver(raw);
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
