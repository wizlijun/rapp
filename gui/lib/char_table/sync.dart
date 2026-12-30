// Pictures from the computer that shows the round table to the phone (iOS spec §8.2): ask every online computer for its
// export's index (`chat` act `rt_index`, at most [CharTableSync.ask] each), take the newest `made_at`, fetch the files not
// here yet in chunks (`rt_file`), check each by its size and sha256, and only when all are here put the new index in use.
//
// The backdrop (the index's `theme`) is taken apart from the rest. A computer writes it only when it can see a whole set
// of table pictures (rapp-roundtable `crates/pack/src/export.rs` `build`: `theme` is `{"files": {"table-bg.png": …,
// "table-fg.png": …}}`, else the last export's, else null); a public build with no theme installed has none, and being
// the newest it would leave the phone a table with no table. So the packs come from the newest export, the backdrop from
// the newest export that has one ([rtHasBackdrop]); when no online computer has one, the backdrop in use stays.
import 'dart:async';
import 'dart:convert';
import 'dart:math';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';

import '../hub_client.dart';
import 'cache.dart';

/// The most one `rt_file` gives at once (the service's own limit).
const rtChunk = 262144;

/// The largest picture a pack may hold, as on the computer.
const rtStillMax = 4 << 20;

/// The largest model (`.p2lrt`), as on the computer; also the bound for the table's two pictures.
const rtModelMax = 8 << 20;

/// The two table pictures a backdrop is made of; only both together count (rapp-roundtable `export.rs` `THEME_FILES`,
/// `theme.rs` `NEEDED`: never one picture from here and one from there).
const rtBackdropFiles = ['table-bg.png', 'table-fg.png'];

/// Whether [index]'s `theme` holds a whole backdrop.
bool rtHasBackdrop(Map<String, Object?> index) {
  final theme = index['theme'];
  final files = theme is Map ? theme['files'] : null;
  return files is Map && rtBackdropFiles.every(files.containsKey);
}

/// A computer's `rt_index` or `rt_file` that did not go through: [error] is its word (`none`: no export there).
class RtExportException implements Exception {
  RtExportException(this.error);
  final String error;

  @override
  String toString() => 'RtExportException($error)';
}

/// The two read-only `chat` acts of a computer's service.
abstract class RtExportApi {
  /// [device]'s `index.json`; throws when it has none or cannot be asked.
  Future<Map<String, dynamic>> index(String device);

  /// [len] bytes of [name] (`<sha256>.<ext>`) from byte [from], and the file's whole [size].
  Future<({Uint8List data, int size})> chunk(String device, String name, int from, int len);
}

/// By the hub's `chat` device request.
class HubRtExport implements RtExportApi {
  HubRtExport(this.hub);
  final HubClient hub;

  @override
  Future<Map<String, dynamic>> index(String device) async {
    final m = await hub.chat(device, 'rt_index', const {});
    if (m['ok'] == false) throw RtExportException('${m['error'] ?? 'unknown'}');
    final index = m['index'];
    if (index is! Map) throw RtExportException('bad index');
    return index.cast<String, dynamic>();
  }

  @override
  Future<({Uint8List data, int size})> chunk(String device, String name, int from, int len) async {
    final m = await hub.chat(device, 'rt_file', {'name': name, 'from': from, 'len': len});
    if (m['ok'] == false) throw RtExportException('${m['error'] ?? 'unknown'}');
    final data = m['data'], size = m['size'];
    if (data is! String || size is! int) throw RtExportException('bad file');
    return (data: base64Decode(data), size: size);
  }
}

enum SyncResult {
  /// No online computer has an export; nothing written.
  none,

  /// The newest export is the one in use.
  same,

  /// A newer export is in use now.
  updated,

  /// A newer export is there but could not be fetched whole; the old one stays.
  failed,
}

class CharTableSync {
  CharTableSync({required this.api, required this.cache, required this.online, this.ask = const Duration(seconds: 3)});
  final RtExportApi api;
  final CharTableCache cache;

  /// The computers online now, as the hub lists them.
  final List<String> Function() online;

  /// How long a computer has to give its index.
  final Duration ask;

  String? _from;
  Future<SyncResult>? _busy;

  /// The computer the export in use came from; it wins a tie next time.
  String? get from => _from;

