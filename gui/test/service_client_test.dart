import 'dart:async';
import 'dart:convert';
import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:rapp/canvas/canvas_link.dart';
import 'package:rapp/labels.dart';
import 'package:rapp/service_client.dart';
import 'package:rapp/term/files_api.dart';
import 'package:rapp/term/link_api.dart';

/// A tiny fake of rapp-service's IPC (§3), bound to an ephemeral port.
class FakeService {
  FakeService(this.token);
  final String token;
  late ServerSocket server;
  final received = <Map<String, dynamic>>[];

  /// The labels table it keeps (app → {title, note}); null: an older service that does not know labels.
  Map<String, Map<String, String>>? labels = {};
  var labelsRev = 0;
  final firstLines = <Map<String, dynamic>>[];
  final _subscribers = <Socket>[];
  final _all = <Socket>[];
  int sessions = 0;

  /// 「记录终端历史」 as `term` tells it; null: an older service that does not know it.
  bool? termHistory;

  /// This device's name in the status; `set_name` changes it unless [replies] holds a refusal.
  String name = 'bruce-mac';
  Map<String, dynamic> extraStatus = {};
  List<String> lanIds = [];
  Map<String, dynamic> perms = {'screen_recording': true, 'accessibility': false};
  List<Map<String, dynamic>> history = [];

  /// The status's `update` object and `permissions_lost_after_update` (absent when null).
  Map<String, dynamic>? update;
  bool? lostAfterUpdate;

  /// Replies to the update and reset commands, by `cmd`; `{"ok":true}` when not set.
  final replies = <String, Map<String, dynamic>>{};

  /// How long a command carrying `to` is held before its reply.
  Duration? holdRemote;

  /// What `watch_load` writes, line by line, keeping the connection open; null: `unknown cmd` and close, as an old
  /// service does.
  List<Map<String, dynamic>>? loadLines;

  /// What each `term_watch` writes: the nth watch gets the nth batch (the last batch again after that). A batch
  /// whose last line is not `ok` closes the connection after it, as the service does; null: `unknown cmd`.
  List<List<Map<String, dynamic>>>? termWatches;
  var _termWatchN = 0;

  /// The first list each `watch_components` writes, keeping the connection open; null: `unknown cmd` and close.
  List<Map<String, dynamic>>? components;
  final _componentWatchers = <Socket>[];

  /// 系统资源 is off: `watch_load` answers `component_off` and closes, as the service does.
  bool loadOff = false;

  /// `res_ls` and `res_get` are not answered; the connections that wait for them, until they are closed.
  bool holdFiles = false;

  /// What `res_put` is answered with, line by line; null: it is not known. Its connection goes into [filesHeld].
  List<Map<String, dynamic>>? putLines;

  /// What `res_get` is answered with, line by line, before [replies]; its connection goes into [filesHeld].
  List<Map<String, dynamic>>? getLines;
  final filesHeld = <Socket>[];

  int get port => server.port;

  Future<void> start() async {
    server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    server.listen(_handle);
  }

  void _handle(Socket s) {
    _all.add(s);
    var authed = false;
    s
        .cast<List<int>>()
        .transform(utf8.decoder)
        .transform(const LineSplitter())
        .listen((line) {
      final m = jsonDecode(line) as Map<String, dynamic>;
      if (!authed) {
        firstLines.add(m);
        if (m['token'] != token) {
          s.destroy();
          return;
        }
        authed = true;
        return;
      }
      received.add(m);
      switch (m['cmd']) {
        case 'status':
          s.write('${jsonEncode(statusJson())}\n');
        case 'subscribe':
          // Once a connection, as the service: a second one (for views) takes the place of the first.
          if (!_subscribers.contains(s)) _subscribers.add(s);
          s.write('{"ok":true}\n');
        case 'show_key':
          s.write('${jsonEncode(replies['show_key'] ?? {'ok': true, 'key': 'KEY-TEXT-123'})}\n');
        case 'set_relay':
          s.write('${jsonEncode(replies['set_relay'] ?? {'ok': true})}\n');
        case 'set_password':
          s.write('${jsonEncode(replies['set_password'] ?? {'ok': true})}\n');
        case 'set_name':
          final r = replies['set_name'] ?? {'ok': true};
          if (r['ok'] == true) name = '${m['name']}'.trim();
          s.write('${jsonEncode(r)}\n');
        case 'kick':
          s.write('{"ok":true}\n');
        case 'history':
          s.write('${jsonEncode({'ok': true, 'events': history})}\n');
        case 'permissions':
          s.write('${jsonEncode({'ok': true, 'permissions': perms})}\n');
        case 'update_check' ||
              'update_apply' ||
              'update_dismiss' ||
              'update_rollback' ||
              'set_update' ||
              'set_auto_lock' ||
              'set_no_lock' ||
              'set_awake' ||
              'gui_windows' ||
              'state' ||
              'set_name' ||
              'connect' ||
              'permissions_reset' ||
              'lease':
          s.write('${jsonEncode(replies[m['cmd']] ?? {'ok': true})}\n');
        case 'host_act':
          final reply = '${jsonEncode(replies['host_act'] ?? {'ok': true, 'act': m['act']})}\n';
          if (holdRemote != null) {
            Future<void>.delayed(holdRemote!, () => s.write(reply));
          } else {
            s.write(reply);
          }
        case 'shares' || 'share' || 'unshare':
          final reply = '${jsonEncode(replies[m['cmd']] ?? {'ok': true, 'shares': [], 'known': []})}\n';
          if (holdRemote != null && m['to'] != null) {
            Future<void>.delayed(holdRemote!, () => s.write(reply));
          } else {
            s.write(reply);
          }
        case 'watch_load' when loadOff:
          s.write('{"ok":false,"error":"component_off","component":"load"}\n');
          s.destroy();
        case 'watch_load' when loadLines != null:
          for (final l in loadLines!) {
            s.write('${jsonEncode(l)}\n');
          }
        case 'watch_load':
          s.write('{"ok":false,"error":"unknown cmd"}\n');
          s.destroy();
        case 'term_watch' when termWatches != null:
          final all = termWatches!;
          final batch = all[_termWatchN < all.length ? _termWatchN : all.length - 1];
          _termWatchN++;
          for (final l in batch) {
            s.write('${jsonEncode(l)}\n');
          }
          if (batch.isNotEmpty && batch.last['ok'] != true) s.destroy();
        case 'term_watch':
          s.write('{"ok":false,"error":"unknown cmd"}\n');
          s.destroy();
        case 'watch_components' when components != null:
          _componentWatchers.add(s);
          s.write('${jsonEncode({'ok': true, 'components': components})}\n');
        case 'watch_components':
          s.write('{"ok":false,"error":"unknown cmd"}\n');
          s.destroy();
        case 'res_put' when putLines != null:
          s.done.then((_) {}, onError: (_) {});
          filesHeld.add(s);
          for (final l in putLines!) {
            s.write('${jsonEncode(l)}\n');
          }
        case 'res_get' when getLines != null:
          s.done.then((_) {}, onError: (_) {});
          filesHeld.add(s);
          for (final l in getLines!) {
            s.write('${jsonEncode(l)}\n');
          }
        case 'res_ls' || 'res_get' when holdFiles:
          s.done.then((_) {}, onError: (_) {});
          filesHeld.add(s);
        case 'canvas_list' || 'canvas_files' || 'project_file' || 'canvas_place' when replies[m['cmd']] != null:
          s.write('${jsonEncode(replies[m['cmd']])}\n');
        case 'res_ls' || 'res_get' || 'res_open' || 'res_dir' || 'res_link' when replies[m['cmd']] != null:
          s.write('${jsonEncode(replies[m['cmd']])}\n');
        case 'set_component':
          s.write('${jsonEncode(replies['set_component'] ?? {'ok': true, 'component': {'id': m['id'], 'on': m['on']}})}\n');
        case 'term_clean_app' || 'term_clean_undo_app':
          s.write('${jsonEncode(replies[m['cmd']] ?? {'ok': true})}\n');
        case 'term_open' || 'term_front' || 'term_reset' || 'set_term_apps':
          s.write('${jsonEncode(replies[m['cmd']] ?? {'ok': true, if (m['cmd'] == 'term_open') 'id': 'term:pty:n'})}\n');
        case 'term':
          s.write('${jsonEncode(replies['term'] ?? {'ok': true, 'allow': true, 'history': ?termHistory})}\n');
        case 'set_term':
          final r = replies['set_term'] ?? {'ok': true};
          if (r['ok'] == true) termHistory = m['history'] as bool;
          s.write('${jsonEncode(r)}\n');
        case 'labels' || 'set_label' || 'reset_label' when labels != null:
          final l = labels!;
          if (m['cmd'] == 'set_label') {
            l[m['app'] as String] = {'title': m['title'] as String, 'note': m['note'] as String};
            labelsRev++;
          } else if (m['cmd'] == 'reset_label' && l.remove(m['app']) != null) {
            labelsRev++;
          }
          s.write('${jsonEncode({'ok': true, 'rev': labelsRev, if (m['cmd'] == 'labels') 'labels': l})}\n');
        default:
          s.write('{"ok":false,"error":"unknown cmd"}\n');
      }
    }, onError: (_) {}, onDone: () => filesHeld.remove(s));
  }

