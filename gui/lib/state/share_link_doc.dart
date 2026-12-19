// 分享外链的设置: the Worker address, its key and how long a link lives. A synced document (`share-link`):
// `{"base", "key", "days", "set"}`, kept in `<data>/local/share-link.json` as `{"at", "doc"}`. The key lives
// only here and in what is sent to the center and to requests; never in logs.
import 'dart:convert';
import 'dart:io';

import 'package:flutter/foundation.dart';

import '../data_dir.dart' show writePrivate;
import '../l10n/root/root_now.dart';
import 'doc_sync.dart';

const shareLinkFile = 'share-link.json';

enum ShareExpiry {
  never(0),
  d7(7),
  d30(30),
  d90(90);

  const ShareExpiry(this.days);
  final int days;

  /// What the choice reads: 「永久」, 「7 天」….
  String get label => this == never ? rootNow.shareLinkDocNever : rootNow.shareLinkDocDays(days);

  /// Unknown days: [d30].
  static ShareExpiry of(Object? days) {
    for (final e in values) {
      if (e.days == days) return e;
    }
    return d30;
  }
}

class ShareLinkDoc extends SyncedDoc with ChangeNotifier {
  ShareLinkDoc({required this.localDir, DateTime Function()? clock}) : _clock = clock ?? DateTime.now {
    _read();
  }

  String? Function() localDir;
  final DateTime Function() _clock;

  String _base = '';
  String _key = '';
  ShareExpiry _expiry = ShareExpiry.d30;
  int _set = 0;
  int _at = 0;

  /// Why the file could not be written (last try), or null.
  Object? saveError;

  @override
  String get name => 'share-link';
  @override
  String get label => rootNow.shareLinkDocLabel;
  @override
  int get at => _at;
  @override
  Object? get data => {'base': _base, 'key': _key, 'days': _expiry.days, 'set': _set};

  String get base => _base;
  String get key => _key;
  ShareExpiry get expiry => _expiry;
  bool get ready => _base.isNotEmpty && _key.isNotEmpty;

  /// What requests carry.
  Map<String, Object> get payload => {'base': _base, 'key': _key, 'days': _expiry.days};

  void _read() {
    _base = _key = '';
    _expiry = ShareExpiry.d30;
    _set = _at = 0;
    final dir = localDir();
    if (dir == null) return;
    try {
      final j = jsonDecode(File('$dir/$shareLinkFile').readAsStringSync());
      if (j is! Map || !readable(j['doc'])) return;
      _take(j['doc'] as Map);
      _at = j['at'] is int ? j['at'] as int : _set;
    } catch (_) {}
  }

  void _take(Map d) {
    _base = d['base'] as String;
    _key = d['key'] as String;
    _expiry = ShareExpiry.of(d['days']);
    _set = d['set'] is int ? d['set'] as int : 0;
  }

  /// After a relocate: read again.
  void reload() {
    _read();
    notifyListeners();
  }

  void set({required String base, required String key, required ShareExpiry expiry}) {
    var b = base.trim();
    while (b.endsWith('/')) {
      b = b.substring(0, b.length - 1);
    }
    _base = b;
    _key = key.trim();
    _expiry = expiry;
    _set = _clock().millisecondsSinceEpoch;
    _at = stamp?.call() ?? _set;
    _write();
    onChange?.call();
    notifyListeners();
  }

  void _write() {
    saveError = null;
    final dir = localDir();
    if (dir == null) return;
    try {
      // 0600: it holds the key.
      writePrivate('$dir/$shareLinkFile', utf8.encode(jsonEncode({'at': _at, 'doc': data})));
    } catch (e) {
      saveError = e;
    }
  }

  @override
  void adopt(int at, Object? data) {
    if (!readable(data)) return;
    _take(data as Map);
    _at = at;
    _write();
    notifyListeners();
  }

  /// The one given later; the same time: theirs, so both sides pick the same.
  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) {
    int setOf(Object? d) => d is Map && d['set'] is int ? d['set'] as int : 0;
    if (!readable(theirs)) return mine;
    if (!readable(mine)) return theirs;
    return setOf(mine) > setOf(theirs) ? mine : theirs;
  }

  @override
  bool readable(Object? data) => data is Map && data['base'] is String && data['key'] is String;
}
