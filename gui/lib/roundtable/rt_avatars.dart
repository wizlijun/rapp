// The Hosts' avatars on the round table's canvas (round-table spec U4, §5.3): the same picture as everywhere else in the
// app ([HostAvatar]): the Host's own picture, or, without one, its maze. The app draws it (the maze by [MazePainter]
// itself, so the page never needs a second maze of its own) and hands it to the page once in a patch's `images`, under a
// key that changes only when the picture does: a new picture, a new theme. The seat names the key (rapp.seat.avatar).
import 'dart:async';
import 'dart:convert';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/widgets.dart' show Size;

import '../host_profile_model.dart';
import '../state/owner_face_doc.dart';
import '../ui/host_avatar.dart' show MazePainter;
import '../ui/tokens.dart';

/// The picture inside a seat's ring, in px (canvas.css `.seat .pic`: the 88 px avatar less 6 px all round).
const rtAvatarSize = 76.0;

/// How many pixels a px the picture is drawn at: sharp on a Retina screen; the maze's glow makes a bigger one heavy.
const rtAvatarScale = 2.0;

/// A Host's own picture is sent as it is up to this many bytes; a bigger one is made [rtAvatarSize] × [rtAvatarScale].
const rtAvatarRawMax = 96 * 1024;

/// One avatar as the page takes it: the key the seat names, and the answer (images.ts `PictureAnswer`); [photo]: the
/// Host's own picture (the page puts a small well under the mark), not the maze.
typedef RtPicture = ({String key, Map<String, Object?> answer, bool photo});

/// The owner's picture (你的头像, owner-face spec) for the owner's seat: under a key that changes only when the picture
/// does, made once per picture. Null without one.
RtPicture? rtOwnerPicture(OwnerFaceDoc doc) {
  final png = doc.bytes, tag = doc.tag;
  if (png == null || tag == null) return null;
  final key = 'avatar:me:$tag';
  final had = _owner;
  if (had != null && had.key == key) return had;
  return _owner = (key: key, answer: {'type': rtPictureType(png) ?? 'image/png', 'data': base64.encode(png)}, photo: true);
}

RtPicture? _owner;

/// The type of a PNG, JPEG or WebP by its first bytes; null for anything else.
String? rtPictureType(Uint8List b) {
  if (b.length >= 8 && b[0] == 0x89 && b[1] == 0x50 && b[2] == 0x4e && b[3] == 0x47) return 'image/png';
  if (b.length >= 3 && b[0] == 0xff && b[1] == 0xd8 && b[2] == 0xff) return 'image/jpeg';
  if (b.length >= 12 && b[0] == 0x52 && b[1] == 0x49 && b[2] == 0x46 && b[3] == 0x46 && b[8] == 0x57 && b[9] == 0x45 && b[10] == 0x42 && b[11] == 0x50) {
    return 'image/webp';
  }
  return null;
}

/// [id]'s maze ([MazePainter], no dot: the seat's mark takes the middle, as the Host card's lamp does) as a PNG.
Future<Uint8List> rtMazePng(RappTokens t, String name, String id) async {
  final px = (rtAvatarSize * rtAvatarScale).round();
  final rec = ui.PictureRecorder();
  final c = ui.Canvas(rec)..scale(rtAvatarScale);
  MazePainter(t, name, id, dot: false).paint(c, const Size.square(rtAvatarSize));
  final pic = rec.endRecording();
  final img = await pic.toImage(px, px);
  pic.dispose();
  try {
    final data = await img.toByteData(format: ui.ImageByteFormat.png);
    return data!.buffer.asUint8List();
  } finally {
    img.dispose();
  }
}

/// [bytes] (a picture of any size) filling a square [rtAvatarSize] × [rtAvatarScale] (cut to it, as BoxFit.cover), as a
/// PNG; null when it is not a picture.
Future<Uint8List?> rtSmallerPng(Uint8List bytes) async {
  final px = (rtAvatarSize * rtAvatarScale).round();
  ui.Codec? codec;
  try {
    codec = await ui.instantiateImageCodecWithSize(await ui.ImmutableBuffer.fromUint8List(bytes), getTargetSize: (w, h) {
      // The shorter side to px; never bigger than it is.
      final s = w < h ? w : h;
      if (s <= px) return ui.TargetImageSize(width: w, height: h);
      return w < h ? ui.TargetImageSize(width: px) : ui.TargetImageSize(height: px);
    });
    final frame = await codec.getNextFrame();
    final src = frame.image;
    final side = src.width < src.height ? src.width : src.height;
    final rec = ui.PictureRecorder();
    ui.Canvas(rec).drawImageRect(
      src,
      ui.Rect.fromLTWH((src.width - side) / 2, (src.height - side) / 2, side.toDouble(), side.toDouble()),
      ui.Rect.fromLTWH(0, 0, px.toDouble(), px.toDouble()),
      ui.Paint()..filterQuality = ui.FilterQuality.medium,
    );
    src.dispose();
    final pic = rec.endRecording();
    final img = await pic.toImage(px, px);
    pic.dispose();
    try {
      final data = await img.toByteData(format: ui.ImageByteFormat.png);
      return data?.buffer.asUint8List();
    } finally {
      img.dispose();
    }
  } catch (_) {
    return null;
  } finally {
    codec?.dispose();
  }
}

