// The Mac's side of attachments (session-resources spec §15), over the channel of AttachPlugin.swift: its clipboard, its
// open panel, and the files dragged over the window.
import 'package:flutter/rendering.dart';
import 'package:flutter/services.dart';
import 'package:flutter/widgets.dart';

import '../embed/remote_session.dart';
import '../embed/session_copy.dart';
import 'attach_source.dart';

const _channel = MethodChannel('rapp/attach');

class MacAttachSource implements AttachSource {
  const MacAttachSource();

  @override
  Future<SessionCopy?> clipboard({void Function()? coming}) async {
    final m = await _channel.invokeMethod<Object?>('clipboard');
    // An image comes with the text beside it.
    return readForTerminal(() async => SessionCopy.fromMap(m), () async => m is Map ? m['text'] as String? : null);
  }
  @override
  Future<List<String>> pick(AttachKind kind, {void Function()? coming}) async =>
      await _channel.invokeListMethod<String>('pick') ?? const [];
  @override
  bool get givesCopies => false;
  @override
  List<AttachKind> get kinds => const [AttachKind.files];
}

/// Finds the terminal under the files dragged over the window. Native sends `drag` {x, y} while they are held over it,
/// `drag_end`, and `drop` {x, y, paths}; the answer says whether a terminal takes them there.
class FileDrops {
  FileDropTarget? _over;

  void listen() => _channel.setMethodCallHandler((call) async {
        switch (call.method) {
          case 'drag':
            final to = _under(call.arguments as Map);
            _hold(to);
            return to != null;
          case 'drop':
            final args = call.arguments as Map;
            final to = _under(args);
            _hold(null);
            to?.dropped(List<String>.from(args['paths'] as List));
            return to != null;
          case 'drag_end':
            _hold(null);
        }
        return null;
      });

  void _hold(FileDropTarget? to) {
    if (identical(to, _over)) return;
    _over?.dropOver(false);
    _over = to?..dropOver(true);
  }

  /// As a press would find it, so what lies over a terminal (a dialog, the side panel) keeps the files off it. A terminal's
  /// stage and its writing panel both carry their session.
  static FileDropTarget? _under(Map<Object?, Object?> at) {
    final binding = WidgetsBinding.instance, view = binding.platformDispatcher.implicitView;
    if (view == null) return null;
    final hit = HitTestResult();
    binding.hitTestInView(hit, Offset((at['x'] as num).toDouble(), (at['y'] as num).toDouble()), view.viewId);
    for (final e in hit.path) {
      if (e.target case RenderMetaData(metaData: final RemoteSession session)) {
        final to = session.termDrop;
        return to != null && to.takesDrop ? to : null;
      }
    }
    return null;
  }
}
