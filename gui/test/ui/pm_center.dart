// A center service for a whole MainState, with a `context` document in memory: who runs each project (项目经理) and who
// looks after 自由区 (畅想家). The hub's side (`ctx_pm_read`) is answered from the same document.
import 'package:rapp/hub_client.dart';
import 'package:rapp/state/state_link.dart';
import 'package:rapp/state/state_sync.dart';
import 'package:rapp/ui/main_state.dart';

import '../fakes.dart';

class PmLink extends StateLink {
  PmLink() : super(Uri.parse('http://127.0.0.1:1'));

  Map<String, Object?> doc = {'v': 1, 'projects': <String, Object?>{}};

  @override
  Future<(int, Object?)> call(String method, String path, {Map<String, String>? query, Object? body}) async =>
      method == 'GET' && path == '/prefs/v1/context' ? (200, {'at': 1, 'data': doc}) : (404, null);

  @override
  Future<Map<String, Object?>> devicesAll() async => {
    'devices': {'m1': <String, Object?>{}, 'm2': <String, Object?>{}},
  };
}

class PmSync extends FakeStateSync {
  PmSync(super.localDir) {
    status = StateStatus.connected;
  }
  final pmLink = PmLink();

  @override
  StateLink? get link => pmLink;
}

/// Makes the hub behind [t] read [PmLink.doc] as the real one does; its other answers stay.
void answerPms(FakeTransport t) {
  final before = t.onSend;
  t.onSend = (m) {
    if (m['cmd'] != 'ctx_pm_read') return before?.call(m);
    final doc = m['data'] as Map;
    t.emit({
      'event': 'ctx_pm_read',
      'req': m['req'],
      'pms': {
        for (final e in ((doc['projects'] as Map?) ?? const {}).entries)
          if ((e.value as Map)['pm'] case final pm?) e.key: pm,
      },
      'gardener': ?(doc['free'] as Map?)?['gardener'],
    });
  };
}

/// Puts a Host called [name] on duty on [device].
void hostOnDuty(MainState s, String device, String name) {
  s.hub!.components[device] = [
    {
      'id': 'host',
      'name': 'Host',
      'on': true,
      'supported': true,
      'status': 'ok',
      'rev': 1,
      'config': {'name': name},
    },
  ];
  s.hub!.termLists[device] = TermList(
    device,
    terms: [const TermRow('term:pty:host', 'host', 'claude', null, 1, 0, 1, false, false, hostAgent: true)],
    hosts: [TermHost(null, launchers: const ['Terminal'])],
  );
}
