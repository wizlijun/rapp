// The round table's own data in the center service, as the phone reads it (round-table data spec 2026-12-31 §4): which
// outfit each Host wears ("host-face" has the cards, "host-wear-<card id>" the wardrobes), the recruit and the theme in
// use ("rt-recruit", "rt-theme" and the item's own document). [rtCenterIndex] makes of them the index a computer's export
// has (sync.dart), but that each file says where its pieces are ("scope", "parts"): "hfb-<scope>-<first 16 of the
// sha256>-<k>", read by name only (the service's host/pics.rs writes them).
import 'dart:convert';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';

import '../state/state_link.dart';
import 'cache.dart';
import 'sync.dart' show rtHasBackdrop, rtModelMax, rtStillMax;

/// The center service's documents, read only.
abstract class RtCenter {
  /// Every document but the pieces of pictures: `{<name>: {at, data}, …}`. Throws when it cannot be asked.
  Future<Map<String, Object?>> all();

  /// The data of one document; null when there is none. Throws when it cannot be asked.
  Future<Object?> doc(String name);
}

/// By this app's link to the center service.
class LinkRtCenter implements RtCenter {
  const LinkRtCenter(this.link);
  final StateLink link;

  @override
  Future<Map<String, Object?>> all() => link.prefsAll();

  @override
  Future<Object?> doc(String name) async {
    final (status, body) = await link.call('GET', '/prefs/v1/$name');
    if (status != 200 || body is! Map) throw StateLinkError(status);
    return body['data'];
  }
}

/// The most pieces a file is cut in, as the service has it.
const _partsMax = 100;

const _states = ['idle', 'work', 'report', 'wait'];

final _deviceRe = RegExp(r'^[A-Za-z0-9_-]{1,64}$');

const rtBareRecruit = '@recruit', rtBareTheme = '@theme';

/// Whether [index] (the center service's) says that [what] was taken off.
bool rtBare(Map<String, Object?>? index, Object? what) => (index?['bare'] as List?)?.contains(what) ?? false;

/// The export-like index of what [all] has for the round table: "packs" (one for each Host with something on), "recruit"
/// and "theme" (null: none in use there). Null when it has none of them. One that is not whole as listed is left out.
/// "bare" names what was in use there and was taken off since ([rtBareRecruit], [rtBareTheme], a device): the app's own is
/// shown for it, never what a computer still has. Not there or never chosen is not bare: it may not have moved there yet.
Map<String, Object?>? rtCenterIndex(Map<String, Object?> all) {
  Map<Object?, Object?>? data(String name) {
    final d = all[name];
    return d is Map && d['data'] is Map ? d['data'] as Map : null;
  }

  final packs = <Map<String, Object?>>[];
  final bare = <String>[];
  final cards = data('host-face')?['cards'];
  if (cards is Map) {
    final seen = <String>{};
    for (final id in cards.keys.whereType<String>().toList()..sort()) {
      final card = cards[id];
      if (card is! Map || card['id'] != id || card['status'] == 'retired') continue;
      final device = card['device'];
      if (device is! String || !_deviceRe.hasMatch(device) || !seen.add(device)) continue;
      final wear = data('host-wear-$id');
      final worn = wear?['worn'], outfits = wear?['outfits'];
      final outfit = worn is Map && outfits is Map ? outfits[worn['outfit']] : null;
      if (worn is Map && worn['outfit'] == null) bare.add(device);
      if (outfit is! Map) continue;
      final p = _pack(device, id, outfit['manifest'], outfit['files']);
      if (p != null) packs.add(p);
    }
  }

  /// The item of list [name] in use: its id, its document and its name in the list.
  (String, Map<Object?, Object?>, Object?)? used(String name) {
    final list = data(name);
    final id = list?['use'], items = list?['items'];
    final item = items is Map ? items[id] : null;
    if (id is! String || item is! Map) return null;
    final doc = data('$name-$id');
    return doc != null && doc['id'] == id ? (id, doc, item['name']) : null;
  }

  final recruit = switch (used('rt-recruit')) {
    (final id, final doc, _) => _pack('@default', id, doc['config'], doc['files']),
    null => null,
  };
  final theme = switch (used('rt-theme')) {
    (final id, final doc, final name) => _theme(id, name, doc['config'], doc['files']),
    null => null,
  };
  for (final (name, what) in [('rt-recruit', rtBareRecruit), ('rt-theme', rtBareTheme)]) {
    final list = data(name), log = list?['log'];
    if (list != null && list['use'] == null && log is List && log.any((l) => l is Map && l['what'] == 'use')) bare.add(what);
  }
  if (packs.isEmpty && recruit == null && theme == null && bare.isEmpty) return null;
  return {'v': 1, 'recruit': recruit, 'packs': packs, 'theme': theme, 'bare': bare};
}

