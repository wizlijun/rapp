// 你的头像 (owner-face spec 2026-12-29): the owner's picture, drawn in the owner's seat at the round table, here and in the
// round-table window (`rapp chat ls --json` gives it as `owner_avatar`). A synced document (`owner-face`) like 它叫你:
// `{"mime", "data", "set"}` (`data`: the picture in base64, null once cleared; `set`: when the owner set or cleared it,
// ms), kept on this device in `devices/<id>/owner-face.json` as `{"at", "doc"}`, where this device's service reads it.
import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';

import '../l10n/root/root_now.dart';
import 'doc_sync.dart';

const ownerFaceFile = 'owner-face.json';

/// The side of the square the picture is made, in px.
const ownerFaceSide = 256;

/// The most the picture may take (rust/service/src/chat/owner.rs FACE_MAX): it goes out with every `rapp chat ls`.
const ownerFaceMax = 64 * 1024;

/// The sides tried, largest first, until the PNG fits in [ownerFaceMax] (a photo at 256 seldom does).
const ownerFaceSides = [ownerFaceSide, 224, 192, 160, 128, 96];

class OwnerFaceDoc extends SyncedDoc with ChangeNotifier {
  /// [deviceDir] null: no device id yet, nothing written.
  OwnerFaceDoc({required this.deviceDir, DateTime Function()? clock}) : _clock = clock ?? DateTime.now {
    _read();
  }

  String? Function() deviceDir;
  final DateTime Function() _clock;

  Uint8List? _bytes;
  String? _b64;
  int? _tag;
  int _set = 0;
  int _at = 0;

  /// Why the file could not be written (last try), or null.
  Object? saveError;

  @override
  String get name => 'owner-face';
  @override
  String get label => rootNow.ownerFaceSection;
  @override
  int get at => _at;
  @override
  Object? get data => {'mime': _b64 == null ? null : 'image/png', 'data': _b64, 'set': _set};

  /// The picture (a PNG, square); null when none is set.
  Uint8List? get bytes => _bytes;

  /// What the picture is known by: it changes only when the picture does. Null without one.
  String? get tag => _tag?.toRadixString(16);

  void _read() {
    _bytes = _b64 = _tag = null;
    _set = _at = 0;
    final dir = deviceDir();
    if (dir == null) return;
    try {
      final j = jsonDecode(File('$dir/$ownerFaceFile').readAsStringSync());
      if (j is! Map || !readable(j['doc'])) return;
      _take(j['doc'] as Map);
      _at = j['at'] is int ? j['at'] as int : _set;
    } catch (_) {}
  }

  void _take(Map d) {
    final s = d['data'];
    Uint8List? b;
    if (s is String) {
      try {
        b = base64.decode(s);
      } on FormatException {
        b = null;
      }
    }
    _bytes = b == null || b.isEmpty || b.length > ownerFaceMax ? null : b;
    _b64 = _bytes == null ? null : s as String;
    _tag = _b64 == null ? null : _fnv(_b64!);
    _set = d['set'] is int ? d['set'] as int : 0;
  }

  /// After a relocate: read again.
  void reload() {
    _read();
    notifyListeners();
  }

  /// The owner picked [png] (made by [ownerFacePng]); null: cleared.
  void set(Uint8List? png) {
    if (png != null && png.length > ownerFaceMax) throw ArgumentError('over $ownerFaceMax bytes');
    final b64 = png == null ? null : base64.encode(png);
    if (b64 == _b64) return;
    _bytes = png;
    _b64 = b64;
    _tag = b64 == null ? null : _fnv(b64);
    _set = _clock().millisecondsSinceEpoch;
    _at = stamp?.call() ?? _set;
    _write();
    onChange?.call();
    notifyListeners();
  }

