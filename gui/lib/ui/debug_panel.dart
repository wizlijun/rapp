// Android's 调试 panel at the top of the log page: the last hardware keys with their modifiers, and how many
// pictures per second the sessions make. For the real-device checklist.
import 'dart:async';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

import '../embed/frame_sink.dart';
import '../l10n/words.dart';

/// Counts the pictures the port makes; hands everything on.
class CountingFrameSink implements FrameSink {
  CountingFrameSink([FrameSink inner = const ImageFrameSink()]) : _inner = inner;
  final FrameSink _inner;
  int _count = 0;

  int get count => _count;

  @override
  Future<ui.Image> decode(Uint8List bgra, int width, int height) {
    _count++;
    return _inner.decode(bgra, width, height);
  }

  @override
  void retire(ui.Image? image) => _inner.retire(image);
}

/// The last [keep] key events, newest first. Only looks: the handler never takes a key.
class KeyLog extends ChangeNotifier {
  KeyLog({this.keep = 30});
  final int keep;
  final _lines = <String>[];
  bool _installed = false;

  List<String> get lines => List.unmodifiable(_lines);

  void install() {
    if (_installed) return;
    _installed = true;
    HardwareKeyboard.instance.addHandler(_on);
  }

  void uninstall() {
    if (!_installed) return;
    _installed = false;
    HardwareKeyboard.instance.removeHandler(_on);
  }

  bool _on(KeyEvent e) {
    final kind = switch (e) { KeyDownEvent() => 'down', KeyUpEvent() => 'up', _ => 'repeat' };
    final k = e.logicalKey;
    final name = k.keyLabel.isEmpty ? k.debugName : k.keyLabel;
    final h = HardwareKeyboard.instance;
    String b(bool v) => v ? '1' : '0';
    _lines.insert(
        0,
        '$kind $name ctrl=${b(h.isControlPressed)} meta=${b(h.isMetaPressed)} alt=${b(h.isAltPressed)} '
        'shift=${b(h.isShiftPressed)}');
    if (_lines.length > keep) _lines.removeRange(keep, _lines.length);
    notifyListeners();
    return false;
  }
}

class DebugPanel extends StatefulWidget {
  const DebugPanel({super.key, required this.keys, required this.frames});
  final KeyLog keys;
  final int Function() frames;

  @override
  State<DebugPanel> createState() => _DebugPanelState();
}

class _DebugPanelState extends State<DebugPanel> {
  Timer? _timer;
  late int _last;
  int _fps = 0;

  @override
  void initState() {
    super.initState();
    _last = widget.frames();
    widget.keys.addListener(_changed);
    _timer = Timer.periodic(const Duration(seconds: 1), (_) {
      final n = widget.frames();
      setState(() {
        _fps = n - _last;
        _last = n;
      });
    });
  }

  void _changed() {
    if (mounted) setState(() {});
  }

  @override
  void dispose() {
    _timer?.cancel();
    widget.keys.removeListener(_changed);
    super.dispose();
  }

  @override
  Widget build(BuildContext context) {
    final w = context.uiAWords;
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 12, 16, 0),
      child: Column(crossAxisAlignment: CrossAxisAlignment.start, children: [
        Text(w.debugPanelTitle, style: const TextStyle(fontWeight: FontWeight.w700)),
        Text(w.debugPanelFps(_fps)),
        for (final l in widget.keys.lines)
          Text(l, style: const TextStyle(fontFamily: 'monospace', fontSize: 12)),
      ]),
    );
  }
}
