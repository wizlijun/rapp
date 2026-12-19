// The demo's hub: speaks rapp-hub's JSON lines for two sample devices, and the terminal worker's lines on a loopback
// port per open session, so the app runs the same code as with a real computer. Nothing leaves this device.
import 'dart:async';
import 'dart:convert';
import 'dart:io';

import '../hub_client.dart';
import '../l10n/root/root_now.dart';
import 'demo_term.dart';

/// The number in a demo terminal's name (`终端 n`), for the next free one.
final _demoTermNumbers = Expando<int>();

String get demoRefusal => rootNow.demoHubRefusal;

class DemoDevice {
  DemoDevice(this.id, this.name, this.os, this.headroom, this.terms);
  final String id, name, os;
  final int headroom;
  final List<DemoTerm> terms;
}

class _Link {
  _Link(this.term, this.server);
  final DemoTerm term;
  final ServerSocket server;
  Socket? socket;
  int cols = 48, rows = 24, rev = 0; // narrow, so a phone shows it in large type
  bool viewed = false;

  void send(Map<String, Object?> m) {
    try {
      socket?.write(encodeLine(m));
    } catch (_) {}
  }

  void draw() {
    if (viewed) send(term.screen(++rev, cols, rows));
  }

  void end() {
    unawaited(server.close());
    socket?.destroy();
  }
}

class DemoHub implements HubTransport {
  DemoHub({Duration every = const Duration(seconds: 3)}) {
    final now = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    final w = rootNow;
    devices = [
      DemoDevice('900000001', w.demoHubStudioMac, 'macos', 64,
          [DemoDeploy(w.demoHubTermDeploy, since: now - 120), DemoTests(w.demoHubTermTests, since: now - 40)]),
      DemoDevice('900000002', w.demoHubHomeComputer, 'linux', 88, [DemoShell(w.demoHubTermNotes, since: now - 600)]),
    ];
    _ticker = Timer.periodic(every, (_) => tick());
  }

  late final List<DemoDevice> devices;
  late final Timer _ticker;
  final _out = StreamController<String>();
  final _links = <int, _Link>{};
  var _nextSid = 1;
  bool _closed = false;

  @override
  Stream<String> get lines => _out.stream;

  void _emit(Map<String, Object?> m) {
    if (!_closed) _out.add(jsonEncode(m));
  }

  DemoDevice? _device(Object? id) => devices.where((d) => d.id == id).firstOrNull;
  DemoTerm? _term(Object? device, Object? app) => _device(device)?.terms.where((t) => t.id == app).firstOrNull;

  Map<String, Object?> _terms(DemoDevice d) => {
        'event': 'terms', 'id': d.id, 'path': 'lan',
        'terms': [for (final t in d.terms) t.row()],
        'hosts': [
          {
            'host': null,
            'launchers': ['Terminal'],
            'shells': [{'name': 'zsh', 'path': '/bin/zsh', 'default': true}],
          },
        ],
      };

  Map<String, Object?> _load(DemoDevice d) => {
        'event': 'load', 'id': d.id, 'at': DateTime.now().millisecondsSinceEpoch ~/ 1000,
        'headroom': d.headroom, 'tightest': 'cpu', 'term': true,
        'items': {'cpu': {'busy': 100 - d.headroom}}, 'disks': const [], 'warnings': const [], 'history': const [],
      };

  void tick() {
    for (final d in devices) {
      _emit(_load(d)); // a load that stops coming is taken for old
      for (final t in d.terms) {
        if (t.tick()) _changed(d, t);
      }
    }
  }

  void _changed(DemoDevice d, DemoTerm t) {
    t.since = DateTime.now().millisecondsSinceEpoch ~/ 1000;
    for (final l in _links.values) {
      if (identical(l.term, t)) l.draw();
    }
    _emit(_terms(d));
  }

