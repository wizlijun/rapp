import 'dart:async';
import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/widgets.dart';

import 'l10n/root/root_now.dart';
import 'name_line.dart';

/// Asks device [deviceId] for its Host's profile (`host_profile`); [avatarTag] is the tag of the picture already held,
/// whose data then does not come again. Throws with the reply's error (`component_off`, `old version`, `offline`…).
typedef HostProfileFetch = Future<Map<String, dynamic>> Function(String deviceId, String? avatarTag);

num? _num(Object? v) => v is num ? v : null;
int? _int(Object? v) => v is num ? v.toInt() : null;
String? _str(Object? v) => v is String ? v : null;

/// A name on one line ([oneLineName]): an old `rapp-host.json` can have a line break in it. Null when there is none.
String? _name(Object? v) => switch (v is String ? oneLineName(v) : '') { '' => null, final n => n };

/// The Host's last version: the [n]th, from [since], with what changed in [note].
class HostVersion {
  const HostVersion({required this.n, required this.since, this.note});
  final int n;
  final String since;
  final String? note;

  static HostVersion? fromJson(Object? v) {
    if (v is! Map) return null;
    final n = _int(v['n']), since = _str(v['since']);
    if (n == null || since == null) return null;
    return HostVersion(n: n, since: since, note: _str(v['note']));
  }
}

/// The numbers of one tense (today, this period, all along). Null is 「—」: nothing counted; 0 is 0.
class HostTense {
  const HostTense({
    this.days,
    this.upPct,
    this.drops,
    this.dropsBack,
    this.workMin,
    this.busyMin,
    this.sentPct,
    this.usd,
    this.partial = false,
    this.feeUsd,
    this.fill,
    this.deviceFill,
  });
  final num? days, upPct, drops, dropsBack, workMin, busyMin, sentPct, usd, feeUsd, fill, deviceFill;

  /// Some of [usd] was estimated.
  final bool partial;

  static HostTense? fromJson(Object? v) => v is! Map
      ? null
      : HostTense(
          days: _num(v['days']),
          upPct: _num(v['up_pct']),
          drops: _num(v['drops']),
          dropsBack: _num(v['drops_back']),
          workMin: _num(v['work_min']),
          busyMin: _num(v['busy_min']),
          sentPct: _num(v['sent_pct']),
          usd: _num(v['usd']),
          partial: v['partial'] == true,
          feeUsd: _num(v['fee_usd']),
          fill: _num(v['fill']),
          deviceFill: _num(v['device_fill']),
        );
}

/// One of the last 14 days.
class HostDay {
  const HostDay({required this.date, this.upPct, this.workMin, this.usd, this.soul});
  final String date;
  final num? upPct, workMin, usd;

  /// What the soul matrix changed that day (「话少 2→4」); null when nothing.
  final String? soul;
}

/// The last soul change: its day and what it changed.
class HostSoulChange {
  const HostSoulChange(this.date, this.words);
  final String date, words;

  static HostSoulChange? fromJson(Object? v) => v is Map && v['date'] is String && v['words'] is String
      ? HostSoulChange(v['date'] as String, v['words'] as String)
      : null;
}

/// A week next to the last soul change: how many days have numbers, hours worked a day, the fill, the asks opened.
class HostSoulWeek {
  const HostSoulWeek({this.days, this.workH, this.fill, this.asks});
  final num? days, workH, fill, asks;

  static HostSoulWeek fromJson(Object? v) => v is Map
      ? HostSoulWeek(days: _num(v['days']), workH: _num(v['work_h']), fill: _num(v['fill']), asks: _num(v['asks']))
      : const HostSoulWeek();
}

/// The 7 days before the last soul change and the 7 after it (soul matrix spec §7); [missing] of those after are to come.
class HostSoulCompare {
  const HostSoulCompare({required this.date, required this.missing, required this.before, required this.after});
  final String date;
  final int missing;
  final HostSoulWeek before, after;

