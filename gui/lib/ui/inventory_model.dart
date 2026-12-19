// 盘点 (session history part 3, spec §9): the tiers sessions are listed in, and the words for how long and for a
// record's lines. Pure functions only.
import '../hub_client.dart' show HubException, TermEnded;
import '../l10n/language.dart';
import '../l10n/ui_a/ui_a_l10n.dart';

/// This file's words: made outside a widget, so in the language the app showed last.
UiAL10n get _w => lookupUiAL10n(currentLanguage.locale);

/// The tiers of 盘点, in the order they are listed (S7).
enum Tier { waiting, fault, done, working, idle }

String tierLabel(Tier t) {
  final w = _w;
  return switch (t) {
    Tier.waiting => w.inventoryTierWaiting,
    Tier.fault => w.inventoryTierFault,
    Tier.done => w.inventoryTierDone,
    Tier.working => w.inventoryTierWorking,
    Tier.idle => w.inventoryTierIdle,
  };
}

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
  final w = _w;
  if (seconds < 60) return w.inventoryUnderAMinute;
  if (seconds < 3600) return w.inventoryMinutes(seconds ~/ 60);
  if (seconds < 86400) return w.inventoryHours(seconds ~/ 3600);
  return w.inventoryDays(seconds ~/ 86400);
}

/// 「开了 10 分钟」 for a session opened at [started] (Unix seconds, [spanWords] since); '' when that is not known.
String openForWords(int now, int started) => started <= 0 ? '' : _w.inventoryOpenFor(spanWords(now - started));

/// How a text terminal ended: 收起, 结束, 退出, else 断开.
String howWord(String? how) {
  final w = _w;
  return switch (how) {
    'parked' => w.inventoryHowParked,
    'ended' => w.inventoryHowEnded,
    'exited' => w.inventoryHowExited,
    _ => w.inventoryHowDropped,
  };
}

/// 「3 小时前收起」 for ended terminal [r]: [spanWords] since it ended, then [howWord]; only the latter when its end
/// time is not known.
String endedWords(int now, TermEnded r) =>
    r.at <= 0 ? howWord(r.how) : _w.inventoryEndedAgo(spanWords(now - r.at), howWord(r.how));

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
  final w = _w;
  final what = switch (str('t')) {
    'open' => w.inventoryLineOpen,
    'resume' => str('convo') == 'latest' ? w.inventoryLineResumeLatest : w.inventoryLineResume,
    'in' => switch (str('src')) {
        'text' => w.inventoryLineSaid('${str('text') ?? ''}${line['cut'] == true ? '…' : ''}'),
        'cmd' => (str('text') ?? '').isEmpty ? w.inventoryLineCommandNotKept : w.inventoryLineCommand(str('text')!),
        'keys' => w.inventoryLineKeys,
        _ => null,
      },
    'prog' => w.inventoryLineProgram(str('prog') ?? ''),
    'stop' => w.inventoryLineStop(tierLabel(tierOf(str('state')))),
    'end' => howWord(str('how')),
    'lost' => w.inventoryLineLost(line['n'] is num ? (line['n'] as num).toInt() : 0),
    'full' => w.inventoryLineFull,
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