  @override
  void send(String line) {
    final m = decodeLine(line);
    if (m == null || _closed) return;
    final req = m['req'];
    void reply(Map<String, Object?> r) => _emit({...r, 'req': ?req});
    void refuse([String? why]) {
      if (req != null) reply({'event': 'error', 'error': why ?? demoRefusal});
    }

    final d = _device(m['id']);
    switch (m['cmd']) {
      case 'hosts':
        reply({
          'event': 'hosts',
          'hosts': [for (final d in devices) {'id': d.id, 'name': d.name, 'os': d.os}],
        });
        for (final d in devices) {
          _emit({'event': 'presence', 'id': d.id, 'online': true});
          _emit({'event': 'path', 'id': d.id, 'path': 'lan'});
          _emit(_terms(d));
          _emit(_load(d));
        }
      case 'apps' when d != null:
        // No desktop and no app windows: their picture comes from a real computer.
        reply({
          'event': 'apps', 'id': d.id, 'path': 'lan', 'apps': const [], 'os': d.os,
          'capabilities': {'graphical': false, 'applications': false},
        });
      case 'terms' when d != null:
        reply(_terms(d));
      case 'load' when d != null:
        reply(_load(d));
      case 'open_term' when d != null:
        // The first number no demo terminal has (i18n spec §1.4 D7: by the number, not by the name's words).
        final used = {for (final t in d.terms) _demoTermNumbers[t]};
        var n = 1;
        while (used.contains(n)) {
          n++;
        }
        final t = DemoShell(rootNow.demoHubTermNumbered(n), since: DateTime.now().millisecondsSinceEpoch ~/ 1000);
        _demoTermNumbers[t] = n;
        d.terms.add(t);
        reply({'event': 'term_created', 'term': t.id});
        _emit(_terms(d));
      case 'end_term' when _term(m['id'], m['term']) != null:
        final t = _term(m['id'], m['term'])!;
        d!.terms.remove(t);
        for (final l in _links.values) {
          if (identical(l.term, t)) l.send({'t': 'error', 'error': 'session ended'});
        }
        reply({'event': 'term_ended'});
        _emit(_terms(d));
      case 'res_ls':
        // As from an older device: nothing to open, and it is not asked again.
        reply({'event': 'res_ls', 'unsupported': true});
      case 'access':
        reply({'event': 'access', 'relay': null, 'has_key': false, 'name': ''});
      case 'open':
        final t = _term(m['id'], m['app']);
        if (t == null) {
          refuse();
        } else {
          unawaited(_open(d!, t, reply));
        }
      case 'close':
        final sid = m['sid'];
        _links.remove(sid)?.end();
        _emit({'event': 'closed', 'sid': sid});
      case 'reply_term':
        final t = _term(m['id'], m['term']);
        if (t == null) {
          refuse();
        } else if (m['seq'] is int && m['seq'] != t.seq) {
          refuse('changed');
        } else {
          if (m['text'] case final String s) t.type(s);
          for (final k in (m['keys'] as List? ?? const [])) {
            '$k'.length == 1 ? t.type('$k') : t.key('$k');
          }
          if (m['enter'] == true) t.key('Enter');
          reply({'event': 'term_replied'});
          _changed(d!, t);
        }
      default:
        refuse();
    }
  }

  /// A loopback port for one session, taken by the one connection that comes with the token.
  Future<void> _open(DemoDevice d, DemoTerm t, void Function(Map<String, Object?>) reply) async {
    final ServerSocket server;
    try {
      server = await ServerSocket.bind(InternetAddress.loopbackIPv4, 0);
    } catch (e) {
      reply({'event': 'error', 'error': '$e'});
      return;
    }
    if (_closed) {
      await server.close();
      return;
    }
    final sid = _nextSid++;
    final token = 'demo-$sid';
    final link = _links[sid] = _Link(t, server);
    server.listen((s) {
      if (link.socket != null) {
        s.destroy();
        return;
      }
      link.socket = s;
      unawaited(s.done.then<void>((_) {}, onError: (Object _) {}));
      var known = false;
      s.cast<List<int>>().transform(utf8.decoder).transform(const LineSplitter()).listen((l) {
        if (known) {
          _onLine(d, link, l);
        } else if (l == token) {
          known = true;
          link.send({'t': 'hello', 'v': 3, 'backend': 'pty'});
          _panes(link);
        } else {
          s.destroy();
        }
      }, onError: (Object _) {}, cancelOnError: true);
    }, onError: (Object _) {});
    reply({
      'event': 'opened', 'sid': sid, 'id': d.id, 'app': t.id, 'path': 'lan', 'port': server.port, 'token': token,
    });
  }

  void _panes(_Link l) => l.send({
        't': 'panes',
        'panes': [
          {
            'id': '%1', 'win': '@1', 'window': l.term.name, 'title': l.term.name, 'command': l.term.command,
            'cols': l.cols, 'rows': l.rows, 'dead': false, 'active': true,
          },
        ],
      });

  void _onLine(DemoDevice d, _Link l, String line) {
    final m = decodeLine(line);
    if (m == null) return;
    switch (m['t']) {
      case 'view':
        final cols = m['cols'], rows = m['rows'];
        if (m['fit'] == true && cols is int && rows is int && cols >= 20 && rows >= 5) {
          l.cols = cols;
          l.rows = rows;
          _panes(l);
        }
        l.viewed = true;
        l.draw();
      case 'keys':
        for (final k in (m['keys'] as List? ?? const [])) {
          l.term.key('$k');
        }
        _changed(d, l.term);
      case 'type':
        l.term.type('${m['text'] ?? ''}');
        _changed(d, l.term);
      case 'text':
        l.term.type('${m['data'] ?? ''}');
        if (m['enter'] == true) l.term.key('Enter');
        if (m['more'] != true) l.send({'t': 'pasted', 'ok': true});
        _changed(d, l.term);
    }
  }

  @override
  Future<void> close() async {
    if (_closed) return;
    _closed = true;
    _ticker.cancel();
    for (final l in _links.values) {
      l.end();
    }
    _links.clear();
    unawaited(_out.close());
  }
}