  Map<String, dynamic> statusJson() => {
        'ok': true,
        'id': '123456789',
        'name': name,
        'password': 'ab12cd34',
        ...extraStatus,
        'lan_ids': lanIds,
        'log_dir': '/Users/u/Library/Logs/rapp',
        'permissions': perms,
        'update': ?update,
        'permissions_lost_after_update': ?lostAfterUpdate,
        'sessions': [
          for (var i = 0; i < sessions; i++)
            {'sid': i + 1, 'peer': '10.0.0.$i:5000', 'app': 'com.apple.Safari', 'path': 'lan', 'since': 1700000000},
        ],
      };

  /// A new components list on every open `watch_components`.
  void pushComponents(List<Map<String, dynamic>> list) {
    components = list;
    for (final s in _componentWatchers) {
      s.write('${jsonEncode({'ok': true, 'components': list})}\n');
    }
  }

  void pushChanged() {
    for (final s in _subscribers) {
      s.write('{"event":"changed"}\n');
    }
  }

  /// A `rapp view` target, as the service hands it to the windows that take views (rapp-view spec §3).
  void pushView(Map<String, dynamic> ask) {
    for (final s in _subscribers) {
      s.write('${jsonEncode({'event': 'view', ...ask})}\n');
    }
  }

  /// Drops every connection and keeps listening, as a service restarting on the same port would.
  void dropAll() {
    for (final s in _all) {
      s.destroy();
    }
    _all.clear();
    _subscribers.clear();
    _componentWatchers.clear();
  }

  Future<void> stop() async {
    for (final s in _all) {
      s.destroy();
    }
    await server.close();
  }
}

Future<void> until(bool Function() cond, {Duration timeout = const Duration(seconds: 5)}) async {
  final end = DateTime.now().add(timeout);
  while (!cond()) {
    if (DateTime.now().isAfter(end)) throw TimeoutException('condition not met');
    await Future<void>.delayed(const Duration(milliseconds: 10));
  }
}

