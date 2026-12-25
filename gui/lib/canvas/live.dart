/// `live` on a canvas's cards (canvas spec §10.1, plan C Task 4): which card stands for a session that is still open,
/// and what its overview card says. It never comes from the records and never goes to the project data service.
library;

/// What a working card shows of its session: the keys of the page's contract (plan B 「页面和外壳之间的约定」).
class CanvasLive {
  const CanvasLive({
    required this.state,
    this.kind,
    required this.name,
    this.msg,
    required this.word,
    this.app,
    required this.device,
  });

  /// The program's state (`working`, `blocked`, `done`, `error`, `idle`); `idle` when it reports none.
  final String state;

  /// What a blocked program waits for (`permission`, `question`, `auth`).
  final String? kind;

  /// The overview card's title.
  final String name;

  /// The program's last message. Only sent to the page while it waits for you ([state] `blocked`): in any other state
  /// the page shows none (canvas spec §10.1.1 behaviour 5). What a permission box would run is never in it.
  final String? msg;

  /// The overview card's status word (「等确认」「在干活 40%」).
  final String word;

  /// The program (`claude`).
  final String? app;

  /// The device's name as the app shows it.
  final String device;

  /// Only the keys that have a value.
  Map<String, Object?> toJson() => {
        'state': state,
        if (kind case final k? when k.isNotEmpty) 'kind': k,
        'name': name,
        if (msg case final m? when m.isNotEmpty) 'msg': m,
        'word': word,
        if (app case final a? when a.isNotEmpty) 'app': a,
        'device': device,
      };

  @override
  bool operator ==(Object other) =>
      other is CanvasLive &&
      other.state == state &&
      other.kind == kind &&
      other.name == name &&
      other.msg == msg &&
      other.word == word &&
      other.app == app &&
      other.device == device;

  @override
  int get hashCode => Object.hash(state, kind, name, msg, word, app, device);
}

/// The live state of terminal [term] on [device]; null: the card is a past one (ended, unknown, device offline).
typedef LiveOf = CanvasLive? Function(String device, String term);

/// A card's `ref.session` (`<device>/<term>`) split at its first `/`; null when it is no such string.
({String device, String term})? sessionOf(Object? session) {
  if (session is! String) return null;
  final at = session.indexOf('/');
  if (at <= 0 || at == session.length - 1) return null;
  return (device: session.substring(0, at), term: session.substring(at + 1));
}

/// [scene] with `rapp.live` on the cards that stand for an open session: in each frame, of the cards of one session
/// that are shown, the one with the largest `(data.at, node id)`, when [liveOf] gives it one. Every other card loses
/// the `live` it had. [scene] itself is not changed; only `live` differs, never a position or a size.
Map<String, Object?> withLive(Map<String, Object?> scene, LiveOf liveOf) {
  final nodes = scene['nodes'];
  if (nodes is! List) return Map<String, Object?>.of(scene);
  final out = <Object?>[];
  // The newest card per frame and session: its index in [out], its time and id.
  final newest = <(String, String, String), (int, num?, String)>{};
  for (final n in nodes) {
    var node = n;
    final rapp = n is Map ? n['rapp'] : null;
    if (n is Map && rapp is Map && rapp['role'] == 'card') {
      if (rapp.containsKey('live')) node = _withRapp(n, Map<String, Object?>.from(rapp)..remove('live'));
      final frame = rapp['frame'], record = rapp['record'], id = n['id'];
      final ref = rapp['ref'];
      final s = sessionOf(ref is Map ? ref['session'] : null);
      if (s != null && frame is String && record is String && record.isNotEmpty && id is String) {
        final data = rapp['data'];
        final at = data is Map && data['at'] is num ? data['at'] as num : null;
        final key = (frame, s.device, s.term);
        final was = newest[key];
        if (was == null || _later(at, id, was.$2, was.$3)) newest[key] = (out.length, at, id);
      }
    }
    out.add(node);
  }
  for (final e in newest.entries) {
    final live = liveOf(e.key.$2, e.key.$3);
    if (live == null) continue;
    final i = e.value.$1;
    final node = out[i] as Map;
    out[i] = _withRapp(node, {...Map<String, Object?>.from(node['rapp'] as Map), 'live': live.toJson()});
  }
  return {...scene, 'nodes': out};
}

/// Whether `(at, id)` comes after `(at2, id2)`; no time is before every time.
bool _later(num? at, String id, num? at2, String id2) {
  if (at != at2) return at2 == null || (at != null && at > at2);
  return id.compareTo(id2) > 0;
}

Map<String, Object?> _withRapp(Map node, Map<String, Object?> rapp) =>
    {...Map<String, Object?>.from(node), 'rapp': rapp};