/// Draws one avatar: the Host's own picture ([bytes]) or its maze. What the page is sent, without its key.
typedef RtAvatarDraw = Future<({Map<String, Object?> answer, bool photo})> Function(RappTokens t, String name, String id, Uint8List? bytes);

Future<({Map<String, Object?> answer, bool photo})> rtDrawAvatar(RappTokens t, String name, String id, Uint8List? bytes) async {
  if (bytes != null) {
    final type = rtPictureType(bytes);
    if (type != null && bytes.length <= rtAvatarRawMax) return (answer: {'type': type, 'data': base64.encode(bytes)}, photo: true);
    final small = await rtSmallerPng(bytes);
    if (small != null) return (answer: {'type': 'image/png', 'data': base64.encode(small)}, photo: true);
    // Not a picture after all: the maze, as [HostAvatar] falls back to it.
  }
  return (answer: {'type': 'image/png', 'data': base64.encode(await rtMazePng(t, name, id))}, photo: false);
}

/// The avatars of the Hosts at the table, by device: each drawn once for what it is drawn from (the profile's picture tag,
/// else the maze in the theme of [themeSig]), and again only when that changes. Notifies when one is ready.
class RtAvatars extends ChangeNotifier {
  RtAvatars({required this.profiles, required RappTokens tokens, required String themeSig, this.draw = rtDrawAvatar})
      : _t = tokens,
        _sig = themeSig;

  final HostProfiles profiles;
  final RtAvatarDraw draw;
  RappTokens _t;
  String _sig;
  final _ready = <String, RtPicture>{};
  final _drawing = <String, String>{};

  /// What could not be drawn, by device: not tried again every round, only once what it is drawn from changes.
  final _failed = <String, String>{};
  bool _disposed = false;

  /// The app's theme changed: the mazes are drawn again in it (a Host's own picture stays as it is).
  void theme(RappTokens t, String sig) {
    if (sig == _sig) return;
    _t = t;
    _sig = sig;
    notifyListeners();
  }

  /// What [device]'s avatar is drawn from now: its picture's tag, else the maze in this theme.
  String _from(String device) {
    final tag = profiles.avatarOf(device) == null ? null : profiles.profileOf(device)?.avatarTag;
    return tag != null ? 'p-$tag' : 'm-${_fnv(_sig)}';
  }

  /// [device]'s avatar for the page; what it was until the new one is drawn; null before the first is. Asks for the
  /// Host's profile (at most every 10 minutes) and starts drawing what is not drawn yet.
  RtPicture? of(String device, String name) {
    profiles.touch(device);
    final key = 'avatar:$device:${_from(device)}';
    final had = _ready[device];
    if (had?.key != key && _drawing[device] != key && _failed[device] != key) unawaited(_draw(device, name, key));
    return had;
  }

  Future<void> _draw(String device, String name, String key) async {
    _drawing[device] = key;
    try {
      final r = await draw(_t, name, device, profiles.avatarOf(device));
      if (_disposed || _drawing[device] != key) return;
      _ready[device] = (key: key, answer: r.answer, photo: r.photo);
      notifyListeners();
    } catch (e) {
      _failed[device] = key;
      debugPrint('rapp: roundtable avatar: $e');
    } finally {
      if (_drawing[device] == key) _drawing.remove(device);
    }
  }

  @override
  void dispose() {
    _disposed = true;
    super.dispose();
  }
}

/// FNV-1a 32 of [s], in base 36: a short key for the theme.
String _fnv(String s) {
  var h = 0x811c9dc5;
  for (final b in utf8.encode(s)) {
    h = ((h ^ b) * 0x01000193) & 0xffffffff;
  }
  return h.toRadixString(36);
}
