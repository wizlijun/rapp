// How a device's Host is now (Host card spec §2): decided in one place, read by the device menu, the card and the
// phone home.
import 'ai_usage_model.dart';
import 'components_model.dart';
import 'hub_client.dart' show TermRow;

/// none: never set up here; off: set up but off (下岗); starting: on, its terminal not yet there; failed: on, and the
/// component says it did not come up; on: its terminal is there.
enum HostKind { none, off, starting, failed, on }

class HostPresence {
  const HostPresence(this.kind, this.name, {this.model, this.termId, this.reason, this.named = true});
  final HostKind kind;
  final String name;

  /// Whether [name] is the Host's own (profile or config); false when it is only the stand-in 「Host」, so the card
  /// title shows the device's name instead.
  final bool named;
  final String? model, termId, reason;
}

/// Null: show nothing for this device (unsupported, offline, list or answer not here yet).
HostPresence? decideHostPresence({
  required ComponentItem? host,
  required bool online,
  required bool? hasConfig,
  required bool oldService,
  required String? configuredDir,
  required TermRow? hostRow,
  String? profileName,
  String? model,
}) {
  if (!online || host == null || !host.supported || host.status == 'unsupported') return null;
  final configName = host.config?['name'];
  final own = [
    profileName,
    if (configName is String) configName,
  ].firstWhere((s) => s != null && s.isNotEmpty, orElse: () => null);
  final name = own ?? 'Host';
  final named = own != null;
  if (!host.on) {
    final bool? has = oldService ? configuredDir != null : hasConfig;
    if (has == null) return null;
    return HostPresence(has ? HostKind.off : HostKind.none, name, named: named);
  }
  if (hostRow != null) return HostPresence(HostKind.on, name, model: model, termId: hostRow.id, named: named);
  if (host.status == 'error' || host.status == 'degraded') {
    return HostPresence(HostKind.failed, name, reason: host.reason, named: named);
  }
  return HostPresence(HostKind.starting, name, named: named);
}

final _dateTail = RegExp(r'-\d{8}$');

/// 'claude-opus-5-5' to 'Opus 5.5', 'claude-opus-5' to 'Opus 5', 'gpt-5.2-codex' to 'GPT-5.2', 'gemini-3-pro-preview'
/// to 'Gemini 3 Pro Preview'; what it does not know it gives back as it is; null for an empty id.
String? shortModelName(String id) {
  if (id.isEmpty) return null;
  final s = id.replaceFirst(_dateTail, '');
  final c = RegExp(r'^claude-(opus|sonnet|haiku|fable)-(\d+)(?:-(\d+))?$').firstMatch(s);
  if (c != null) return '${_capital(c[1]!)} ${c[2]}${c[3] == null ? '' : '.${c[3]}'}';
  final g = RegExp(r'^gpt-(\d+(?:\.\d+)?)(?:-.*)?$').firstMatch(s);
  if (g != null) return 'GPT-${g[1]}';
  final m = RegExp(r'^gemini-(\d+(?:\.\d+)?)((?:-[a-z]+)+)$').firstMatch(s);
  if (m != null) return 'Gemini ${m[1]} ${m[2]!.substring(1).split('-').map(_capital).join(' ')}';
  return s;
}

String _capital(String w) => '${w[0].toUpperCase()}${w.substring(1)}';

/// The model the Host is on now: the latest task's in terminal [termId] (a switch inside a session shows at once); from
/// a service that does not say it, the one most of that task's tokens went through. Null when there are none.
/// (The snapshot carries no task list; callers pass the tasks they have.)
String? hostModelOf(Iterable<AiTask> tasks, String termId) {
  AiTask? latest;
  for (final t in tasks) {
    if (t.term != termId || t.byModel.isEmpty) continue;
    if (latest == null || t.last >= latest.last) latest = t;
  }
  if (latest == null) return null;
  final now = latest.model;
  if (now != null && now.isNotEmpty) return shortModelName(now);
  final by = <String, int>{};
  for (final u in latest.byModel) {
    by[u.model] = (by[u.model] ?? 0) + u.tokens.main + u.tokens.cacheRead;
  }
  final top = by.entries.reduce((a, b) => b.value > a.value ? b : a);
  return shortModelName(top.key);
}
