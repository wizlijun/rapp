import 'dart:convert';
import 'dart:typed_data';

import 'package:flutter/material.dart';

/// The Host's picture in a circle; without one ([bytes] null, or not a picture) the first character of its [name] in
/// white on a circle of the name's own hue.
class HostAvatar extends StatelessWidget {
  const HostAvatar({super.key, required this.name, this.bytes, required this.size});
  final String name;
  final Uint8List? bytes;
  final double size;

  @override
  Widget build(BuildContext context) {
    final made = ColoredBox(
      color: HSLColor.fromAHSL(1, avatarHue(name).toDouble(), 0.45, 0.45).toColor(),
      child: Center(
        child: Text(
          initialOf(name),
          maxLines: 1,
          style: TextStyle(color: Colors.white, fontSize: size * 0.45, fontWeight: FontWeight.w600, height: 1),
        ),
      ),
    );
    final b = bytes;
    return SizedBox.square(
      dimension: size,
      child: ClipOval(
        child: b == null
            ? made
            : Image.memory(b, width: size, height: size, fit: BoxFit.cover, gaplessPlayback: true, errorBuilder: (_, _, _) => made),
      ),
    );
  }
}

/// The name's first character, a Latin letter uppercased: 「Taichi Mori」→「T」.
String initialOf(String name) {
  final s = name.trim();
  return s.isEmpty ? '?' : String.fromCharCodes(s.runes.take(1)).toUpperCase();
}

/// FNV-1a 32 of the name's UTF-8 bytes, mod 360.
int avatarHue(String name) {
  var h = 0x811c9dc5;
  for (final b in utf8.encode(name)) {
    h = ((h ^ b) * 0x01000193) & 0xffffffff;
  }
  return h % 360;
}
