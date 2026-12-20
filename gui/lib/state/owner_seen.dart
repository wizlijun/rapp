// 东家动静（Host 职责与迷宫设计稿 §8）：app 在前台、有人看着会话时，把「东家这一分钟在」写进中心服务的 `owner-seen` 文档，
// 各台的 Host 读最新的那条判断东家睡没睡。只记时间，不记做了什么；60 秒内最多写一次。
//
// 文档：`{"v":1,"by":{"<who>": <unix ms>, …}}`。`<who>`：电脑是设备号，手机是 `app-` + app 指纹前 12 位。
// 合并规则和服务端 rust/service/src/host/maze/seen.rs 的 merge_seen 一样。
import 'dart:async';

import 'package:flutter/foundation.dart';

import 'state_link.dart';

const ownerSeenDoc = 'owner-seen';
const ownerSeenKeepMs = 30 * 24 * 3600 * 1000;
const ownerSeenEvery = Duration(seconds: 60);

/// [data] with [who] seen at [atMs] (the later one kept), entries older than 30 days before [nowMs] gone; anything
/// that is not such a document starts empty.
Map<String, dynamic> mergeSeen(Object? data, String who, int atMs, int nowMs) {
  final doc = <String, dynamic>{};
  final by = <String, dynamic>{};
  if (data is Map && data['by'] is Map) {
    data.forEach((k, v) {
      if (k is String && k != 'by') doc[k] = v;
    });
    final floor = nowMs - ownerSeenKeepMs;
    (data['by'] as Map).forEach((k, v) {
      if (k is String && v is int && v >= floor) by[k] = v;
    });
  }
  final had = by[who];
  by[who] = had is int && had > atMs ? had : atMs;
  doc['v'] = 1;
  doc['by'] = by;
  return doc;
}

class OwnerSeenReporter {
  OwnerSeenReporter({required this.link, required this.who, bool Function()? present, DateTime Function()? clock})
      : present = present ?? _always,
        clock = clock ?? DateTime.now;

  static bool _always() => true;

  /// Whether somebody is at this device now (the app in front, not locked, the computer not away); nothing is
  /// written while not.
  final bool Function() present;

  /// The center service now; null when there is none.
  final StateLink? Function() link;

  /// Who this app is (device id, or `app-` + fingerprint); null while not known.
  final String? Function() who;
  final DateTime Function() clock;

  /// The owner is around: written at most once in [ownerSeenEvery].
  void touch() {
    if (_disposed || !present()) return;
    final now = clock();
    final last = _last;
    if (last != null && now.difference(last) < ownerSeenEvery) return;
    final l = link(), w = who();
    if (l == null || w == null || w.isEmpty) return;
    _last = now;
    final f = _write(l, w, now.millisecondsSinceEpoch).catchError((Object _) {});
    _running = f;
    unawaited(f);
  }

  DateTime? _last;
  Future<void>? _running;
  bool _disposed = false;

  /// Read, merge, write; a 409 merges into the copy that came back and writes once more.
  Future<void> _write(StateLink l, String w, int nowMs) async {
    final (status, body) = await l.call('GET', '/prefs/v1/$ownerSeenDoc');
    if (status != 200 || body is! Map || body['at'] is! int) return;
    var base = body['at'] as int;
    Object? data = body['data'];
    for (var i = 0; i < 2; i++) {
      final next = mergeSeen(data, w, nowMs, nowMs);
      final stale = await l.putPref(ownerSeenDoc, at: nowMs > base ? nowMs : base + 1, base: base, data: next);
      if (stale == null) return;
      base = stale.at;
      data = stale.data;
    }
  }

  /// The write in flight, if any (tests wait on it).
  @visibleForTesting
  Future<void> settled() async {
    await _running;
  }

  void dispose() {
    _disposed = true;
  }
}