  /// The computer the backdrop in use came from; null: none. Not kept over a restart.
  String? get themeFrom => _themeFrom;
  String? _themeFrom;

  /// One round; a round asked for while one runs is that round.
  Future<SyncResult> once() => _busy ??= _once().whenComplete(() => _busy = null);

  Future<SyncResult> _once() async {
    // After a restart: the computer the cached export came from, so it is named and wins a tie again.
    _from ??= await cache.from();
    final devices = {...online()}.toList();
    if (devices.isEmpty) return SyncResult.none;
    final answers = await Future.wait(devices.map(_index));
    ({String device, Map<String, Object?> index, DateTime at})? best, backdrop;
    for (final a in answers) {
      if (a == null) continue;
      if (_newer(a, best)) best = a;
      if (rtHasBackdrop(a.index) && _newer(a, backdrop)) backdrop = a;
    }
    if (best == null) return SyncResult.none;
    // The newest export, its backdrop the newest there is (its own when it has one). None online has one: the one in use
    // stays while its files are all here (森·太一 12-31: a Mac offline for a while must not take the table away).
    final old = await cache.index();
    var themeFrom = backdrop?.device;
    var index = backdrop == null || backdrop == best ? best.index : {...best.index, 'theme': backdrop.index['theme']};
    if (backdrop == null && old != null && rtHasBackdrop(old) && await _allHere(old)) {
      themeFrom = _themeFrom;
      index = {...best.index, 'theme': old['theme']};
    }
    if (old != null && jsonEncode(old) == jsonEncode(index)) {
      _from = best.device;
      _themeFrom = themeFrom;
      return SyncResult.same;
    }
    try {
      final files = rtFiles(index);
      for (final f in files) {
        if (f.bytes > (f.theme || f.ext == 'p2lrt' ? rtModelMax : rtStillMax)) return SyncResult.failed;
      }
      final seen = <String>{};
      for (final f in files) {
        if (!seen.add(f.name) || await cache.has(f.name)) continue;
        // A kept backdrop is all here already ([_allHere]), so a theme file asked for has its computer.
        final device = f.theme ? themeFrom! : best.device;
        final data = await _fetch(device, f) ?? await _fetch(device, f);
        if (data == null) return SyncResult.failed;
        await cache.put(f.name, data);
      }
      await cache.commit(index, from: best.device, at: DateTime.now());
      await cache.prune();
    } catch (_) {
      return SyncResult.failed;
    }
    _from = best.device;
    _themeFrom = themeFrom;
    return SyncResult.updated;
  }

  /// Whether every table picture [index] names is in the cache.
  Future<bool> _allHere(Map<String, Object?> index) async {
    try {
      for (final f in rtFiles({'theme': index['theme']})) {
        if (!await cache.has(f.name)) return false;
      }
      return true;
    } catch (_) {
      return false;
    }
  }

  /// Whether [a] beats [than]: made later, or as late and from the computer the export in use came from.
  bool _newer(({String device, Map<String, Object?> index, DateTime at}) a,
      ({String device, Map<String, Object?> index, DateTime at})? than) {
    if (than == null) return true;
    final c = a.at.compareTo(than.at);
    return c > 0 || (c == 0 && a.device == _from);
  }

  /// [device]'s index and when it was made; null: none, silent, or not one this phone reads.
  Future<({String device, Map<String, Object?> index, DateTime at})?> _index(String device) async {
    try {
      final index = await api.index(device).timeout(ask);
      final at = index['v'] == 1 ? DateTime.tryParse('${index['made_at']}') : null;
      return at == null ? null : (device: device, index: index.cast<String, Object?>(), at: at);
    } catch (_) {
      return null;
    }
  }

  /// [f] from [device], whole and checked; null when it came short, of another size or with another sha256.
  Future<Uint8List?> _fetch(String device, RtFile f) async {
    try {
      final out = BytesBuilder(copy: false);
      while (out.length < f.bytes) {
        final len = min(rtChunk, f.bytes - out.length);
        final c = await api.chunk(device, f.name, out.length, len);
        if (c.size != f.bytes || c.data.isEmpty || c.data.length > len) return null;
        out.add(c.data);
      }
      final data = out.takeBytes();
      return sha256.convert(data).toString() == f.sha256 ? data : null;
    } catch (_) {
      return null;
    }
  }
}