  static HostSoulCompare? fromJson(Object? v) => v is Map && v['date'] is String
      ? HostSoulCompare(
          date: v['date'] as String,
          missing: _int(v['missing']) ?? 0,
          before: HostSoulWeek.fromJson(v['before']),
          after: HostSoulWeek.fromJson(v['after']),
        )
      : null;
}

/// What `rapp host profile --json` prints (spec 2026-12-10-rapp-host-profile-p1 §4.5, §4.6).
class HostProfile {
  const HostProfile({
    required this.name,
    this.named = false,
    this.since,
    this.day,
    this.version,
    this.avatarTag,
    this.avatarProblem,
    this.call,
    this.ledger = false,
    this.at = 0,
    this.today = const HostTense(),
    this.period,
    this.total,
    this.recent = const [],
    this.soulLast,
    this.soulCompare,
  });
  final String name;

  /// The profile has its own name ([name] is otherwise the component's).
  final bool named;

  /// The first day (YYYY-MM-DD) and which day today is; null when not written.
  final String? since;
  final int? day;
  final HostVersion? version;
  final String? avatarTag;

  /// Why the picture could not be read, in words.
  final String? avatarProblem;

  /// How the Host calls its owner (`profile.call`); null when not written.
  final String? call;

  /// There are daily rows.
  final bool ledger;

  /// When the numbers were worked out, Unix seconds.
  final int at;
  final HostTense today;

  /// From the last version on; from the first day on. Null when there is no such day.
  final HostTense? period, total;

  /// Newest first.
  final List<HostDay> recent;

  /// The last soul change, and the weeks around it; null when the soul was never changed.
  final HostSoulChange? soulLast;
  final HostSoulCompare? soulCompare;

  static HostProfile fromJson(Map m) => HostProfile(
        name: _name(m['name']) ?? 'Host',
        named: m['named'] == true,
        since: _str(m['since']),
        day: _int(m['day']),
        version: HostVersion.fromJson(m['version']),
        avatarTag: m['avatar'] is Map ? _str((m['avatar'] as Map)['tag']) : null,
        avatarProblem: _str(m['avatar_problem']),
        call: _str(m['call']),
        ledger: m['ledger'] == true,
        at: _int(m['at']) ?? 0,
        today: HostTense.fromJson(m['today']) ?? const HostTense(),
        period: HostTense.fromJson(m['period']),
        total: HostTense.fromJson(m['total']),
        recent: [
          if (m['recent'] case final List l)
            for (final d in l)
              if (d is Map && d['date'] is String)
                HostDay(
                    date: d['date'] as String,
                    upPct: _num(d['up_pct']),
                    workMin: _num(d['work_min']),
                    usd: _num(d['usd']),
                    soul: _str(d['soul'])),
        ],
        soulLast: HostSoulChange.fromJson(m['soul_last']),
        soulCompare: HostSoulCompare.fromJson(m['soul_compare']),
      );
}

/// The rows of the table, in order (as `rapp host profile` prints them): [hostCell]'s keys, the command's words, not
/// shown by the app as they are.
const hostProfileRows = ['出勤', '掉线', '工时', '忙碌时长', '派出去的', '工作量', '工资', '用满率', '整台设备'];

/// Under 100 dollars one decimal, from 100 whole dollars.
String hostMoney(num x) => x >= 100 ? x.toStringAsFixed(0) : x.toStringAsFixed(1);

String hostHours(num? min) => min == null ? '—' : '${(min / 60).toStringAsFixed(1)}h';

String hostPct(num? p) => p == null ? '—' : '${p.round()}%';

/// Work done in dollars, ≈ as it is priced by list.
String hostUsd(num? x) => x == null ? '—' : '≈\$${hostMoney(x)}';

String _times(num? x) => x == null ? '—' : rootNow.hostProfileTimes(x.toStringAsFixed(1));