/// The files of a list of item [id] as an index has them; null when one is not as it must be.
Map<String, Object?>? _files(String id, Object? files, bool Function(String name) known, int max) {
  if (files is! Map || files.isEmpty || !RegExp(r'^[a-z]{2}-[a-z0-9]{1,16}$').hasMatch(id)) return null;
  final out = <String, Object?>{};
  for (final name in files.keys.whereType<String>().toList()..sort()) {
    final f = files[name];
    if (!known(name) || f is! Map) return null;
    final sha = f['sha256'], size = f['size'], parts = f['parts'];
    if (sha is! String || !RegExp(r'^[0-9a-f]{64}$').hasMatch(sha)) return null;
    if (size is! int || size <= 0 || size > max || parts is! int || parts < 1 || parts > _partsMax) return null;
    out[name] = {'sha256': sha, 'bytes': size, 'scope': id.substring(3), 'parts': parts};
  }
  return out;
}

/// A character (an outfit, the recruit) of item [id] as an export lists a pack; [manifest] is its character.json.
Map<String, Object?>? _pack(String device, String id, Object? manifest, Object? list) {
  if (manifest is! Map) return null;
  final files = _files(id, list, (n) => _states.any((s) => n == '$s.webp' || n == 'tint/$s.webp'), rtStillMax);
  if (files == null || !files.containsKey('idle.webp')) return null;
  final framing = manifest['framing'], outfit = manifest['outfit'];
  double of(String k, double none) => switch (framing is Map ? framing[k] : null) { final num n => n.toDouble(), _ => none };
  return {
    'device': device,
    'ok': true,
    'problems': const <Object?>[],
    'kind': 'stills',
    'name': '${manifest['name'] ?? ''}',
    'color': '${manifest['color'] ?? ''}',
    // Without one, the computer's (rapp-roundtable crates/pack manifest.rs, Framing::default).
    'framing': [of('x', .5), of('y', .32), of('scale', 1)],
    'states': {for (final s in _states) if (files.containsKey('$s.webp')) s: '$s.webp'},
    'tint': {for (final s in _states) if (files.containsKey('tint/$s.webp')) s: 'tint/$s.webp'},
    'light': manifest['light'],
    'version': _version([manifest, files]),
    'model': null,
    'clips': const <String, Object?>{},
    if (outfit is Map) 'outfit': {'level': outfit['level'], 'kind': outfit['kind']},
    'files': files,
  };
}

Map<String, Object?>? _theme(String id, Object? name, Object? config, Object? list) {
  final files = _files(id, list, RegExp(r'^[a-z0-9-]{1,32}\.webp$').hasMatch, rtModelMax);
  if (config is! Map || files == null) return null;
  final theme = {'id': id, 'name': name, 'config': config, 'files': files};
  return rtHasBackdrop({'theme': theme}) ? theme : null;
}

/// A number that changes when [what] does (the page asks for a picture again by it); 48 bits, exact in JavaScript.
int _version(Object? what) => int.parse('${sha256.convert(utf8.encode(jsonEncode(what)))}'.substring(0, 12), radix: 16);

/// [f] put together from its pieces in [center] and checked; null when a piece is not there or not the one.
Future<Uint8List?> rtCenterFile(RtCenter center, RtFile f) async {
  try {
    final out = BytesBuilder(copy: false);
    for (var k = 0; k < f.parts!; k++) {
      final d = await center.doc('hfb-${f.scope}-${f.sha256.substring(0, 16)}-$k');
      final data = d is Map ? d['data'] : null;
      if (data is! String) return null;
      out.add(base64Decode(data));
      if (out.length > f.bytes) return null;
    }
    final bytes = out.takeBytes();
    return bytes.length == f.bytes && sha256.convert(bytes).toString() == f.sha256 ? bytes : null;
  } catch (_) {
    return null;
  }
}

/// [center]'s items, and from the computers' [export] what [center] has not (nor says was taken off). Either may be null.
Map<String, Object?>? rtMerge(Map<String, Object?>? center, Map<String, Object?>? export) {
  if (center == null) return export;
  final rest = rtRest(center, export);
  return {
    ...?rest,
    'v': 1,
    'recruit': center['recruit'] ?? rest?['recruit'],
    'packs': [...center['packs'] as List, ...?rest?['packs'] as List?],
    'theme': center['theme'] ?? rest?['theme'],
  };
}

/// Of [export], what [center] has not: the part of it in use, whose files are asked of the computer.
Map<String, Object?>? rtRest(Map<String, Object?>? center, Map<String, Object?>? export) {
  if (center == null || export == null) return export;
  final has = {for (final p in center['packs'] as List) (p as Map)['device']};
  final packs = export['packs'];
  return {
    ...export,
    'recruit': center['recruit'] == null && !rtBare(center, rtBareRecruit) ? export['recruit'] : null,
    'packs': [
      if (packs is List)
        for (final p in packs) if (p is! Map || !has.contains(p['device']) && !rtBare(center, p['device'])) p,
    ],
    'theme': center['theme'] == null && !rtBare(center, rtBareTheme) ? export['theme'] : null,
  };
}