  void _write() {
    saveError = null;
    final dir = deviceDir();
    if (dir == null) return;
    try {
      Directory(dir).createSync(recursive: true);
      final tmp = File('$dir/$ownerFaceFile.tmp');
      tmp.writeAsStringSync(jsonEncode({'at': _at, 'doc': data}));
      tmp.renameSync('$dir/$ownerFaceFile');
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

  /// The one set later; the same time: theirs, so both sides pick the same.
  @override
  Object? merge(Object? mine, Object? theirs, {required bool first}) {
    int setOf(Object? d) => d is Map && d['set'] is int ? d['set'] as int : 0;
    if (!readable(theirs)) return mine;
    if (!readable(mine)) return theirs;
    return setOf(mine) > setOf(theirs) ? mine : theirs;
  }

  @override
  bool readable(Object? data) => data is Map && (data['data'] == null || data['data'] is String);
}

int _fnv(String s) {
  var h = 0x811c9dc5;
  for (final c in s.codeUnits) {
    h = ((h ^ c) * 0x01000193) & 0xffffffff;
  }
  return h;
}

/// [raw] (any picture this platform decodes: PNG, JPEG, HEIC where the system reads it) cut to a square in its middle
/// and made [ownerFaceSide] px, as a PNG; smaller (by [ownerFaceSides]) when that is over [ownerFaceMax]. Throws a
/// [FormatException] when it is no picture.
Future<Uint8List> ownerFacePng(Uint8List raw) async {
  final ui.ImmutableBuffer buf;
  final ui.ImageDescriptor desc;
  try {
    buf = await ui.ImmutableBuffer.fromUint8List(raw);
  } catch (_) {
    throw FormatException(rootNow.ownerFaceNotPicture);
  }
  try {
    try {
      desc = await ui.ImageDescriptor.encoded(buf);
    } catch (_) {
      throw FormatException(rootNow.ownerFaceNotPicture);
    }
    try {
      for (final side in ownerFaceSides) {
        final png = await _square(desc, side);
        if (png.length <= ownerFaceMax) return png;
      }
      throw FormatException(rootNow.ownerFaceTooBig);
    } finally {
      desc.dispose();
    }
  } finally {
    buf.dispose();
  }
}

/// [desc] cut to its middle square and drawn [side] px (never bigger than it is), as a PNG.
Future<Uint8List> _square(ui.ImageDescriptor desc, int side) async {
  final short = math.min(desc.width, desc.height);
  if (short <= 0) throw FormatException(rootNow.ownerFaceNotPicture);
  final px = math.min(side, short);
  // Decoded with its shorter side at px: no more pixels than are needed.
  final scale = px / short;
  final codec = await desc.instantiateCodec(
      targetWidth: math.max(1, (desc.width * scale).round()), targetHeight: math.max(1, (desc.height * scale).round()));
  try {
    final frame = await codec.getNextFrame();
    final src = frame.image;
    try {
      final s = math.min(src.width, src.height).toDouble();
      final rec = ui.PictureRecorder();
      ui.Canvas(rec).drawImageRect(src, ui.Rect.fromLTWH((src.width - s) / 2, (src.height - s) / 2, s, s),
          ui.Rect.fromLTWH(0, 0, px.toDouble(), px.toDouble()), ui.Paint()..filterQuality = ui.FilterQuality.medium);
      final pic = rec.endRecording();
      final img = await pic.toImage(px, px);
      pic.dispose();
      try {
        final data = await img.toByteData(format: ui.ImageByteFormat.png);
        if (data == null) throw FormatException(rootNow.ownerFaceNotPicture);
        return data.buffer.asUint8List();
      } finally {
        img.dispose();
      }
    } finally {
      src.dispose();
    }
  } finally {
    codec.dispose();
  }
}

/// A picture file at [path] as bytes [ownerFacePng] can read: on macOS a HEIC the engine cannot decode is turned into a
/// PNG by `sips` first (into a directory of its own, removed after).
Future<Uint8List> ownerFaceRead(String path, {bool? mac}) async {
  final raw = await File(path).readAsBytes();
  final heic = RegExp(r'\.(heic|heif)$', caseSensitive: false).hasMatch(path);
  if (!heic || !(mac ?? Platform.isMacOS)) return raw;
  final dir = await Directory.systemTemp.createTemp('rapp-owner-face-');
  try {
    final out = '${dir.path}/face.png';
    final r = await Process.run('/usr/bin/sips', ['-s', 'format', 'png', path, '--out', out]);
    if (r.exitCode != 0) return raw;
    return await File(out).readAsBytes();
  } catch (_) {
    return raw;
  } finally {
    try {
      dir.deleteSync(recursive: true);
    } on FileSystemException {
      // gone already
    }
  }
}