void main() {
  test('ServiceStatus parses the §3 status reply', () {
    final s = ServiceStatus.fromJson({
      'ok': true,
      'id': '123456789',
      'name': 'n',
      'password': 'p',
      'permissions': {'screen_recording': false, 'accessibility': true},
      'sessions': [
        {'sid': 3, 'peer': '1.2.3.4:5', 'app': 'com.apple.Safari', 'path': 'lan', 'since': 17},
        {'sid': 4, 'peer': 'x', 'app': 'a', 'path': 'relay', 'since': 1, 'id': null},
        {'sid': 5, 'peer': 'y', 'app': 'a', 'path': 'relay', 'since': 1, 'id': '123456789'},
      ],
    });
    expect(s.id, '123456789');
    expect(s.screenRecording, isFalse);
    expect(s.accessibility, isTrue);
    expect(s.sessions.first.sid, 3);
    expect(s.sessions.first.peer, '1.2.3.4:5');
    expect(s.sessions.first.path, 'lan');
    expect(s.sessions[1].id, isNull, reason: 'JSON null id');
    expect(s.sessions[2].id, '123456789');
    // An old service sends neither field.
    expect(s.sessions.first.name, isNull);
    expect(s.sessions.first.side, isFalse);
    expect(s.sessions.first.id, isNull);
  });

  test('a session carries the name the peer declared and whether it is a side connection', () {
    final s = ServiceStatus.fromJson({
      'ok': true,
      'sessions': [
        {'sid': 4, 'peer': 'dev1', 'name': 'iPad', 'app': 'a', 'path': 'relay', 'since': 1, 'side': true},
        {'sid': 5, 'peer': 'dev1', 'name': null, 'app': 'a', 'path': 'relay', 'since': 1, 'side': false},
      ],
    });
    expect(s.sessions[0].name, 'iPad');
    expect(s.sessions[0].side, isTrue);
    expect(s.sessions[1].name, isNull);
    expect(s.sessions[1].side, isFalse);
  });

  test('the ID is shown as id@ip, one per address', () {
    final lan = ['123456789@192.168.1.5', '123456789@100.64.0.7'];
    final off = ServiceStatus.fromJson({'ok': true, 'id': '123456789', 'lan_ids': lan});
    expect(off.lanIds, lan);
    expect(off.shownIds, lan);
    // with a relay set the bare ID comes first
    final withRelay = ServiceStatus.fromJson(
        {'ok': true, 'id': '123456789', 'relay_addr': 'vps:22026', 'has_key': true, 'lan_ids': lan});
    expect(withRelay.shownIds, ['123456789', ...lan]);
    // an address without a usable key is no relay
    final noKey =
        ServiceStatus.fromJson({'ok': true, 'id': '123456789', 'relay_addr': 'vps:22026', 'lan_ids': lan});
    expect(noKey.shownIds, lan);
    final noNet = ServiceStatus.fromJson({'ok': true, 'id': '123456789', 'lan_ids': []});
    expect(noNet.shownIds, ['123456789']);
  });

  test('fromJson reads the relay fields', () {
    final s = ServiceStatus.fromJson({
      'ok': true,
      'relay_addr': 'vps:22026',
      'has_key': true,
      'relay': 'error',
      'relay_error': 'bad key',
      'fp': 'abcd',
    });
    expect(s.relayAddr, 'vps:22026');
    expect(s.hasKey, isTrue);
    expect(s.relay, 'error');
    expect(s.relayError, 'bad key');
    expect(s.fp, 'abcd');
  });

  test('the relay is set only with both an address and a key', () {
    ServiceStatus st(Map<String, dynamic> m) => ServiceStatus.fromJson({'ok': true, ...m});
    expect(st({'relay_addr': 'vps:22026', 'has_key': true}).relaySet, isTrue);
    expect(st({'relay_addr': 'vps:22026', 'has_key': false}).relaySet, isFalse);
    expect(st({'has_key': true}).relaySet, isFalse);
    expect(st({}).relaySet, isFalse);
  });

  test('missing relay fields default to off', () {
    final s = ServiceStatus.fromJson({'ok': true, 'id': '1', 'relay_addr': ''});
    expect(s.relayAddr, isNull);
    expect(s.relay, 'off');
    expect(s.hasKey, isFalse);
    expect(s.relayError, isNull);
    expect(s.fp, isNull);
  });

  test('ServiceStatus tolerates a null id and missing optional fields', () {
    final s = ServiceStatus.fromJson({'ok': true, 'id': null, 'sessions': []});
    expect(s.id, isNull);
    expect(s.sessions, isEmpty);
    expect(s.screenRecording, isFalse);
  });

  group('ServiceConnection', () {
    late FakeService svc;
    setUp(() async {
      svc = FakeService('tok-1');
      await svc.start();
    });
    tearDown(() => svc.stop());

    // SF-261213-31 ①: the device password, the shared key and the relay are the owner's; the app says the owner's token
    // on its command connection's first line, and only there.
    test("the app's command connection carries the owner's token; the watches do not", () async {
      final m = ServiceMonitor(
          readToken: () async => 'tok-1', readOwner: () async => 'own-1', port: svc.port, retry: const Duration(milliseconds: 20))
        ..start();
      addTearDown(m.dispose);
      for (var i = 0; i < 100 && !m.running; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 20));
      }
      expect(svc.firstLines.where((l) => l['owner'] == 'own-1'), hasLength(1), reason: '${svc.firstLines}');
      expect(svc.firstLines.every((l) => l['token'] == 'tok-1'), isTrue);
      final own = await m.ownConnection();
      addTearDown(own.close);
      for (var i = 0; i < 100 && svc.firstLines.where((l) => l['owner'] == 'own-1').length < 2; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 20));
      }
      expect(svc.firstLines.where((l) => l['owner'] == 'own-1'), hasLength(2), reason: 'its own connections too');
    });

    test('without an owner token file the first line is as before', () async {
      final d = Directory.systemTemp.createTempSync('owner');
      addTearDown(() => d.deleteSync(recursive: true));
      expect(await ownerFileReader(() => d.path)(), isNull);
      File('${d.path}${Platform.pathSeparator}owner.token').writeAsStringSync('abc\n');
      expect(await ownerFileReader(() => d.path)(), 'abc');
    });

    test('sends the token line first, then commands', () async {
      final c = await ServiceConnection.connect(token: 'tok-1', port: svc.port);
      final st = await c.status();
      expect(svc.firstLines.single, {'token': 'tok-1'});
      expect(st.name, 'bruce-mac');
      expect(st.password, 'ab12cd34');
      expect(st.screenRecording, isTrue);

      await c.setPassword('newpw');
      await c.kick(5);
      expect(svc.received.map((m) => m['cmd']), ['status', 'set_password', 'kick']);
      expect(svc.received[1]['password'], 'newpw');
      expect(svc.received[2], {'cmd': 'kick', 'sid': 5});
      await c.close();
    });

    test('history asks for a limit and returns the events; status carries log_dir', () async {
      svc.history = [
        {'ev': 'auth_fail', 'peer': 'p'},
      ];
      final c = await ServiceConnection.connect(token: 'tok-1', port: svc.port);
      expect((await c.status()).logDir, '/Users/u/Library/Logs/rapp');
      expect(await c.history(limit: 7), svc.history);
      expect(svc.received.last, {'cmd': 'history', 'limit': 7});
      await c.close();
    });

    test('stateUrl reads url from the state reply', () async {
      final m = ServiceMonitor(readToken: () async => 'tok-1', port: svc.port, retry: const Duration(milliseconds: 20))..start();
      addTearDown(m.dispose);
      for (var i = 0; i < 100 && !m.running; i++) {
        await Future<void>.delayed(const Duration(milliseconds: 20));
      }
      svc.replies['state'] = {'ok': true, 'url': 'http://localhost:28003'};
      expect(await m.stateUrl(), 'http://localhost:28003');
      svc.replies['state'] = {'ok': true, 'url': null};
      expect(await m.stateUrl(), isNull);
      svc.replies['state'] = {'ok': false, 'error': 'no'};
      expect(await m.stateUrl(), isNull);
    });

    test('a wrong token makes requests fail instead of hanging', () async {
      final c = await ServiceConnection.connect(token: 'wrong', port: svc.port);
      await expectLater(c.status(), throwsA(isA<ServiceException>()));
      await c.close();
    });

    test('status parses update and lost flag', () async {
      svc.update = {'current': '0.4.1', 'state': 'ready', 'latest': '0.5.0', 'needs_confirm': true, 'can_rollback': true};
      svc.lostAfterUpdate = true;
      final c = await ServiceConnection.connect(token: 'tok-1', port: svc.port);
      final st = await c.status();
      expect(st.permissionsLostAfterUpdate, isTrue);
      expect(st.update!.current, '0.4.1');
      expect(st.update!.state, 'ready');
      expect(st.update!.latest, '0.5.0');
      expect(st.update!.needsConfirm, isTrue);
      expect(st.update!.canRollback, isTrue);
      await c.close();
    });

    test('an older status without update has update == null', () async {
      final c = await ServiceConnection.connect(token: 'tok-1', port: svc.port);
      final st = await c.status();
      expect(st.update, isNull);
      expect(st.permissionsLostAfterUpdate, isFalse);
      await c.close();
    });

    test('update commands send the right json', () async {
      svc.replies['permissions_reset'] = {'ok': true, 'screen_recording_reset': true, 'accessibility_reset': false};
      final c = await ServiceConnection.connect(token: 'tok-1', port: svc.port);
      await c.updateCheck();
      await c.updateApply();
      await c.updateApply(confirm: true);
      await c.updateDismiss('0.5.0');
      await c.updateRollback();
      await c.setUpdate(autoUpdate: false);
      await c.setUpdate(checkUpdates: true);
      final reset = await c.permissionsReset();
      expect(svc.received, [
        {'cmd': 'update_check'},
        {'cmd': 'update_apply', 'confirm_signature_change': false},
        {'cmd': 'update_apply', 'confirm_signature_change': true},
        {'cmd': 'update_dismiss', 'version': '0.5.0'},
        {'cmd': 'update_rollback'},
        {'cmd': 'set_update', 'auto_update': false},
        {'cmd': 'set_update', 'check_updates': true},
        {'cmd': 'permissions_reset'},
      ]);
      expect(reset['accessibility_reset'], isFalse);
      await c.close();
    });

    test('an update error keeps its page', () async {
      svc.replies['update_apply'] = {'ok': false, 'error': '这次需要管理员密码', 'page': 'https://example.invalid/tag'};
      final c = await ServiceConnection.connect(token: 'tok-1', port: svc.port);
      await expectLater(
          c.updateApply(),
          throwsA(isA<ServiceException>()
              .having((e) => e.message, 'message', '这次需要管理员密码')
              .having((e) => e.page, 'page', 'https://example.invalid/tag')));
      await c.close();
    });

    test('ok:false replies throw ServiceException with the error text', () async {
      final c = await ServiceConnection.connect(token: 'tok-1', port: svc.port);
      await expectLater(
          c.request({'cmd': 'nope'}),
          throwsA(isA<ServiceException>().having((e) => e.message, 'message', 'unknown cmd')));
      await c.close();
    });
  });

  group('ServiceMonitor', () {
    test('ipcPortReader: ports.json, else 22029', () async {
      final dir = Directory.systemTemp.createTempSync('rapp-ports');
      addTearDown(() => dir.deleteSync(recursive: true));
      final read = ipcPortReader(() => dir.path);
      expect(read(), 22029);
      final f = File('${dir.path}/ports.json');
      f.writeAsStringSync('{"port":22030,"ipc_port":22031}');
      expect(read(), 22031);
      // service.json is not read: the GUI never did, and a macOS service always writes ports.json.
      File('${dir.path}/service.json').writeAsStringSync('{"ipc_port":23000}');
      for (final bad in ['{ nope', '[1]', '{"ipc_port":0}', '{"ipc_port":70000}', '{"ipc_port":"22031"}']) {
        f.writeAsStringSync(bad);
        expect(read(), 22029, reason: bad);
      }
    });

    test('a ports.json nobody listens on, or a service with another token, reads as not running', () async {
      final gone = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
      final nobody = gone.port;
      await gone.close();
      final other = FakeService('someone-else');
      await other.start();
      var at = nobody;
      final m = ServiceMonitor(readToken: () async => 'tok-pj', readPort: () => at, retry: const Duration(milliseconds: 20));
      m.start();
      await Future<void>.delayed(const Duration(milliseconds: 200));
      expect((m.status, m.running), (null, false));
      at = other.port;
      await Future<void>.delayed(const Duration(milliseconds: 200));
      expect((m.status, m.running), (null, false));
      // The port is read again on every connect: once the file says where this user's service is, it is found.
      final svc = FakeService('tok-pj');
      await svc.start();
      at = svc.port;
      await until(() => m.status != null);
      expect(m.running, isTrue);
      m.dispose();
      await svc.stop();
      await other.stop();
    });
    test('setName: true when taken, false when refused, null from a service without set_name', () async {
      final svc = FakeService('tok-sn');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-sn', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      expect(await m.setName('书房'), isTrue);
      expect(svc.received.where((r) => r['cmd'] == 'set_name').single, {'cmd': 'set_name', 'name': '书房'});
      svc.replies['set_name'] = {'ok': false, 'error': 'bad name'};
      expect(await m.setName('x'), isFalse);
      svc.replies['set_name'] = {'ok': false, 'error': 'unknown cmd'};
      expect(await m.setName('x'), isNull);
      await svc.stop();
      m.dispose();
    });

    test('canvasCall hands back the raw reply; an old service says unknown cmd', () async {
      final svc = FakeService('tok-cv');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-cv', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      final link = AppCanvasLink(hub: () => null, monitor: () => m, online: (_) => false);
      expect(link.localId, '123456789');
      svc.replies['canvas_list'] = {'ok': true, 'canvas_dir': 'canvas/', 'canvases': ['canvas/a.canvas']};
      final l = await link.list('123456789', 'p');
      expect(l.canvasDir, 'canvas/');
      expect(l.canvases, ['canvas/a.canvas']);
      expect(svc.received.last, {'cmd': 'canvas_list', 'project': 'p'});
      svc.replies['canvas_files'] = {'ok': false, 'error': 'no_dir'};
      expect(await m.canvasCall({'cmd': 'canvas_files', 'project': 'p', 'file': 'canvas/a.canvas'}), {'ok': false, 'error': 'no_dir'});
      await expectLater(link.files('123456789', 'p', 'canvas/a.canvas'),
          throwsA(isA<CanvasFail>().having((e) => e.word, 'word', 'no_dir')));
      // An older service: unknown cmd.
      await expectLater(link.projectFile('123456789', 'p', 'a.md'),
          throwsA(isA<CanvasFail>().having((e) => e.word, 'word', 'unsupported')));
      await svc.stop();
      m.dispose();
    });

    test('checkPermissions asks the service and refreshes the status', () async {
      final svc = FakeService('tok-3');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-3', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      expect(m.status!.accessibility, isFalse);

      svc.perms = {'screen_recording': true, 'accessibility': true};
      await m.checkPermissions(prompt: true);
      expect(svc.received.where((r) => r['cmd'] == 'permissions').single, {'cmd': 'permissions', 'prompt': true});
      expect(m.status!.accessibility, isTrue);
      await m.checkPermissions();
      expect(svc.received.where((r) => r['cmd'] == 'permissions').last, {'cmd': 'permissions', 'prompt': false});

      await svc.stop();
      m.dispose();
    });

    test('auto_lock defaults to true and setAutoLock sends the right json', () async {
      expect(ServiceStatus.fromJson({'id': '1'}).autoLock, isTrue);
      expect(ServiceStatus.fromJson({'id': '1', 'auto_lock': false}).autoLock, isFalse);
      final svc = FakeService('tok-al');
      await svc.start();
      final c = await ServiceConnection.connect(token: 'tok-al', port: svc.port);
      await c.setAutoLock(false);
      expect(svc.received, [
        {'cmd': 'set_auto_lock', 'on': false},
      ]);
      await c.close();
      await svc.stop();
    });

    test('status reads the awake keys; an old service says none (awake spec §2.3)', () async {
      final old = ServiceStatus.fromJson({'id': '1'});
      expect((old.awake, old.awakeHeld, old.awakeBusy, old.awakeFailing), (null, false, 0, false));
      final st = ServiceStatus.fromJson({'id': '1', 'awake': true, 'awake_held': true, 'awake_busy': 2, 'awake_failing': true});
      expect((st.awake, st.awakeHeld, st.awakeBusy, st.awakeFailing), (true, true, 2, true));
      expect(ServiceStatus.fromJson({'id': '1', 'awake': false}).awake, isFalse);
      final svc = FakeService('tok-aw');
      await svc.start();
      final c = await ServiceConnection.connect(token: 'tok-aw', port: svc.port);
      await c.setAwake(false);
      expect(svc.received, [
        {'cmd': 'set_awake', 'on': false},
      ]);
      await c.close();
      await svc.stop();
    });

    test('status_reads_no_lock and setNoLock sends set_no_lock', () async {
      expect(ServiceStatus.fromJson({'id': '1'}).noLock, isFalse);
      final st = ServiceStatus.fromJson({'id': '1', 'no_lock': true, 'no_lock_held': true});
      expect(st.noLock, isTrue);
      expect(st.noLockHeld, isTrue);
      final svc = FakeService('tok-nl');
      await svc.start();
      final c = await ServiceConnection.connect(token: 'tok-nl', port: svc.port);
      await c.setNoLock(true);
      expect(svc.received, [
        {'cmd': 'set_no_lock', 'on': true},
      ]);
      await c.close();
      await svc.stop();
    });

    test('labels: read on connect, changed by setLabel / resetLabel, none from an older service', () async {
      final svc = FakeService('tok-lb')..labels = {'term:pty:k': {'title': '后端', 'note': ''}};
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-lb', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.labels != null);
      expect(m.labels!.labels['term:pty:k'], const SessionLabel(title: '后端'));
      await m.setLabel('com.apple.Safari', title: '', note: '查文档');
      expect(svc.received.where((r) => r['cmd'] == 'set_label').last,
          {'cmd': 'set_label', 'app': 'com.apple.Safari', 'title': '', 'note': '查文档'});
      expect(m.labels!.labels['com.apple.Safari'], const SessionLabel(note: '查文档'));
      await m.resetLabel('term:pty:k');
      expect(m.labels!.labels.containsKey('term:pty:k'), isFalse);
      expect(m.labels!.rev, 2);
      await svc.stop();
      m.dispose();

      final old = FakeService('tok-lb2')..labels = null;
      await old.start();
      final m2 = ServiceMonitor(readToken: () async => 'tok-lb2', port: old.port, retry: const Duration(milliseconds: 50));
      m2.start();
      await until(() => m2.status != null && m2.labelsUnsupported);
      expect((m2.labels, m2.labelsUnsupported), (null, true));
      await m2.refresh();
      expect(old.received.where((r) => r['cmd'] == 'labels'), hasLength(1));
      // Upgraded in place: the restarted service knows labels, and the monitor asks it again.
      old.labels = {'a': {'title': '新', 'note': ''}};
      old.dropAll();
      await until(() => m2.labels != null);
      expect((m2.labels!.labels['a'], m2.labelsUnsupported), (const SessionLabel(title: '新'), false));
      await old.stop();
      m2.dispose();
    });

    test('update wrappers ask the service and refresh the status', () async {
      final svc = FakeService('tok-4');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-4', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      svc.update = {'current': '0.4.1', 'state': 'idle', 'auto_update': false};
      await m.setUpdate(autoUpdate: false);
      expect(m.status!.update!.autoUpdate, isFalse);
      await m.updateCheck();
      await m.updateApply(confirm: true);
      await m.updateDismiss('0.5.0');
      await m.updateRollback();
      await m.permissionsReset();
      expect(svc.received.map((r) => r['cmd']).where((c) => c != 'status' && c != 'subscribe' && c != 'labels' && c != 'term' && c != 'watch_load' && c != 'term_watch' && c != 'watch_components'),
          ['set_update', 'update_check', 'update_apply', 'update_dismiss', 'update_rollback', 'permissions_reset']);
      await svc.stop();
      m.dispose();
    });

    test('watch_load fills load from its own connection, and follows each line', () async {
      final svc = FakeService('tok-wl')
        ..loadLines = [
          {'ok': true, 'at': 10, 'headroom': 80, 'tightest': 'cpu', 'term': true, 'items': {}, 'disks': [], 'warnings': [],
           'history': [{'at': 10, 'cpu': 20.0}]},
          {'ok': true, 'at': 15, 'headroom': 75, 'tightest': 'cpu', 'term': true, 'items': {}, 'disks': [], 'warnings': [],
           'point': {'at': 15, 'cpu': 25.0}},
        ];
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-wl', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.load?.at == 15);
      expect((m.load!.headroom, m.load!.history.length), (75, 2));
      expect(svc.received.where((r) => r['cmd'] == 'watch_load').single, {'cmd': 'watch_load'});
      // The service restarts: the load is dropped with the rest and asked for again.
      svc.dropAll();
      await until(() => !m.running);
      expect(m.load, isNull);
      await until(() => m.load != null);
      expect(svc.received.where((r) => r['cmd'] == 'watch_load').length, 2);
      await svc.stop();
      m.dispose();
    });

    test('an old service that does not know watch_load: no load, and it is not asked again until a reconnect', () async {
      final svc = FakeService('tok-old');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-old', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      await until(() => svc.received.any((r) => r['cmd'] == 'watch_load'));
      await Future<void>.delayed(const Duration(milliseconds: 300));
      expect(m.load, isNull);
      expect(m.running, isTrue);
      expect(svc.received.where((r) => r['cmd'] == 'watch_load').length, 1);
      await svc.stop();
      m.dispose();
    });

    Map<String, dynamic> terms(List<String> ids) => {
          'ok': true,
          'terms': [for (final id in ids) {'id': id, 'name': id.substring(9), 'command': 'zsh', 'host': null}],
          'hosts': [
            {'host': null, 'launchers': ['Terminal']},
          ],
        };
    int termWatches(FakeService svc) => svc.received.where((r) => r['cmd'] == 'term_watch').length;

    test('term_watch fills localTerms from its own connection and follows each line', () async {
      final svc = FakeService('tok-tw')
        ..termWatches = [
          [terms(['term:pty:a']), terms(['term:pty:a', 'term:pty:b'])],
        ];
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-tw', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.localTerms?.terms.length == 2);
      expect(m.localTerms!.terms.map((r) => r.id), ['term:pty:a', 'term:pty:b']);
      expect(m.localTerms!.hosts.single.launchers, ['Terminal']);
      expect(svc.received.where((r) => r['cmd'] == 'term_watch').single, {'cmd': 'term_watch'});
      // The service restarts: the list goes with the rest and is asked for again.
      svc.dropAll();
      await until(() => !m.running);
      expect(m.localTerms, isNull);
      await until(() => m.localTerms != null);
      expect(termWatches(svc), 2);
      await svc.stop();
      m.dispose();
    });

    test('a terminal row says which one opened it; nothing when a part is missing or no string', () async {
      const by = {'dev': 'd1', 'term': 'term:pty:ab', 'name': 'boss'};
      final bys = <Object?>[
        by,
        null,
        'boss',
        for (final k in by.keys) ...[
          {...by}..remove(k),
          {...by, k: 7},
          {...by, k: ''},
        ],
      ];
      final svc = FakeService('tok-by')
        ..termWatches = [
          [
            {
              'ok': true,
              'terms': [
                for (final (i, b) in bys.indexed)
                  {'id': 'term:pty:t$i', 'name': 't$i', 'command': 'zsh', 'host': null, 'by': ?b},
              ],
              'hosts': [],
            },
          ],
        ];
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-by', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.localTerms != null);
      final rows = m.localTerms!.terms;
      expect(rows, hasLength(bys.length));
      final first = rows.first.by!;
      expect((first.dev, first.term, first.name, first.key), ('d1', 'term:pty:ab', 'boss', 'd1/term:pty:ab'));
      expect([for (final r in rows.skip(1)) r.by], everyElement(isNull));
      await svc.stop();
      m.dispose();
    });

    test('a term_watch that ends with an error clears localTerms and is opened again on changed', () async {
      final svc = FakeService('tok-te')
        ..termWatches = [
          [terms(['term:pty:a']), {'ok': false, 'error': 'terminal sessions are off'}],
          [terms(['term:pty:c'])],
        ];
      await svc.start();
      final m = ServiceMonitor(
          readToken: () async => 'tok-te', port: svc.port, retry: const Duration(milliseconds: 50), rewatchGap: Duration.zero);
      m.start();
      await until(() => termWatches(svc) == 1 && m.localTerms == null);
      await Future<void>.delayed(const Duration(milliseconds: 100));
      expect(m.localTerms, isNull);
      svc.pushChanged();
      await until(() => m.localTerms?.terms.single.id == 'term:pty:c');
      expect(termWatches(svc), 2);
      // Watching again: a changed asks nothing more.
      svc.pushChanged();
      await Future<void>.delayed(const Duration(milliseconds: 200));
      expect(termWatches(svc), 2);
      await svc.stop();
      m.dispose();
    });

    test('after an ended term_watch, changed events within the gap ask once', () async {
      final svc = FakeService('tok-tg')
        ..termWatches = [
          [{'ok': false, 'error': 'terminal sessions are off'}],
        ];
      await svc.start();
      final m = ServiceMonitor(
          readToken: () async => 'tok-tg', port: svc.port, retry: const Duration(milliseconds: 50), rewatchGap: const Duration(hours: 1));
      m.start();
      await until(() => termWatches(svc) == 1);
      svc.pushChanged();
      svc.pushChanged();
      await Future<void>.delayed(const Duration(milliseconds: 300));
      expect(termWatches(svc), 1);
      expect(m.localTerms, isNull);
      await svc.stop();
      m.dispose();
    });

    test('a changed within the gap is not lost: the watch is opened once when the gap is over', () async {
      final svc = FakeService('tok-tl')
        ..termWatches = [
          [{'ok': false, 'error': 'terminal sessions are off'}],
          [terms(['term:pty:on'])],
        ];
      await svc.start();
      final m = ServiceMonitor(
          readToken: () async => 'tok-tl',
          port: svc.port,
          retry: const Duration(milliseconds: 50),
          rewatchGap: const Duration(milliseconds: 400));
      m.start();
      await until(() => termWatches(svc) == 1);
      // Terminals turned on again right away: its changed comes inside the gap, and nothing else follows.
      svc.pushChanged();
      svc.pushChanged();
      await Future<void>.delayed(const Duration(milliseconds: 100));
      expect(termWatches(svc), 1);
      await until(() => m.localTerms?.terms.single.id == 'term:pty:on');
      await Future<void>.delayed(const Duration(milliseconds: 500));
      expect(termWatches(svc), 2);
      await svc.stop();
      m.dispose();
    });

    test("an old service's unknown cmd is not asked again until reconnect", () async {
      final svc = FakeService('tok-to');
      await svc.start();
      final m = ServiceMonitor(
          readToken: () async => 'tok-to', port: svc.port, retry: const Duration(milliseconds: 50), rewatchGap: Duration.zero);
      m.start();
      await until(() => termWatches(svc) == 1);
      await Future<void>.delayed(const Duration(milliseconds: 100));
      svc.pushChanged();
      await Future<void>.delayed(const Duration(milliseconds: 300));
      expect(termWatches(svc), 1);
      expect(m.localTerms, isNull);
      // A restarted service may be a newer one: asked afresh.
      svc.dropAll();
      await until(() => termWatches(svc) == 2);
      await svc.stop();
      m.dispose();
    });

    Map<String, dynamic> load({required bool on}) => {
          'id': 'load', 'name': '系统资源', 'on': on, 'default': true, 'status': on ? 'running' : 'off',
          'supported': true, 'config_version': 0, 'rev': 0,
        };
    int watches(FakeService svc, String cmd) => svc.received.where((r) => r['cmd'] == cmd).length;

    test('status_reads_components_unreadable', () {
      expect(ServiceStatus.fromJson({'components_unreadable': true}).componentsUnreadable, isTrue);
      expect(ServiceStatus.fromJson({}).componentsUnreadable, isFalse);
    });

    test('watch_components fills components and follows each list', () async {
      final svc = FakeService('tok-wc')..components = [load(on: true)];
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-wc', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.components != null);
      expect(m.components!.single['on'], true);
      expect(m.componentsOld, isFalse);
      svc.pushComponents([load(on: false)]);
      await until(() => m.components!.single['on'] == false);
      await svc.stop();
      m.dispose();
    });

    test('an old service without watch_components: componentsOld, and not asked again until a reconnect', () async {
      final svc = FakeService('tok-wco');
      await svc.start();
      final m = ServiceMonitor(
          readToken: () async => 'tok-wco', port: svc.port, retry: const Duration(milliseconds: 50), rewatchGap: Duration.zero);
      m.start();
      await until(() => m.componentsOld);
      svc.pushChanged();
      await Future<void>.delayed(const Duration(milliseconds: 300));
      expect((m.components, watches(svc, 'watch_components')), (null, 1));
      await svc.stop();
      m.dispose();
    });

    test('load_switched_off_hides_the_load_and_it_comes_back_when_on', () async {
      final svc = FakeService('tok-lo')
        ..loadOff = true
        ..components = [load(on: false)]
        ..loadLines = [
          {'ok': true, 'at': 10, 'headroom': 80, 'tightest': 'cpu', 'term': true, 'items': {}, 'disks': [], 'warnings': [],
           'history': []},
        ];
      await svc.start();
      final m = ServiceMonitor(
          readToken: () async => 'tok-lo', port: svc.port, retry: const Duration(milliseconds: 50), rewatchGap: Duration.zero);
      m.start();
      await until(() => m.components != null && watches(svc, 'watch_load') == 1);
      // component_off: no load, no retry loop, still connected.
      svc.pushChanged();
      await Future<void>.delayed(const Duration(milliseconds: 300));
      expect((m.load, m.running, watches(svc, 'watch_load')), (null, true, 1));
      // Switched on again: the list says so and the load watch opens again.
      svc.loadOff = false;
      svc.pushComponents([load(on: true)]);
      await until(() => m.load?.at == 10);
      expect(watches(svc, 'watch_load'), 2);
      // Another list while the watch is open asks nothing more.
      svc.pushComponents([load(on: true)]);
      await Future<void>.delayed(const Duration(milliseconds: 200));
      expect(watches(svc, 'watch_load'), 2);
      await svc.stop();
      m.dispose();
    });

    test('setComponent sends set_component; stale comes back with the newest item, other refusals throw', () async {
      final svc = FakeService('tok-sc')..components = [load(on: true)];
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-sc', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.components != null);
      svc.replies['set_component'] = {'ok': true, 'component': load(on: false)};
      final r = await m.setComponent('load', on: false);
      expect((r.item.on, r.stale), (false, false));
      expect(svc.received.where((x) => x['cmd'] == 'set_component').last, {'cmd': 'set_component', 'id': 'load', 'on': false});
      expect(m.components!.single['on'], false);
      svc.replies['set_component'] = {'ok': false, 'error': 'stale', 'component': {...load(on: true), 'rev': 5}};
      final s = await m.setComponent('load', config: {'x': 1}, rev: 2);
      expect((s.stale, s.item.rev), (true, 5));
      expect(svc.received.where((x) => x['cmd'] == 'set_component').last,
          {'cmd': 'set_component', 'id': 'load', 'config': {'x': 1}, 'rev': 2});
      svc.replies['set_component'] = {'ok': false, 'error': 'unknown component'};
      await expectLater(m.setComponent('nope', on: true),
          throwsA(isA<ServiceException>().having((e) => e.message, 'message', 'unknown component')));
      await svc.stop();
      m.dispose();
    });

    test('termOpen and termFront send the right json', () async {
      final svc = FakeService('tok-tf');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-tf', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      expect(await m.termOpen(app: 'Terminal', from: 'last'), 'term:pty:n');
      expect(svc.received.where((r) => r['cmd'] == 'term_open').single, {'cmd': 'term_open', 'app': 'Terminal', 'from': 'last'});
      await m.termFront('term:pty:a');
      expect(svc.received.where((r) => r['cmd'] == 'term_front').single, {'cmd': 'term_front', 'term': 'term:pty:a'});
      svc.replies['term_front'] = {'ok': false, 'error': 'not-found'};
      await expectLater(
          m.termFront('term:pty:a'), throwsA(isA<ServiceException>().having((e) => e.message, 'message', 'not-found')));
      await m.termReset('term:pty:a');
      expect(svc.received.where((r) => r['cmd'] == 'term_reset').single, {'cmd': 'term_reset', 'term': 'term:pty:a'});
      await svc.stop();
      m.dispose();
    });

    test('termClean and termCleanUndo send the right json, and read the answers', () async {
      final svc = FakeService('tok-cl');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-cl', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      svc.replies['term_clean_app'] = {
        'ok': true,
        'terms': [{'key': 'a', 'id': 'term:pty:a', 'name': 'zsh', 'why': 'idle'}],
        'saved': [{'key': 'c', 'name': 'old', 'why': 'saved'}],
      };
      final found = await m.termClean(dry: true);
      expect((found.terms.single.id, found.saved.single.key, found.saved.single.why), ('term:pty:a', 'c', 'saved'));
      svc.replies['term_clean_app'] = {
        'ok': true,
        'closed': [{'key': 'a', 'id': 'term:pty:a', 'name': 'zsh', 'why': 'idle'}],
        'forgot': [],
        'skipped': [{'key': 'c', 'name': 'old', 'why': 'changed'}],
      };
      final done = await m.termClean(terms: ['term:pty:a'], keys: ['c']);
      expect(done.doneKeys, ['a']);
      expect(done.skipped.single.why, 'changed');
      expect(svc.received.where((r) => r['cmd'] == 'term_clean_app').toList(), [
        {'cmd': 'term_clean_app', 'dry': true},
        {'cmd': 'term_clean_app', 'terms': ['term:pty:a'], 'keys': ['c']},
      ]);
      svc.replies['term_clean_undo_app'] = {
        'ok': true,
        'reopened': [{'key': 'a', 'id': 'term:pty:a'}],
        'restored': [],
        'failed': [{'key': 'b', 'error': 'gone'}],
      };
      final back = await m.termCleanUndo(['a', 'b']);
      expect(back.reopened, ['a']);
      expect((back.back, back.failed.single.error), (1, 'gone'));
      expect(svc.received.where((r) => r['cmd'] == 'term_clean_undo_app').single, {'cmd': 'term_clean_undo_app', 'keys': ['a', 'b']});
      svc.replies['term_clean_app'] = {'ok': false, 'error': 'unknown cmd'};
      await expectLater(m.termClean(dry: true), throwsA(isA<ServiceException>()));
      await svc.stop();
      m.dispose();
    });

    test('setTermApps sends the order and shows it at once; a refusal leaves the list as it was', () async {
      final svc = FakeService('tok-ta')
        ..termWatches = [
          [
            {
              'ok': true,
              'hosts': [
                {
                  'launchers': ['Terminal', 'Ghostty'],
                  'ordered': false,
                  'saved': [
                    {'key': 'k', 'name': 'n'},
                  ],
                },
              ],
            },
          ],
        ];
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-ta', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null && m.localTerms != null);
      final row = m.localTerms!.hosts.single.saved.single;
      var told = 0;
      m.addListener(() => told++);
      await m.setTermApps(['Ghostty', 'Terminal']);
      expect(svc.received.where((r) => r['cmd'] == 'set_term_apps').single,
          {'cmd': 'set_term_apps', 'apps': ['Ghostty', 'Terminal']});
      final h = m.localTerms!.hosts.single;
      expect(h.launchers, ['Ghostty', 'Terminal']);
      expect((h.ordered, h.saved.single), (true, row));
      expect(told, greaterThan(0));
      svc.replies['set_term_apps'] = {'ok': false, 'error': 'unknown terminal app'};
      await expectLater(m.setTermApps(['Terminal', 'x']), throwsA(isA<ServiceException>()));
      expect(m.localTerms!.hosts.single.launchers, ['Ghostty', 'Terminal']);
      await svc.stop();
      m.dispose();
    });

    test('termHistory: read on connect and at a change, set by setTermHistory, none from an older service', () async {
      final svc = FakeService('tok-th')..termHistory = true;
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-th', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null && m.termHistory != null);
      expect(m.termHistory, true);
      var told = 0;
      m.addListener(() => told++);
      await m.setTermHistory(false);
      // Nothing else goes along: terminals stay allowed or not.
      expect(svc.received.where((r) => r['cmd'] == 'set_term').single, {'cmd': 'set_term', 'history': false});
      expect((m.termHistory, told > 0), (false, true));
      svc.replies['set_term'] = {'ok': false, 'error': 'could not save term.json'};
      await expectLater(m.setTermHistory(true), throwsA(isA<ServiceException>()));
      expect(m.termHistory, false);
      // Changed by somebody else.
      svc.termHistory = true;
      svc.pushChanged();
      await until(() => m.termHistory == true);
      svc.replies['term'] = {'ok': false, 'error': 'term.json is invalid'};
      svc.pushChanged();
      await until(() => m.termHistory == null);
      expect(m.status, isNotNull);
      // An older one takes its place.
      svc.replies.remove('term');
      svc.pushChanged();
      await until(() => m.termHistory == true);
      svc.termHistory = null;
      svc.dropAll();
      await until(() => m.status == null);
      expect(m.termHistory, null);
      await until(() => m.status != null);
      expect(m.termHistory, null);
      await svc.stop();
      m.dispose();
    });

    test('gui_windows is sent when it changes and again after a reconnect', () async {
      final svc = FakeService('tok-gw');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-gw', port: svc.port, retry: const Duration(milliseconds: 50));
      m.setGuiWindows(1); // before connecting: sent once connected
      m.start();
      await until(() => m.status != null);
      List<Object?> sent() => svc.received.where((r) => r['cmd'] == 'gui_windows').map((r) => r['count']).toList();
      await until(() => sent().length == 1);
      expect(sent(), [1]);
      m.setGuiWindows(2);
      m.setGuiWindows(2);
      await until(() => sent().length == 2);
      expect(sent(), [1, 2]);
      svc.dropAll();
      await until(() => !m.running);
      await until(() => m.running);
      await until(() => sent().length == 3);
      expect(sent(), [1, 2, 2]);
      await svc.stop();
      m.dispose();
    });

    test('a service that does not know gui_windows still connects', () async {
      final svc = FakeService('tok-gw2')..replies['gui_windows'] = {'ok': false, 'error': 'unknown cmd'};
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-gw2', port: svc.port, retry: const Duration(milliseconds: 50));
      m.setGuiWindows(3);
      m.start();
      await until(() => m.status != null);
      expect(m.error, isNull);
      await svc.stop();
      m.dispose();
    });

    test('remote share calls use their own connection', () async {
      final svc = FakeService('tok-r1')..holdRemote = const Duration(seconds: 1);
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-r1', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      var done = false;
      final call = m.shares(to: '123456789').then((_) => done = true);
      await until(() => svc.received.any((r) => r['cmd'] == 'shares'));
      await m.refresh().timeout(const Duration(milliseconds: 500));
      expect(done, isFalse);
      await call;
      expect(done, isTrue);
      await svc.stop();
      m.dispose();
    });

    test('host_act has a connection of its own: a 重新上岗 does not hold up the others', () async {
      final svc = FakeService('tok-ha')..holdRemote = const Duration(seconds: 1);
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-ha', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      // The shared connection for the others is open already.
      await m.shares();
      var done = false;
      final call = m.hostAct({'act': 'restart'}).then((r) {
        done = true;
        return r;
      });
      await until(() => svc.received.any((r) => r['cmd'] == 'host_act'));
      await m.shares().timeout(const Duration(milliseconds: 500));
      expect(done, isFalse);
      expect((await call)['act'], 'restart');
      await svc.stop();
      m.dispose();
    });

    test('stateService asks state with to', () async {
      final svc = FakeService('tok-ss');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-ss', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      await until(() => svc.received.any((r) => r['cmd'] == 'watch_load'));
      svc.replies['state'] = {'ok': true, 'on': true, 'port': 8102};
      expect(await m.stateService(to: '111111111', on: true), {'ok': true, 'on': true, 'port': 8102});
      expect(svc.received.last, {'cmd': 'state', 'to': '111111111', 'on': true});
      await m.stateService();
      expect(svc.received.last, {'cmd': 'state'});
      await svc.stop();
      m.dispose();
    });

    test('stateHost reads outbox.dest', () async {
      final svc = FakeService('tok-sh');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-sh', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      svc.replies['state'] = {'ok': true, 'outbox': {'dest': {'id': '222222222', 'port': 8102}}};
      expect(await m.stateHost(), '222222222');
      svc.replies['state'] = {'ok': true, 'outbox': {'dest': {'local': 8102}}};
      expect(await m.stateHost(), m.status!.id);
      expect(m.status!.id, isNotNull);
      svc.replies['state'] = {'ok': true, 'outbox': {'dest': null}};
      expect(await m.stateHost(), isNull);
      await svc.stop();
      m.dispose();
    });

    test('share sends to, ports, note and allow; leaves out what is null', () async {
      final svc = FakeService('tok-r2');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-r2', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      await until(() => svc.received.any((r) => r['cmd'] == 'watch_load'));
      await m.share(to: '123456789', ports: [8000]);
      expect(svc.received.last, {'cmd': 'share', 'to': '123456789', 'ports': [8000]});
      await m.share(ports: [22, 80], note: 'n', allow: ['ab']);
      expect(svc.received.last, {'cmd': 'share', 'ports': [22, 80], 'note': 'n', 'allow': ['ab']});
      await m.unshare(port: 8000);
      expect(svc.received.last, {'cmd': 'unshare', 'port': 8000});
      await svc.stop();
      m.dispose();
    });

    test('a window that takes views subscribes for them with the owner\'s token, shows each and answers', () async {
      final svc = FakeService('tok-v');
      await svc.start();
      final m = ServiceMonitor(
          readToken: () async => 'tok-v', readOwner: () async => 'own-v', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      bool viewsSub(Map<String, dynamic> r) => r['cmd'] == 'subscribe' && r['views'] == true;
      expect(svc.received.where(viewsSub), isEmpty, reason: 'nothing shows views yet (the connection manager never does)');
      expect(svc.received.firstWhere((r) => r['cmd'] == 'subscribe').containsKey('owner'), isFalse);

      final asked = <Map<String, dynamic>>[];
      m.takeViews((a) async {
        asked.add(a);
        if (a['path'] == '/boom.md') throw StateError('x');
        return {'ok': true, 'shown': 'reader'};
      });
      await until(() => svc.received.any(viewsSub));
      expect(svc.received.firstWhere(viewsSub)['owner'], 'own-v');

      svc.pushView({'id': 7, 'kind': 'file', 'path': '/a.md'});
      await until(() => svc.received.any((r) => r['cmd'] == 'view_done'));
      expect(asked.single['path'], '/a.md');
      expect(svc.received.lastWhere((r) => r['cmd'] == 'view_done'), {'cmd': 'view_done', 'id': 7, 'ok': true, 'shown': 'reader'});

      // A window that fails to show it says so.
      svc.pushView({'id': 8, 'kind': 'file', 'path': '/boom.md'});
      await until(() => svc.received.where((r) => r['cmd'] == 'view_done').length == 2);
      expect(svc.received.lastWhere((r) => r['cmd'] == 'view_done'), {'cmd': 'view_done', 'id': 8, 'ok': false, 'code': 'failed'});

      // A new connection subscribes for them at once.
      svc.dropAll();
      await until(() => svc.received.where(viewsSub).length == 2);
      await svc.stop();
      m.dispose();
    });

    test('subscribe → changed triggers a fresh status', () async {
      final svc = FakeService('tok-2');
      await svc.start();
      final m = ServiceMonitor(readToken: () async => 'tok-2', port: svc.port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.status != null);
      expect(m.running, isTrue);
      expect(m.status!.sessions, isEmpty);
      expect(svc.received.where((r) => r['cmd'] == 'subscribe'), hasLength(1));

      svc.sessions = 2;
      svc.pushChanged();
      await until(() => m.status!.sessions.length == 2);
      expect(svc.received.where((r) => r['cmd'] == 'status').length, greaterThanOrEqualTo(2));

      await svc.stop();
      await until(() => !m.running);
      m.dispose();
    });

    group('leases', () {
      late FakeService svc;
      late ServiceMonitor m;
      setUp(() async {
        svc = FakeService('tok-l');
        await svc.start();
        m = ServiceMonitor(readToken: () async => 'tok-l', port: svc.port)..start();
        const own = {'watch_load', 'term_watch', 'watch_components'};
        await until(() => {for (final r in svc.received) r['cmd']}.containsAll(own));
        svc.received.clear();
      });
      tearDown(() async {
        m.dispose();
        await svc.stop();
      });

      test('asks the service, and says why not', () async {
        svc.replies['lease'] = {'ok': true, 'port': 53428, 'local': 28005, 'temp': true};
        expect(await ServiceLeases(m).lease('111', 53428, 'http', term: 'term:pty:k1'), (local: 28005, temp: true));
        expect(svc.received, [
          {'cmd': 'lease', 'to': '111', 'port': 53428, 'proto': 'http', 'term': 'term:pty:k1'},
        ]);
        svc.replies['lease'] = {'ok': false, 'error': 'not allowed'};
        await expectLater(ServiceLeases(m).lease('111', 53428, 'http'),
            throwsA(isA<ServiceException>().having((e) => e.message, 'message', 'not allowed')));
        expect(svc.received.last, {'cmd': 'lease', 'to': '111', 'port': 53428, 'proto': 'http'});
      });
    });

    group('files of a session', () {
      late FakeService svc;
      late ServiceMonitor m;
      late ServiceFiles files;
      setUp(() async {
        svc = FakeService('tok-f');
        await svc.start();
        m = ServiceMonitor(readToken: () async => 'tok-f', port: svc.port)..start();
        // Its own watches are opened after it runs, each on a connection of its own: all three must be in before the list
        // is cleared.
        const own = {'watch_load', 'term_watch', 'watch_components'};
        await until(() => {for (final r in svc.received) r['cmd']}.containsAll(own));
        files = ServiceFiles(m);
        svc.received.clear();
      });
      tearDown(() async {
        m.dispose();
        await svc.stop();
      });

      test('lists them', () async {
        svc.replies['res_ls'] = {
          'ok': true,
          'items': [
            {'addr': 'rapp://1', 'path': '/w/a.md', 'size': 5, 'exists': true, 'seen': ['a.md']},
          ],
          'looked': false,
        };
        final l = (await files.list('111', 'term:pty:a'))!;
        expect(l.looked, isFalse);
        expect(l.items, const [TermFile(addr: 'rapp://1', path: '/w/a.md', size: 5, seen: ['a.md'])]);
        expect(svc.received, [
          {'cmd': 'res_ls', 'device': '111', 'term': 'term:pty:a', 'dirs': true},
        ]);
        expect(l.opens, isFalse);
        svc.replies['res_ls']!['opens'] = true;
        expect((await files.list('111', 'term:pty:a'))!.opens, isTrue);
      });

      test('has one opened on its device, and says why not', () async {
        svc.replies['res_open'] = {'ok': true, 'app': 'com.x', 'name': 'X'};
        expect(await files.openThere('111', 'rapp://1'), (app: 'com.x', name: 'X'));
        expect(svc.received, [
          {'cmd': 'res_open', 'addr': 'rapp://1'},
        ]);
        for (final (e, why) in [('runnable', 'runnable'), ('unknown op', 'unknown op'), ('unknown cmd', 'old service')]) {
          svc.replies['res_open'] = {'ok': false, 'error': e};
          await expectLater(files.openThere('111', 'rapp://1'), throwsA(isA<FileError>().having((e) => e.why, 'why', why)));
        }
        svc.replies['res_open'] = {'ok': true};
        await expectLater(files.openThere('111', 'rapp://1'), throwsA(isA<FileError>()));
      });

      test('asks its service for a link, and says why not', () async {
        const s = <String, Object>{'base': 'https://s', 'key': 'k', 'days': 30};
        svc.replies['res_link'] = {'ok': true, 'url': 'https://s/x', 'expires_at': 5, 'updated': true};
        final l = await files.link('111', term: 't', path: '/w/a.md', settings: s);
        expect((l.url, l.expiresAt, l.updated), ('https://s/x', 5, true));
        expect(svc.received.last, {'cmd': 'res_link', 'device': '111', 'term': 't', 'path': '/w/a.md', 'base': 'https://s', 'key': 'k', 'days': 30});
        svc.replies['res_link'] = {'ok': false, 'error': 'too big', 'name': 'a.png'};
        await expectLater(files.link('111', path: '/a', settings: s),
            throwsA(isA<LinkError>().having((e) => (e.why, e.name), 'why', ('too big', 'a.png'))));
        svc.replies['res_link'] = {'ok': false, 'error': 'unknown cmd'};
        await expectLater(files.link('111', path: '/a', settings: s), throwsA(isA<FileError>().having((e) => e.why, 'why', 'old service')));
        svc.replies['res_link'] = {'ok': true};
        await expectLater(files.link('111', path: '/a', settings: s), throwsA(isA<FileError>().having((e) => e.why, 'why', 'bad reply')));
      });

      test('a link from a service that is not running fails with its words, not an exception of the service', () async {
        final dead = ServiceFiles(ServiceMonitor(readToken: () async => null, port: 1));
        await expectLater(dead.link('111', path: '/a', settings: const {}),
            throwsA(isA<FileError>().having((e) => e.why, 'why', 'service not running')));
        svc.replies['res_link'] = {'ok': false};
        await expectLater(files.link('111', path: '/a', settings: const {}),
            throwsA(isA<LinkError>().having((e) => e.why, 'why', 'bad reply')));
      });

      test('says what is in a folder, and why not', () async {
        svc.replies['res_dir'] = {
          'ok': true,
          'path': '/w/docs',
          'items': [
            {'name': 'a.md', 'path': '/w/docs/a.md', 'addr': 'rapp://111/t/w/docs/a.md', 'size': 3},
          ],
          'more': 0,
        };
        final l = await files.listDir('111', 'rapp://111/t/w/docs');
        expect((l.path, l.more), ('/w/docs', 0));
        expect([for (final e in l.entries) (e.name, e.size)], [('a.md', 3)]);
        expect(svc.received, [
          {'cmd': 'res_dir', 'addr': 'rapp://111/t/w/docs'},
        ]);
        for (final (e, why) in [('denied', 'denied'), ('unknown op', 'unknown op'), ('unknown cmd', 'old service')]) {
          svc.replies['res_dir'] = {'ok': false, 'error': e};
          await expectLater(files.listDir('111', 'rapp://1'), throwsA(isA<FileError>().having((e) => e.why, 'why', why)));
        }
        svc.replies['res_dir'] = {'ok': true, 'items': []};
        await expectLater(files.listDir('111', 'rapp://1'), throwsA(isA<FileError>().having((e) => e.why, 'why', 'bad reply')));
      });

      test('an older device has no list, any other error is thrown', () async {
        for (final e in ['unknown op', 'old version', 'unknown cmd']) {
          svc.replies['res_ls'] = {'ok': false, 'error': e};
          expect(await files.list('111', 't'), isNull, reason: e);
        }
        // It has a list, but is from before it looked at the screen.
        svc.replies['res_ls'] = {'ok': true, 'items': []};
        expect(await files.list('111', 't'), isNull);
        svc.replies['res_ls'] = {'ok': false, 'error': 'offline'};
        await expectLater(files.list('111', 't'), throwsA(isA<ServiceException>()));
      });

      test('gets one as a person, and says why not', () async {
        svc.replies['res_get'] = {'ok': true, 'path': '/c/a.md', 'bytes': 5, 'fresh': true};
        final got = await files.get('111', 'rapp://1').done;
        expect((got.path, got.stale, got.why, got.at), ('/c/a.md', false, null, null));
        expect(svc.received, [
          {'cmd': 'res_get', 'addr': 'rapp://1', 'ui': true, 'progress': true},
        ]);
        svc.replies['res_get'] = {'ok': false, 'error': 'gone'};
        await expectLater(files.get('111', 'rapp://1').done, throwsA(isA<FileError>().having((e) => e.why, 'why', 'gone')));
      });

      test('a big one is told with its size', () async {
        svc.replies['res_get'] = {'ok': false, 'error': 'big', 'size': 6};
        await expectLater(
            files.get('111', 'rapp://1', askOver: 5, refs: true).done, throwsA(isA<FileTooBig>().having((e) => e.size, 'size', 6)));
        expect(svc.received, [
          {'cmd': 'res_get', 'addr': 'rapp://1', 'ui': true, 'ask_over': 5, 'refs': true, 'progress': true},
        ]);
      });

      test('neither holds up the other requests, and stop closes the connection of the get', () async {
        svc.holdFiles = true;
        final list = expectLater(files.list('111', 't'), throwsA(anything));
        final g = files.get('111', 'rapp://1');
        final done = expectLater(g.done, throwsA(isA<FileError>().having((e) => e.why, 'why', 'broken off')));
        await until(() => svc.filesHeld.length == 2);
        await m.shares(to: 'mini').timeout(const Duration(seconds: 2));
        await m.refresh().timeout(const Duration(seconds: 2));
        g.stop();
        await done;
        await until(() => svc.filesHeld.length == 1);
        expect(m.running, isTrue);
        svc.dropAll();
        await list;
      });

      test('stopped before it is connected: nothing is asked for', () async {
        final g = files.get('111', 'rapp://1')..stop();
        await expectLater(g.done, throwsA(isA<FileError>()));
        expect(svc.received, isEmpty);
      });

      Matcher failsWith(String why) => throwsA(isA<FileError>().having((e) => e.why, 'why', why));

      test('gets one telling how far it is; an older service only answers', () async {
        svc.getLines = [
          {'got': 0, 'size': 10},
          {'got': 10, 'size': 10},
          {'ok': true, 'path': '/c/a.md', 'bytes': 10, 'fresh': true},
        ];
        final far = <(int, int)>[];
        expect((await files.get('111', 'rapp://1', onProgress: (got, size) => far.add((got, size))).done).path, '/c/a.md');
        expect(far, [(0, 10), (10, 10)]);
        svc.getLines = [
          {'ok': true, 'path': '/c/a.md', 'bytes': 10, 'fresh': true},
        ];
        var told = 0;
        expect((await files.get('111', 'rapp://1', onProgress: (_, _) => told++).done).path, '/c/a.md');
        expect(told, 0);
        svc.getLines = [
          {'got': 0, 'size': 10},
          {'ok': false, 'error': 'big', 'size': 10},
        ];
        await expectLater(files.get('111', 'rapp://1', askOver: 5).done, throwsA(isA<FileTooBig>().having((e) => e.size, 'size', 10)));
        await until(() => svc.filesHeld.isEmpty);
      });

      test('a get whose connection ends without a reply is broken off', () async {
        svc.getLines = [
          {'got': 5, 'size': 10},
        ];
        var told = 0;
        final g = files.get('111', 'rapp://1', onProgress: (_, _) => told++);
        final done = expectLater(g.done, failsWith('broken off'));
        await until(() => svc.filesHeld.length == 1 && told == 1);
        svc.filesHeld.single.destroy();
        await done;
      });

      test('a computer shows originals: no preview is got', () async {
        expect(await files.preview('111', 'rapp://1/a.png').done, isNull);
        expect(svc.received, isEmpty);
      });

      test('puts one as a person, telling how far it is', () async {
        svc.putLines = [
          {'sent': 0, 'size': 10},
          {'sent': 10, 'size': 10},
          {'ok': true, 'path': '/far/a.png', 'addr': 'x'},
        ];
        final far = <(int, int)>[];
        final p = files.put('111', 'term:pty:a', '/d/a.png', onProgress: (sent, size) => far.add((sent, size)));
        expect(await p.done, '/far/a.png');
        expect(far, [(0, 10), (10, 10)]);
        expect(await files.put('111', 'term:pty:a', '/d/a.png', again: true).done, '/far/a.png');
        const sent = {'cmd': 'res_put', 'to': '111/term:pty:a', 'file': '/d/a.png', 'ui': true, 'progress': true};
        expect(svc.received, [
          sent,
          {...sent, 'again': true},
        ]);
        await until(() => svc.filesHeld.isEmpty);
      });

      test('an older service here answers one line, or does not know it', () async {
        svc.putLines = [
          {'ok': true, 'path': '/far/a.png', 'addr': 'x'},
        ];
        var told = 0;
        expect(await files.put('111', 't', '/a', onProgress: (_, _) => told++).done, '/far/a.png');
        expect(told, 0);
        svc.putLines = null;
        await expectLater(files.put('111', 't', '/a').done, failsWith('old service'));
        svc.putLines = [
          {'ok': false, 'error': 'unknown op'},
        ];
        await expectLater(files.put('111', 't', '/a').done, failsWith('unknown op'));
      });

      test('a put without a reply may have landed unless bytes were missing', () async {
        for (final (lines, why) in [
          (<Map<String, dynamic>>[], 'no answer'),
          ([{'sent': 10, 'size': 10}], 'no answer'),
          ([{'sent': 9, 'size': 10}], 'broken off'),
        ]) {
          for (final stops in [true, false]) {
            svc.putLines = lines;
            var told = 0;
            final p = files.put('111', 't', '/a', onProgress: (_, _) => told++);
            final done = expectLater(p.done, failsWith(why));
            await until(() => svc.filesHeld.length == 1 && told == lines.length);
            stops ? p.stop() : svc.filesHeld.single.destroy();
            await done;
            svc.filesHeld.clear();
          }
        }
      });

      test('a put stopped before it is connected: nothing is asked for', () async {
        final p = files.put('111', 't', '/a')..stop();
        await expectLater(p.done, failsWith('broken off'));
        expect(svc.received, isEmpty);
      });
    });

    test('missing token file → not running with an error, no crash', () async {
      final m = ServiceMonitor(readToken: () async => null, port: 1, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.error != null);
      expect(m.running, isFalse);
      m.dispose();
    });

    test('nothing listening → not running', () async {
      final probe = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
      final port = probe.port;
      await probe.close();
      final m = ServiceMonitor(readToken: () async => 't', port: port, retry: const Duration(milliseconds: 50));
      m.start();
      await until(() => m.error != null);
      expect(m.running, isFalse);
      m.dispose();
    });
  });
}
