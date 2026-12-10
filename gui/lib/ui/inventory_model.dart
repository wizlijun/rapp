// 盘点 (session history part 3, spec §9): the tiers sessions are listed in, and the words for how long and for a
// record's lines. Pure functions only.
import '../hub_client.dart' show HubException, TermEnded;

/// The tiers of 盘点, in the order they are listed (S7).
enum Tier { waiting, fault, done, working, idle }

String tierLabel(Tier t) => switch (t) {
      Tier.waiting => '等你',
      Tier.fault => '出错',
      Tier.done => '做完',
      Tier.working => '在干活',
      Tier.idle => '空闲',
    };

/// A program state's tier: `blocked` waits for you, `error` is a fault, `done` and `working` are themselves; any
/// other (`idle`, none, a GUI app) is idle.
Tier tierOf(String? state) => switch (state) {
      'blocked' => Tier.waiting,
      'error' => Tier.fault,
      'done' => Tier.done,
      'working' => Tier.working,
      _ => Tier.idle,
    };

/// [items] by tier, in [Tier]'s order, without the empty ones; within a tier the latest started first, the same
/// started in the order they came.
List<({Tier tier, List<T> items})> byTier<T>(List<T> items,
    {required String? Function(T) stateOf, required int Function(T) startedOf}) {
  final tiers = <Tier, List<(int, T)>>{};
  for (final (i, x) in items.indexed) {
    (tiers[tierOf(stateOf(x))] ??= []).add((i, x));
  }
  final out = <({Tier tier, List<T> items})>[];
  for (final t in Tier.values) {
    final xs = tiers[t];
    if (xs == null) continue;
    // Dart's sort is not stable: the first index breaks a tie.
    xs.sort((a, b) {
      final c = startedOf(b.$2).compareTo(startedOf(a.$2));
      return c != 0 ? c : a.$1.compareTo(b.$1);
    });
    out.add((tier: t, items: [for (final (_, x) in xs) x]));
  }
  return out;
}

/// How long [seconds] is, rounded down: 「不到 1 分钟」, 「N 分钟」, 「N 小时」, 「N 天」.
String spanWords(int seconds) {
  if (seconds < 60) return '不到 1 分钟';
  if (seconds < 3600) return '${seconds ~/ 60} 分钟';
  if (seconds < 86400) return '${seconds ~/ 3600} 小时';
  return '${seconds ~/ 86400} 天';
}

/// 「开了 10 分钟」 for a session opened at [started] (Unix seconds, [spanWords] since); '' when that is not known.
String openForWords(int now, int started) => started <= 0 ? '' : '开了 ${spanWords(now - started)}';

/// How a text terminal ended: 收起, 结束, 退出, else 断开.
String howWord(String? how) => switch (how) {
      'parked' => '收起',
      'ended' => '结束',
      'exited' => '退出',
      _ => '断开',
    };

/// 「3 小时前收起」 for ended terminal [r]: [spanWords] since it ended, then [howWord]; only the latter when its end
/// time is not known.
String endedWords(int now, TermEnded r) => r.at <= 0 ? howWord(r.how) : '${spanWords(now - r.at)}前${howWord(r.how)}';

/// A request's failure in the device's or the hub's own words.
String failureWords(Object e) => switch (e) {
      HubException(:final message) => message,
      StateError(:final message) => message,
      _ => '$e',
    };

/// A record's timeline [line] in words: [head] is its local time (`MM-dd HH:mm:ss`, none when the line has no time)
/// and what happened; a `stop` has the screen's text as [body]. Null for a line not shown.
({String head, String? body})? recordLine(Map<String, dynamic> line) {
  String? str(String k) => line[k] is String ? line[k] as String : null;
  final what = switch (str('t')) {
    'open' => '打开',
    'resume' => str('convo') == 'latest' ? '接回（最近一次对话）' : '接回',
    'in' => switch (str('src')) {
        'text' => '说：${str('text') ?? ''}${line['cut'] == true ? '…' : ''}',
        'cmd' => (str('text') ?? '').isEmpty ? '有一条命令没记' : '命令：${str('text')}',
        'keys' => '有键盘输入',
        _ => null,
      },
    'prog' => '程序：${str('prog') ?? ''}',
    'stop' => '停下：${tierLabel(tierOf(str('state')))}',
    'end' => howWord(str('how')),
    'lost' => '丢了 ${line['n'] is num ? (line['n'] as num).toInt() : 0} 条',
    'full' => '记录满了，之后只记接回和结束',
    _ => null,
  };
  if (what == null) return null;
  final at = line['at'] is num ? (line['at'] as num).toInt() : 0;
  return (head: at <= 0 ? what : '${_stamp(at)} $what', body: str('t') == 'stop' ? str('text') ?? '' : null);
}

String _stamp(int at) {
  final t = DateTime.fromMillisecondsSinceEpoch(at * 1000);
  String two(int n) => n.toString().padLeft(2, '0');
  return '${two(t.month)}-${two(t.day)} ${two(t.hour)}:${two(t.minute)}:${two(t.second)}';
}
