import 'dart:typed_data';

import 'package:flutter/material.dart';

/// The Host's picture in a circle; without one ([bytes] null, or not a picture) a circle of a colour of its [name] with
/// its initials.
class HostAvatar extends StatelessWidget {
  const HostAvatar({super.key, required this.name, this.bytes, required this.size});
  final String name;
  final Uint8List? bytes;
  final double size;

  @override
  Widget build(BuildContext context) {
    final made = _made();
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

  Widget _made() {
    var h = 0;
    for (final c in name.codeUnits) {
      h = (h * 31 + c) & 0x7fffffff;
    }
    final colour = HSLColor.fromAHSL(1, (h % 360).toDouble(), 0.45, 0.42).toColor();
    return ColoredBox(
      color: colour,
      child: Center(
        child: Text(
          initialsOf(name),
          maxLines: 1,
          style: TextStyle(color: Colors.white, fontSize: size * 0.4, fontWeight: FontWeight.w600, height: 1),
        ),
      ),
    );
  }
}

/// 「Taichi Mori」→「TM」; a name in Chinese or of one word: its first character.
String initialsOf(String name) {
  final words = name.trim().split(RegExp(r'\s+')).where((w) => w.isNotEmpty).toList();
  if (words.isEmpty) return '?';
  final first = String.fromCharCodes(words.first.runes.take(1));
  final latin = RegExp(r'^[A-Za-z]');
  if (words.length > 1 && latin.hasMatch(words.first) && latin.hasMatch(words[1])) {
    return (words.first[0] + words[1][0]).toUpperCase();
  }
  return first.toUpperCase();
}
