import 'dart:io' show File;

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/hub_client.dart' show NetLevel, hubRestartFailed;
import 'package:rapp/embed/remote_session.dart';
import 'package:rapp/embed/session_port.dart';
import 'package:rapp/ui/lamp.dart';
import 'package:rapp/ui/lifecycle.dart';
import 'package:rapp/ui/main_state.dart' show endedHint;
import 'package:rapp/ui/session_model.dart' show openVerb;

void main() {
  test('offlineWords: reconnecting, waiting, retrying, stopped', () {
    final r = SessionRecord('111', 'Safari', 'Safari', 'lan')..phase = Phase.disconnected..reason = 'connection closed';
    expect(offlineWords(r), '网络断了');
    r.retry = (1, DateTime(2026));
    expect(offlineWords(r), '网络断了，正在重连…');
    expect(offlineWords(r, waiting: '对方离线，上线后自动连'), '对方离线，上线后自动连');
    r.phase = Phase.connecting;
    expect(offlineWords(r, waiting: 'x'), '正在重连…');
  });

  test('connection timeout guidance distinguishes peer UDP from relay ports', () {
    final direct = connectionFailureHint('connect 10.0.0.2:23128: timed out', peerPort: 22028);
    expect(direct, contains('UDP 23128'));
    expect(direct, contains('原因尚未确定'));
    expect(direct, contains('对方在线'));
    expect(direct, contains('ID/IP'));
    expect(direct, contains('网络隔离'));
    expect(direct, contains('防火墙'));
    expect(direct, isNot(contains('密码不对')));
    expect(direct, isNot(contains('22029')));
    final ipv6 = connectionFailureHint('connect [2001:db8::2]:24128: timed out');
    expect(ipv6, contains('UDP 24128'));
    for (final raw in ['relay unreachable: timed out', 'relay: no reply', 'timed out', 'no reply']) {
      final relay = connectionFailureHint(raw, peerPort: 22028, relayed: true);
      expect(relay, contains('中继配置的端口'));
      expect(relay, isNot(contains('UDP 22028')));
    }
    expect(connectionFailureHint('relay unreachable: timed out', peerPort: 22028), contains('中继配置的端口'));
  });

  test('connection guidance preserves other errors and does not diagnose operation timeouts', () {
    for (final raw in ['bad password', 'bad key', 'upload timed out', 'download timeout', 'command timed out']) {
      expect(connectionFailureHint(raw, peerPort: 22028), disconnectWord(raw));
    }
    final unknownPort = connectionFailureHint('no reply');
    expect(unknownPort, contains('以对方配置为准'));
    expect(unknownPort, isNot(contains('22028')));
  });

  test('disconnected stage gives connection checks without changing retry classification', () {
    final r = SessionRecord('111', 'Safari', 'Safari', 'lan')
      ..phase = Phase.disconnected
      ..reason = 'connect 10.0.0.2:23128: timed out';
    expect(offlineWords(r), contains('UDP 23128'));
    expect(autoReconnects(r.reason), true);
    r.retry = (1, DateTime.now());
    expect(offlineWords(r), endsWith('。正在重连…'));
    r.path = 'relay';
    expect(offlineWords(r), contains('中继配置的端口'));
    expect(offlineWords(r, waiting: '正在等待'), '正在等待');
  });

  test('autoReconnects', () {
    for (final raw in ['connection closed', 'send failed: x', 'timed out', 'offline', 'relay unreachable: timed out']) {
      expect(autoReconnects(raw), true, reason: raw);
    }
    for (final raw in ['user', 'host says: app quit', 'host says: taken over', 'bad password', 'bad key']) {
      expect(autoReconnects(raw), false, reason: raw);
    }
  });

  test('stopsAutoReconnect', () {
    for (final raw in ['user', 'host says: Calculator quit', 'bad password', 'bad token', 'host says: taken over by X']) {
      expect(stopsAutoReconnect(raw), true, reason: raw);
    }
    for (final raw in ['offline', 'connection closed', 'relay unreachable: timed out']) {
      expect(stopsAutoReconnect(raw), false, reason: raw);
    }
  });

  test('password words', () {
    expect(disconnectWord('password required'), '需要密码');
    expect(disconnectWord('bad password'), '密码不对');
    expect(disconnectWord('connection lost: password changed'), '对方改了密码，请重新输入');
    expect(needsPassword('hello: password required'), isTrue);
    expect(needsPassword('offline'), isFalse);
    expect(connectionFailureHint('password required'), '要输入对方电脑的设备密码（在那台电脑的「本机」页，不是开机密码）');
  });

  test('a password refusal stops automatic tries and asks for the password', () {
    for (final raw in ['password required', 'bad password', 'connection lost: password changed']) {
      expect(needsPassword(raw), isTrue, reason: raw);
      expect(stopsAutoReconnect(raw), isTrue, reason: raw);
      expect(autoReconnects(raw), isFalse, reason: raw);
    }
    expect(needsPassword(null), isFalse);
    expect(needsPassword('not trusted'), isFalse);
  });

  test('disconnect words', () {
    expect(disconnectWord('user'), '你断开了');
    expect(disconnectWord('rapp-hub exited'), 'rapp-hub 已退出');
    expect(disconnectWord(hubRestartFailed), 'rapp-hub 没能重启，重新打开 app 试试');
    expect(disconnectWord('host says: Calculator quit'), '远端关闭了 app');
    expect(disconnectWord('bad password'), '密码不对');
    expect(disconnectWord('offline'), '对方离线');
    expect(disconnectWord('no path to 111'), '对方离线');
    expect(disconnectWord('offline: no LAN address answered'), '对方离线');
    expect(disconnectWord('no address: add the host again as id@ip'), '没有地址，请用 ID@IP 重新添加');
    expect(disconnectWord('connect 10.0.0.2:22028: timed out'), '连接超时');
    expect(disconnectWord('no reply'), '连接超时');
    expect(disconnectWord('connection closed'), '网络断了');
    expect(disconnectWord('the host closed the connection'), '网络断了');
    expect(disconnectWord('connection error: POSIX 54'), '网络断了');
    expect(disconnectWord('cannot reach 127.0.0.1:5001 (refused)'), '网络断了');
    expect(disconnectWord('GUI did not connect'), '本机没有接上会话');
    expect(disconnectWord('cannot decode frame: bad tile'), 'cannot decode frame: bad tile');
    expect(disconnectWord('host says: window gone'), 'window gone');
    expect(disconnectWord(null), '');
  });
  test('going to the background reads 切到后台 and reconnects by itself (iPad spec §9.1)', () {
    expect(disconnectWord('background'), '切到后台');
    expect(autoReconnects('background'), true);
    expect(stopsAutoReconnect('background'), false);
  });
  test('a terminal session the device ended says so and stops automatic tries', () {
    expect(disconnectWord('session ended'), '这个会话已经结束了');
    expect(autoReconnects('session ended'), false);
    expect(stopsAutoReconnect('session ended'), true);
  });
  test('a terminal the device no longer has stops automatic tries', () {
    expect(autoReconnects('no such text terminal'), false);
    expect(stopsAutoReconnect('no such text terminal'), true);
  });
  test('relay and key words', () {
    expect(disconnectWord('relay not set: add the host as id@ip'), '没设中继，请用 ID@IP 添加');
    expect(disconnectWord('relay unreachable: connection refused'), '中继连不上');
    expect(disconnectWord('relay identity mismatch'), '中继的身份对不上，检查接入点和 key');
    expect(disconnectWord('bad key'), 'key 不对');
    expect(disconnectWord('key changed'), '中继换了 key，请到 本机 → 输入新 key');
    expect(disconnectWord('relay: key changed'), '中继换了 key，请到 本机 → 输入新 key');
    expect(disconnectWord('not trusted'), '对方还不认这台设备。重新扫它的二维码，或者用它的设备密码再加一次。');
    expect(disconnectWord('host key mismatch'), '对方的设备密钥变了');
    expect(disconnectWord('unknown id'), '连不上：对方可能关机了，也可能这个 ID 已经不在了');
    expect(disconnectWord('offline'), '对方离线');
    expect(disconnectWord('host says: not trusted'), '对方还不认这台设备。重新扫它的二维码，或者用它的设备密码再加一次。');
    expect(disconnectWord('rapp-client: host says: not trusted'), '对方还不认这台设备。重新扫它的二维码，或者用它的设备密码再加一次。');
  });
  test('the relay not knowing an ID says gone only when the hub is sure (security check round 2)', () {
    // What the hub says of a saved host the relay does not know (rust/hub/src/link.rs UNKNOWN_ID, ID_GONE).
    const unsure = "unknown id: the relay doesn't know this ID";
    const gone = 'unknown id: this ID is gone (the relay knew it before)';
    expect(dropOf(unsure), Drop.unknownId);
    expect(disconnectWord(unsure), '连不上：对方可能关机了，也可能这个 ID 已经不在了');
    expect(dropOf(gone), Drop.idGone);
    expect(disconnectWord(gone), '这个 ID 已经不在了。在设备列表里删掉它，或者重新添加那台设备。');
    // The relay's English never reaches the person.
    for (final raw in [unsure, gone, 'unknown id', 'rapp-client: unknown id']) {
      expect(disconnectWord(raw), isNot(contains('unknown id')), reason: raw);
      expect(disconnectWord(raw), isNot(contains('relay')), reason: raw);
    }
    // Neither is retried by itself: each try would count against this device at the relay.
    expect(autoReconnects(unsure), false);
    expect(autoReconnects(gone), false);
  });
  test('the words the hub uses are the ones the app knows (rust/hub/src/link.rs)', () {
    // A reworded hub string would read as something else here: the app knows these by their `unknown id` start and
    // the gone one by its `this ID is gone`. Read from the hub's source so the two cannot drift apart.
    final src = File('../rust/hub/src/link.rs').readAsStringSync();
    String said(String name) => RegExp('pub\\(crate\\) const $name: &str = "([^"]+)";').firstMatch(src)!.group(1)!;
    expect(said('UNKNOWN_ID'), startsWith('unknown id'));
    expect(dropOf(said('UNKNOWN_ID')), Drop.unknownId);
    expect(dropOf(said('ID_GONE')), Drop.idGone);
  });
  test('relay replies in words', () {
    expect(disconnectWord('bad address'), '接入点地址不对');
    expect(disconnectWord('locked, retry in 12s'), '试错太多次，12 秒后再试');
    expect(disconnectWord('locked, retry in'), '试错太多次，稍后再试');
    expect(disconnectWord('limit'), '超出中继的限制，稍后再试');
    expect(disconnectWord('closed'), '中继不接受新设备入网');
    // Not the relay's `closed`.
    expect(disconnectWord('connection closed'), '网络断了');
    expect(disconnectWord('the host closed the connection'), '网络断了');
  });
  test('taken over words and label', () {
    expect(disconnectWord('host says: taken over by Mac mini'), '这个窗口在 Mac mini 上打开了');
    expect(disconnectWord('host says: taken over'), '这个窗口在另一台设备上打开了');
    expect(disconnectWord('rapp-client: host says: taken over by M'), '这个窗口在 M 上打开了');
    expect(reconnectLabel('host says: taken over by M'), '拿回来');
    expect(takenOverWhere('host says: taken over by M'), '在 M 上开着');
    expect(takenOverWhere('rapp-client: host says: taken over'), '在别的设备上开着');
    expect(openVerb(Lamp.notOpened, takenOver: true), '拿回来');
    expect(reconnectLabel('connection closed'), '重连');
    expect(endedHint('Safari', 'rapp-client: host says: taken over by M'), 'Safari：这个窗口在 M 上打开了');
    expect(endedHint('Safari', 'host says: taken over'), 'Safari：这个窗口在另一台设备上打开了');
  });
  test('waitWord: what an automatic retry waits for', () {
    final r = SessionRecord('111', 'a', 'Calculator', 'relay');
    r.reason = 'timed out';
    expect(waitWord(r, relayed: true, net: NetLevel.down), isNull, reason: 'no retry, no word');
    r.retry = (1, DateTime.now());
    expect(waitWord(r, relayed: true, net: NetLevel.down), '连不上中继，通了自动重连');
    expect(waitWord(r, relayed: true, net: NetLevel.strong), '对方网络不通，正在重试…');
    expect(waitWord(r, relayed: true, net: null), isNull, reason: 'no relay measured: nothing to tell apart');
    expect(waitWord(r, relayed: false, net: NetLevel.strong), isNull);
    r.reason = 'host offline';
    expect(waitWord(r, relayed: true, net: NetLevel.ok), '对方离线，上线后自动连');
    expect(waitWord(r, relayed: false, net: null), '对方离线，上线后自动连');
    expect(waitWord(r, relayed: true, net: NetLevel.down), '连不上中继，通了自动重连');
  });
  test('record lamps', () {
    final r = SessionRecord('111', 'a', 'Calculator', 'lan');
    expect(recordLamp(r, null), Lamp.connecting);
    r.phase = Phase.live;
    final rs = RemoteSession(1, 'Calculator');
    expect(recordLamp(r, rs), Lamp.connecting);
    rs.apply(const TrafficEvent(1, 5000, 2));
    expect(recordLamp(r, rs), Lamp.active);
    r.phase = Phase.disconnected;
    expect(recordLamp(r, rs), Lamp.disconnected);
  });

  test('a text terminal in no cell: connected once its panes come, its row says what it does', () {
    final r = SessionRecord('111', 'term:pty:abc', 'zsh', 'lan')..phase = Phase.live;
    final rs = RemoteSession(1, 'zsh');
    expect(recordLamp(r, rs, termRow: Lamp.active), Lamp.connecting, reason: 'not connected yet');
    rs.apply(const ReadyEvent(1, 'claude'));
    expect(recordLamp(r, rs), Lamp.idle, reason: 'no screen asked for, no row: connected and quiet');
    expect(recordLamp(r, rs, termRow: Lamp.waiting), Lamp.waiting);
    expect(recordLamp(r, rs, termRow: Lamp.active), Lamp.active);
  });

  test('an app in no cell: what its host infers shows before any picture', () {
    final r = SessionRecord('111', 'com.anthropic.claude', 'Claude', 'lan')..phase = Phase.live;
    final rs = RemoteSession(1, 'Claude');
    rs.apply(const ReadyEvent(1, 'Claude'));
    expect(recordLamp(r, rs, termRow: Lamp.active), Lamp.connecting, reason: 'an app needs a picture or a state');
    rs.apply(const AppStateEvent(1, '{"state":"working","health":"ok"}'));
    expect(recordLamp(r, rs), Lamp.active);
  });
}