/// One cell: what [row] shows for [t]; [today] is the first column.
String hostCell(String row, HostTense t, {required bool today}) => switch (row) {
      '出勤' when today => t.upPct == null ? '—' : rootNow.hostProfileOnDutyPct(hostPct(t.upPct)),
      '出勤' => switch (t.days) {
          final n? => rootNow.hostProfileDaysPct(n, hostPct(t.upPct)),
          null => rootNow.hostProfileNoDaysPct(hostPct(t.upPct)),
        },
      '掉线' => switch (t.drops) {
          null => '—',
          0 => '0',
          final n => rootNow.hostProfileDrops(n, t.dropsBack ?? 0),
        },
      '工时' => hostHours(t.workMin),
      '忙碌时长' => hostHours(t.busyMin),
      '派出去的' => hostPct(t.sentPct),
      '工作量' => hostUsd(t.usd),
      '工资' => t.feeUsd == null ? '—' : '\$${hostMoney(t.feeUsd!)}',
      '用满率' => _times(t.fill),
      _ => _times(t.deviceFill),
    };

/// Why there is no profile, in words.
String hostProfileProblem(Object e) => switch ('$e') {
      'component_off' => rootNow.hostProfileOff,
      'old version' || 'unknown op' || 'unknown cmd' => rootNow.hostProfileOld,
      'offline' => rootNow.hostProfileOffline,
      'no data' => rootNow.hostProfileNoData,
      final s => rootNow.hostProfileFailed(s),
    };

/// The Hosts' profiles by device id, and their pictures by tag. A card asks at most every [every]; the profile page
/// asks each time it opens.
class HostProfiles extends ChangeNotifier {
  HostProfiles(this._fetch, {DateTime Function()? clock}) : _clock = clock ?? DateTime.now;

  static const every = Duration(minutes: 10);

  final HostProfileFetch _fetch;
  final DateTime Function() _clock;
  final _profiles = <String, HostProfile>{};
  final _avatars = <String, ({String tag, Uint8List bytes})>{};
  final _problems = <String, String>{};
  final _asked = <String, DateTime>{};
  final _loading = <String, Future<void>>{};
  bool _disposed = false;

  HostProfile? profileOf(String id) => _profiles[id];

  /// The picture of the profile as it is now; null when it has none.
  Uint8List? avatarOf(String id) {
    final a = _avatars[id];
    return a != null && a.tag == _profiles[id]?.avatarTag ? a.bytes : null;
  }

  /// How some Host already loaded calls its owner; null when none has a call.
  String? get anyCall => _profiles.values.map((p) => p.call).where((c) => c != null && c.isNotEmpty).firstOrNull;

  /// Why the last ask failed, in words; null when it did not.
  String? problemOf(String id) => _problems[id];

  /// A card showed: asks unless it asked within [every]. Never notifies before it is answered, so a build may call it.
  void touch(String id) {
    final at = _asked[id];
    if (at != null && _clock().difference(at) < every) return;
    unawaited(load(id));
  }

  /// Asks now (one ask at a time per device).
  Future<void> load(String id) => _loading[id] ??= _load(id).whenComplete(() {
        _loading.remove(id);
      });

  Future<void> _load(String id) async {
    _asked[id] = _clock();
    // A fetcher may fail before it returns a future: the notify below must still come after the caller's build.
    await Future<void>.value();
    try {
      final m = await _fetch(id, _avatars[id]?.tag);
      final p = HostProfile.fromJson(m);
      _profiles[id] = p;
      _problems.remove(id);
      final tag = p.avatarTag;
      final data = m['avatar'] is Map ? (m['avatar'] as Map)['data'] : null;
      if (tag == null) {
        _avatars.remove(id);
      } else if (data is String) {
        try {
          _avatars[id] = (tag: tag, bytes: base64Decode(data));
        } on FormatException {
          _avatars.remove(id);
        }
      }
    } catch (e) {
      _problems[id] = hostProfileProblem(e);
    }
    if (!_disposed) notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}

/// Hands [HostProfiles] down to the badges and the profile page; they rebuild when it changes.
class HostProfilesScope extends InheritedNotifier<HostProfiles> {
  const HostProfilesScope({super.key, required HostProfiles profiles, required super.child}) : super(notifier: profiles);

  static HostProfiles? maybeOf(BuildContext context) =>
      context.dependOnInheritedWidgetOfExactType<HostProfilesScope>()?.notifier;
}
